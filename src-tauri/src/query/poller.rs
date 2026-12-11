//! Background polling loop for C-FIND queries and unified jobs (retrieves + sends).
//!
//! Periodically polls Aurabox for pending PACS queries (legacy endpoint) and
//! pending jobs (unified `/jobs/pending` endpoint covering both inbound
//! C-MOVE retrieves and outbound C-STORE sends), executing each via the
//! appropriate SCU and posting results / progress / failures back to Aurabox.
//!
//! Sends are spawned into bounded tokio tasks (capped at
//! [`MAX_CONCURRENT_SENDS`]) so a single slow remote PACS does not block other
//! work. Retrieves remain sequential — they are inherently serialised by the
//! shared C-STORE SCP receive pipeline anyway.

use crate::aura::aura_api::AuraApi;
use crate::query::cecho::execute_cecho;
use crate::query::cfind::execute_cfind;
use crate::query::cmove::execute_cmove;
use crate::query::models::{EchoJob, Job, PacsQueryRequest, RetrieveJob, SendJob};
use crate::send::worker::execute_send_job;
use crate::store::config::Config;
use crate::store::pacs_refresh::{api_key_configured, refresh_if_idle};
use crate::{load_config, log_error, log_info, log_warn};
use std::sync::Arc;
use std::time::Duration;
use tauri::AppHandle;
use tokio::sync::{oneshot, Semaphore};

/// Default interval between polls when no queries are active.
const POLL_INTERVAL: Duration = Duration::from_secs(5);

/// How often the PACS services list is refreshed from Aurabox while the
/// poller runs. Keeps modalities added in Aurabox accepted without a manual
/// Refresh.
const PACS_REFRESH_INTERVAL: Duration = Duration::from_secs(60);

/// Maximum number of outbound C-STORE sends that may run concurrently for a
/// single Bounce gateway. Caps association count against any individual
/// remote PACS so an on-prem destination is not overwhelmed.
const MAX_CONCURRENT_SENDS: usize = 2;

/// State for the query poller, holding the shutdown channel sender.
pub struct QueryPollerState {
    pub shutdown_sender: Option<oneshot::Sender<()>>,
}

pub fn init_poller_state() -> QueryPollerState {
    QueryPollerState {
        shutdown_sender: None,
    }
}

/// Start the query poller as a background task.
///
/// The poller will run until the shutdown signal is sent through the
/// [`QueryPollerState`] shutdown channel or the task is dropped.
pub fn start_poller(app: AppHandle, shutdown_rx: oneshot::Receiver<()>) {
    tokio::spawn(async move {
        log_info!("Query poller started");
        run_poll_loop(app, shutdown_rx).await;
        log_info!("Query poller stopped");
    });
}

/// The main poll loop.
async fn run_poll_loop(app: AppHandle, mut shutdown_rx: oneshot::Receiver<()>) {
    let api = AuraApi::new(app.clone());
    let send_semaphore = Arc::new(Semaphore::new(MAX_CONCURRENT_SENDS));

    // The PACS refresh runs on its own clock, so a long C-MOVE inside
    // `poll_and_execute` cannot delay it. Dropping `_refresh_stop` when this
    // function returns closes the channel, which stops the refresh task.
    let (_refresh_stop, refresh_stop_rx) = oneshot::channel::<()>();
    tauri::async_runtime::spawn(run_pacs_refresh_loop(app.clone(), refresh_stop_rx));

    loop {
        tokio::select! {
            _ = &mut shutdown_rx => {
                log_info!("Query poller: shutdown signal received");
                break;
            }
            _ = tokio::time::sleep(POLL_INTERVAL) => {
                poll_and_execute(&app, &api, &send_semaphore).await;
            }
        }
    }
}

/// Refresh the PACS services list every [`PACS_REFRESH_INTERVAL`] until
/// `stop_rx` closes.
///
/// The first tick fires at once. A slow refresh skips the ticks it misses, so
/// it does not run back-to-back refreshes to catch up. The stop signal is seen
/// between refreshes, so shutdown can wait for one in-flight refresh, which
/// ends within [`crate::store::pacs_refresh::PACS_FETCH_TIMEOUT`].
async fn run_pacs_refresh_loop(app: AppHandle, mut stop_rx: oneshot::Receiver<()>) {
    let mut ticker = tokio::time::interval(PACS_REFRESH_INTERVAL);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    loop {
        tokio::select! {
            _ = &mut stop_rx => break,
            _ = ticker.tick() => refresh_periodically(&app).await,
        }
    }
}

/// Run one periodic refresh. Does nothing when no API key is set.
async fn refresh_periodically(app: &AppHandle) {
    if !api_key_configured(&load_config(app.clone()).api_key) {
        return;
    }

    if let Err(e) = refresh_if_idle(app).await {
        log_warn!("Query poller: periodic PACS services refresh failed: {}", e);
    }
}

/// Single poll cycle: fetch pending queries and jobs, execute each.
async fn poll_and_execute(app: &AppHandle, api: &AuraApi, send_semaphore: &Arc<Semaphore>) {
    let config = load_config(app.clone());

    // Skip polling if no API key is configured
    if config.api_key.is_empty() {
        return;
    }

    // --- C-FIND queries (legacy endpoint, separate cadence) ---
    let pending_queries = match api.fetch_pending_queries().await {
        Ok(resp) => resp.queries,
        Err(e) => {
            log_error!("Query poller: failed to fetch pending queries: {}", e);
            Vec::new()
        }
    };

    if !pending_queries.is_empty() {
        log_info!("Query poller: {} pending queries", pending_queries.len());
        for query in pending_queries {
            execute_single_query(app, api, &config, query).await;
        }
    }

    // --- Unified jobs endpoint (retrieves + sends) ---
    let pending_jobs = match api.fetch_pending_jobs().await {
        Ok(resp) => resp.jobs,
        Err(e) => {
            log_error!("Query poller: failed to fetch pending jobs: {}", e);
            Vec::new()
        }
    };

    if !pending_jobs.is_empty() {
        let (retrieves, sends) = split_jobs(pending_jobs);

        if !retrieves.is_empty() {
            log_info!("Query poller: {} pending retrieves", retrieves.len());
            for retrieve in retrieves {
                execute_single_retrieve(api, &config, retrieve).await;
            }
        }

        if !sends.is_empty() {
            log_info!(
                "Query poller: {} pending sends (max concurrent {})",
                sends.len(),
                MAX_CONCURRENT_SENDS,
            );
            for send in sends {
                spawn_send(
                    api.clone(),
                    config.ae_title.clone(),
                    send_semaphore.clone(),
                    send,
                );
            }
        }
    }

    // --- C-ECHO verifications (separate endpoint; tied to the Aura
    //     Connect-a-Modality wizard, not the continuous DICOM workload). ---
    let pending_echos = match api.fetch_pending_echos().await {
        Ok(resp) => resp.echos,
        Err(e) => {
            log_error!("Query poller: failed to fetch pending echos: {}", e);
            Vec::new()
        }
    };

    if !pending_echos.is_empty() {
        log_info!("Query poller: {} pending echos", pending_echos.len());
        for echo in pending_echos {
            execute_single_echo(api, &config, echo).await;
        }
    }
}

/// Sort the unified jobs payload into per-kind buckets so each can be
/// dispatched with its own concurrency policy.
fn split_jobs(jobs: Vec<Job>) -> (Vec<RetrieveJob>, Vec<SendJob>) {
    let mut retrieves = Vec::new();
    let mut sends = Vec::new();
    for job in jobs {
        match job {
            Job::Retrieve(r) => retrieves.push(r),
            Job::Send(s) => sends.push(s),
        }
    }
    (retrieves, sends)
}

/// Spawn a send into a bounded background task so the poll loop is never
/// blocked by a slow remote PACS.
fn spawn_send(api: AuraApi, calling_ae: String, semaphore: Arc<Semaphore>, job: SendJob) {
    tokio::spawn(async move {
        // The permit is released when this function returns regardless of the
        // outcome, so a stuck send eventually frees its slot via timeout.
        let _permit = match semaphore.acquire_owned().await {
            Ok(p) => p,
            Err(_) => {
                log_error!("Send {}: semaphore closed, dropping job", job.id,);
                return;
            }
        };
        execute_send_job(&api, calling_ae, job).await;
    });
}

/// Execute a single C-FIND query and report results or failure.
async fn execute_single_query(
    _app: &AppHandle,
    api: &AuraApi,
    config: &Config,
    query: PacsQueryRequest,
) {
    let calling_ae = &config.ae_title;

    log_info!(
        "Query poller: executing C-FIND {} against {}@{}:{} (query_level={}) filters={:?}",
        query.id,
        query.service.ae_title,
        query.service.host,
        query.service.port,
        query.query_level,
        query.filters,
    );

    match execute_cfind(
        calling_ae,
        &query.service,
        &query.query_level,
        &query.filters,
    )
    .await
    {
        Ok(results) => {
            let count = results.len();
            log_info!(
                "Query poller: C-FIND {} returned {} results",
                query.id,
                count,
            );

            if let Err(e) = api.post_query_results(&query.id, results).await {
                log_error!(
                    "Query poller: failed to post results for {}: {}",
                    query.id,
                    e,
                );
            }
        }
        Err(error) => {
            log_error!("Query poller: C-FIND {} failed: {}", query.id, error);

            if let Err(e) = api.post_query_failed(&query.id, error).await {
                log_error!(
                    "Query poller: failed to post failure for {}: {}",
                    query.id,
                    e,
                );
            }
        }
    }
}

/// Execute a single C-MOVE retrieve and report completion or failure.
///
/// The C-MOVE tells the PACS to send the study to Bounce's C-STORE SCP.
/// Once the PACS finishes sending, Bounce's DICOM server will have received
/// the files and the normal upload workflow triggers automatically.
async fn execute_single_retrieve(api: &AuraApi, config: &Config, retrieve: RetrieveJob) {
    let calling_ae = &config.ae_title;
    // Use Bounce's own AE title as the move destination so the PACS
    // sends the study to our C-STORE SCP.
    let move_destination = &config.ae_title;
    let pacs_service = retrieve.service.clone().into();

    log_info!(
        "Query poller: executing C-MOVE {} for study {} from {}@{}:{} (destination={})",
        retrieve.id,
        retrieve.study_instance_uid,
        retrieve.service.ae_title,
        retrieve.service.host,
        retrieve.service.port,
        move_destination,
    );

    match execute_cmove(
        calling_ae,
        &pacs_service,
        &retrieve.study_instance_uid,
        move_destination,
    )
    .await
    {
        Ok(()) => {
            log_info!(
                "Query poller: C-MOVE {} completed successfully",
                retrieve.id,
            );

            // Write a retrieve marker file so the upload workflow can
            // include the patient_id in the upload init payload, which
            // allows Aura to auto-match the study to the correct patient.
            if let Some(ref patient_id) = retrieve.patient_id {
                match config.resolve_retrieve_marker_path(&retrieve.study_instance_uid) {
                    Ok(marker_path) => {
                        // patient_id stays out of the log: Info lines are shipped
                        // off-site when remote logging is on.
                        log_info!(
                            "Query poller: writing retrieve marker at {:?} for study {}",
                            marker_path,
                            retrieve.study_instance_uid,
                        );
                        if let Err(e) = std::fs::write(&marker_path, patient_id) {
                            log_error!(
                                "Query poller: failed to write retrieve marker for {}: {}",
                                retrieve.study_instance_uid,
                                e,
                            );
                        } else {
                            log_info!(
                                "Query poller: wrote retrieve marker for study {}",
                                retrieve.study_instance_uid,
                            );
                        }
                    }
                    Err(e) => {
                        log_error!(
                            "Query poller: not writing retrieve marker for {}: {}",
                            retrieve.study_instance_uid,
                            e,
                        );
                    }
                }
            } else {
                log_error!(
                    "Query poller: no patient_id in retrieve {} for study {}, cannot write marker",
                    retrieve.id,
                    retrieve.study_instance_uid,
                );
            }

            if let Err(e) = api.post_retrieve_completed(&retrieve.id).await {
                log_error!(
                    "Query poller: failed to post retrieve completed for {}: {}",
                    retrieve.id,
                    e,
                );
            }
        }
        Err(error) => {
            log_error!("Query poller: C-MOVE {} failed: {}", retrieve.id, error);

            if let Err(e) = api.post_retrieve_failed(&retrieve.id, error).await {
                log_error!(
                    "Query poller: failed to post retrieve failure for {}: {}",
                    retrieve.id,
                    e,
                );
            }
        }
    }
}

/// Execute a single C-ECHO verification and report completion or failure.
///
/// Echos are infrequent (driven by the Aura Connect-a-Modality wizard) and
/// internally bounded by [`crate::query::cecho::execute_cecho`]'s own timeout,
/// so they run sequentially in the poll loop without their own semaphore.
async fn execute_single_echo(api: &AuraApi, config: &Config, echo: EchoJob) {
    let calling_ae = &config.ae_title;
    let pacs_service = echo.service.clone().into();

    log_info!(
        "Query poller: executing C-ECHO {} against {}@{}:{}",
        echo.id,
        echo.service.ae_title,
        echo.service.host,
        echo.service.port,
    );

    match execute_cecho(calling_ae, &pacs_service).await {
        Ok(report) => {
            log_info!(
                "Query poller: C-ECHO {} succeeded ({}ms)",
                echo.id,
                report.latency_ms,
            );

            if let Err(e) = api.post_echo_completed(&echo.id).await {
                log_error!(
                    "Query poller: failed to post echo completed for {}: {}",
                    echo.id,
                    e,
                );
            }
        }
        Err(error) => {
            log_error!("Query poller: C-ECHO {} failed: {}", echo.id, error);

            if let Err(e) = api.post_echo_failed(&echo.id, error).await {
                log_error!(
                    "Query poller: failed to post echo failure for {}: {}",
                    echo.id,
                    e,
                );
            }
        }
    }
}
