//! Refreshes the cached PACS services list from Aurabox.
//!
//! Every path that writes [`crate::store::pacs_cache`] goes through
//! [`refresh_from_aurabox`]: startup, the periodic poll, a rejected caller and
//! the Refresh button. That keeps the cache write and the
//! `pacs-services-updated` event in step.

use crate::aura::aura_api::AuraApi;
use crate::query::models::DicomService;
use crate::store::pacs_cache::save_cached_services;
use crate::{log_error, log_info};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

/// Event carrying the refreshed `DicomService[]` payload to the frontend.
pub const PACS_SERVICES_UPDATED_EVENT: &str = "pacs-services-updated";

/// Minimum gap between refreshes triggered by a rejected caller.
///
/// A modality retries after a rejection, so one unknown AE title can arrive
/// several times in quick succession. The throttle stops each rejection from
/// starting its own Aurabox request.
pub const REJECTED_CALLER_REFRESH_INTERVAL: Duration = Duration::from_secs(10);

/// Fetch the PACS services list from Aurabox and update the cache.
///
/// The cache is written, and the event is emitted, only after the fetch
/// succeeds. A failed fetch leaves the previous list in place. An emit failure
/// is logged and does not fail the call, because the cache is already correct.
pub async fn refresh_from_aurabox(app: &AppHandle) -> Result<Vec<DicomService>, String> {
    let api = AuraApi::new(app.clone());
    let response = api
        .fetch_services()
        .await
        .map_err(|e| format!("Failed to fetch PACS services: {}", e))?;

    save_cached_services(app, &response.services)?;
    log_info!(
        "PACS services cache refreshed: {} services",
        response.services.len()
    );

    if let Err(e) = app.emit(PACS_SERVICES_UPDATED_EVENT, &response.services) {
        log_error!(
            "Failed to emit {} after PACS refresh: {}",
            PACS_SERVICES_UPDATED_EVENT,
            e
        );
    }

    Ok(response.services)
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
