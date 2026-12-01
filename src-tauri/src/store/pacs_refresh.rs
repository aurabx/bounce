//! Refreshes the cached PACS services list from Aurabox.
//!
//! Every path that writes [`crate::store::pacs_cache`] goes through
//! [`fetch_and_store`], which runs under the [`PacsRefreshGate`]. Startup, the
//! periodic refresh, a rejected caller and the Refresh button all use it. The
//! cache write and the `pacs-services-updated` event stay in step.

use crate::aura::aura_api::AuraApi;
use crate::query::models::DicomService;
use crate::store::pacs_cache::save_cached_services;
use crate::{log_error, log_info};
use std::future::Future;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

/// Event carrying the refreshed `DicomService[]` payload to the frontend.
pub const PACS_SERVICES_UPDATED_EVENT: &str = "pacs-services-updated";

/// Minimum gap between refreshes triggered by a rejected caller.
///
/// A modality retries after a rejection, so one unknown AE title can arrive
/// several times in quick succession. The throttle stops each rejection from
/// starting its own Aurabox request.
pub const REJECTED_CALLER_REFRESH_INTERVAL: Duration = Duration::from_secs(10);

/// Upper bound on one services request to Aurabox.
///
/// The shared HTTP client has no timeout, so a hung connection would hold the
/// refresh gate and its task forever. This bound applies only to the refresh.
pub const PACS_FETCH_TIMEOUT: Duration = Duration::from_secs(30);

/// Process-wide lock that lets one PACS refresh run at a time.
///
/// Without it, two overlapping refreshes can finish out of order. The older
/// response could then overwrite the newer one in the cache.
#[derive(Debug, Default)]
pub struct PacsRefreshGate {
    lock: tokio::sync::Mutex<()>,
}

impl PacsRefreshGate {
    pub fn new() -> Self {
        Self::default()
    }

    /// Take the gate, or return `None` when a refresh is already running.
    pub fn try_begin(&self) -> Option<tokio::sync::MutexGuard<'_, ()>> {
        self.lock.try_lock().ok()
    }

    /// Wait for the running refresh to finish, then take the gate.
    pub async fn begin(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.lock.lock().await
    }
}

/// Whether a usable Aurabox API key is set.
///
/// Aurabox rejects requests without a key, so every automatic refresh checks
/// this before it starts.
pub fn api_key_configured(api_key: &str) -> bool {
    !api_key.trim().is_empty()
}

/// Refresh now, waiting for any refresh already in flight.
///
/// The Refresh button uses this, so the user always gets a list fetched after
/// the click.
pub async fn refresh_waiting(app: &AppHandle) -> Result<Vec<DicomService>, String> {
    let gate = app.state::<PacsRefreshGate>();
    let _guard = gate.begin().await;
    fetch_and_store(app).await
}

/// Refresh unless another refresh is already running. Returns `Ok(None)` when
/// the attempt is skipped.
///
/// Startup, the periodic refresh and rejected callers use this. Each one
/// retries on its own schedule, so a skipped attempt loses nothing.
pub async fn refresh_if_idle(app: &AppHandle) -> Result<Option<Vec<DicomService>>, String> {
    let gate = app.state::<PacsRefreshGate>();
    let Some(_guard) = gate.try_begin() else {
        log_info!("PACS services refresh skipped: another refresh is already running");
        return Ok(None);
    };
    fetch_and_store(app).await.map(Some)
}

/// Fetch the list, update the cache and emit the event. The caller must hold
/// the gate.
async fn fetch_and_store(app: &AppHandle) -> Result<Vec<DicomService>, String> {
    let api = AuraApi::new(app.clone());
    let response = bounded_fetch(PACS_FETCH_TIMEOUT, api.fetch_services()).await?;
    let services = response.services;

    // `save_cached_services` sets the in-memory value before it writes to disk.
    // A failed disk write therefore still leaves the in-memory list current, so
    // the event is emitted either way and the error is returned after it.
    let persisted = save_cached_services(app, &services);

    if let Err(e) = app.emit(PACS_SERVICES_UPDATED_EVENT, &services) {
        log_error!(
            "Failed to emit {} after PACS refresh: {}",
            PACS_SERVICES_UPDATED_EVENT,
            e
        );
    }

    persisted?;
    log_info!("PACS services cache refreshed: {} services", services.len());
    Ok(services)
}

/// Await `fetch`, failing with a readable error when it runs past `timeout`.
pub(crate) async fn bounded_fetch<T, E, F>(timeout: Duration, fetch: F) -> Result<T, String>
where
    F: Future<Output = Result<T, E>>,
    E: std::fmt::Display,
{
    match tokio::time::timeout(timeout, fetch).await {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(e)) => Err(format!("Failed to fetch PACS services: {}", e)),
        Err(_) => Err(format!(
            "Timed out fetching PACS services after {}s",
            timeout.as_secs()
        )),
    }
}

/// Admits at most one attempt per `min_interval`.
///
/// Only the time of the last admitted attempt is stored. A denied attempt does
/// not move the window, so the window always counts from an admitted attempt.
#[derive(Debug)]
pub struct RefreshThrottle {
    min_interval: Duration,
    last_admitted: Mutex<Option<Instant>>,
}

impl RefreshThrottle {
    pub fn new(min_interval: Duration) -> Self {
        Self {
            min_interval,
            last_admitted: Mutex::new(None),
        }
    }

    /// Return `true` and record `now` when no attempt was admitted within the
    /// last `min_interval`. Takes `now` as a parameter so callers and tests
    /// control the clock.
    pub fn try_acquire(&self, now: Instant) -> bool {
        // The guarded value is a plain `Option<Instant>` with no invariant a
        // panicking holder could break, so a poisoned lock is safe to reuse.
        let mut last = self
            .last_admitted
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());

        let admitted = match *last {
            Some(previous) => now.saturating_duration_since(previous) >= self.min_interval,
            None => true,
        };
        if admitted {
            *last = Some(now);
        }
        admitted
    }
}
