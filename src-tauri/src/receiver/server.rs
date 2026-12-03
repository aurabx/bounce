use crate::aura::query_api::QueryApiClient;
use crate::db::database::Database;
use crate::query::models::GatewayStatusPayload;
use crate::query::poller::{self, QueryPollerState};
use crate::store::config::Config;
use crate::transmitter::retry_scheduler::{self, RetrySchedulerState};
use crate::{load_config, log_error, log_info, log_warn, receiver};
use local_ip_address::local_ip;
use receiver::dicom_server::DICOMServer;
use serde_json::json;
use std::net::IpAddr;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};
use tokio;
use tokio::sync::{oneshot, Mutex};

/// Emit a Tauri event to the frontend, logging any failure instead of
/// panicking. A broken IPC channel must not take down the receiver.
fn emit_or_log<S: serde::Serialize + Clone>(app: &AppHandle, event: &str, payload: S) {
    if let Err(e) = app.emit(event, payload) {
        log_error!("Failed to emit '{}' event: {}", event, e);
    }
}

// Define a struct to manage server state
pub struct ServerState {
    shutdown_sender: Option<oneshot::Sender<()>>,
    // JoinHandle of the spawned task that owns the DICOM `TcpListener`.
    // `stop()` awaits this after sending the shutdown signal so the
    // listener is fully dropped (and the port released) before stop
    // returns. Without this, a synchronous shutdown in
    // `RunEvent::ExitRequested` can race the process tear-down and leave
    // the bound port in a state that blocks the next instance from
    // binding (AURA-2291).
    receiver_task: Option<tokio::task::JoinHandle<()>>,
    // Abort handle for the gateway status report task of the latest start.
    // `start()` swaps it through `replace_gateway_status_task`, which aborts the
    // earlier one. `stop()` aborts the current one. An old report therefore never
    // lands after a newer one from this process.
    gateway_status_task: Option<tokio::task::AbortHandle>,
    poller_state: QueryPollerState,
    retry_scheduler_state: RetrySchedulerState,
}

// Initialize the server state in main.rs
pub fn init_server_state() -> ServerState {
    ServerState {
        shutdown_sender: None,
        receiver_task: None,
        gateway_status_task: None,
        poller_state: poller::init_poller_state(),
        retry_scheduler_state: retry_scheduler::init_retry_scheduler_state(),
    }
}

/// Normalise the configured bind address for the gateway status report.
///
/// A blank, unparseable or unspecified address (`0.0.0.0` or `::`) means the
/// receiver listens on every interface, so the report sends `None` for it.
pub(crate) fn normalise_bind_ip(raw: &str) -> Option<String> {
    let addr: IpAddr = raw.trim().parse().ok()?;
    if addr.is_unspecified() {
        return None;
    }
    Some(addr.to_string())
}

/// Longest AE title Aura accepts. DICOM AE titles are at most 16 characters.
const MAX_REPORT_AE_TITLE_CHARS: usize = 16;

/// Explain why the AE title cannot go in a status report, or `None` when it can.
///
/// The check uses the trimmed title, because the report sends the trimmed value.
/// Aura rejects an empty or over-long title with a 422 on every start.
pub(crate) fn ae_title_skip_reason(ae_title: &str) -> Option<String> {
    let length = ae_title.trim().chars().count();
    if length == 0 || length > MAX_REPORT_AE_TITLE_CHARS {
        return Some(format!(
            "AE title must be 1 to {} characters after trimming, but it has {}",
            MAX_REPORT_AE_TITLE_CHARS, length
        ));
    }
    None
}

/// Build the gateway status payload from one config snapshot.
///
/// `bound_port` is the port the listener actually bound. It can differ from
/// `config.port`, for example when the configured port is 0.
pub(crate) fn build_gateway_status_payload(
    config: &Config,
    network_ip: Option<IpAddr>,
    bound_port: u16,
) -> GatewayStatusPayload {
    GatewayStatusPayload {
        ae_title: config.ae_title.trim().to_string(),
        port: bound_port,
        bind_ip: normalise_bind_ip(&config.ip_address),
        network_ip: network_ip.map(|ip| ip.to_string()),
        version: Some(env!("CARGO_PKG_VERSION").to_string()),
    }
}

/// Explain why the gateway status report cannot be sent, or `None` when it can.
///
/// An empty API key means the gateway is not linked to Aura, which is the same
/// gate the query poller uses. A key that does not name a region gives no base
/// URL, so it is skipped too.
pub(crate) fn gateway_status_skip_reason(config: &Config) -> Option<&'static str> {
    if config.api_key.is_empty() {
        return Some("no API key configured");
    }
    if config.region_from_api_key().is_none() {
        return Some("API key does not name a region, so no Aura base URL is available");
    }
    None
}

/// Build the client for the gateway status report from one config snapshot.
///
/// Returns `None` when the report must not be sent, and logs why. The skip
/// rules run before `get_api_endpoint`, and an invalid custom domain also
/// skips the report.
pub(crate) fn gateway_status_client(config: &Config) -> Option<QueryApiClient> {
    if let Some(reason) = gateway_status_skip_reason(config) {
        log_info!("Skipping gateway status report to Aura: {}", reason);
        return None;
    }
    if let Some(reason) = ae_title_skip_reason(&config.ae_title) {
        log_warn!("Skipping gateway status report to Aura: {}", reason);
        return None;
    }
    match config.get_api_endpoint() {
        Ok(endpoint) => Some(QueryApiClient::new(endpoint, config.api_key.clone())),
        Err(e) => {
            log_warn!("Skipping gateway status report to Aura: {}", e);
            None
        }
    }
}

/// Install `next` as the gateway status task handle and abort the task it replaces.
///
/// Dropping an `AbortHandle` does not stop its task, so the replaced task is
/// aborted here explicitly. `next` is `None` when this start skips the report.
pub(crate) fn replace_gateway_status_task(
    slot: &mut Option<tokio::task::AbortHandle>,
    next: Option<tokio::task::AbortHandle>,
) {
    if let Some(replaced) = std::mem::replace(slot, next) {
        replaced.abort();
    }
}

/// Wait for the receiver's bind signal and return the port it bound.
///
/// Returns `None` when the sender was dropped first. That happens when the
/// bind fails, or when the receiver shuts down before it binds.
pub(crate) async fn receiver_bound(bound: oneshot::Receiver<u16>) -> Option<u16> {
    bound.await.ok()
}

/// Post the receiver's DICOM config to Aura once the receiver has bound a port.
///
/// The task owns the client and a config snapshot, so it never reloads settings
/// or re-derives the base URL. It waits on `bound`, so a receiver that never
/// binds never reports. Startup does not wait on this task. `start()` keeps an
/// abort handle for it, and `stop()` aborts it. A failure is logged as a
/// warning and never stops the receiver.
pub(crate) fn spawn_gateway_status_report(
    client: QueryApiClient,
    config: Config,
    network_ip: Option<IpAddr>,
    bound: oneshot::Receiver<u16>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let Some(bound_port) = receiver_bound(bound).await else {
            log_info!("Skipping gateway status report to Aura: the receiver did not start");
            return;
        };

        let payload = build_gateway_status_payload(&config, network_ip, bound_port);
        match client.report_status(&payload).await {
            Ok(()) => {
                log_info!(
                    "Reported gateway status to Aura (AE {}, port {})",
                    payload.ae_title,
                    payload.port
                );
            }
            Err(e) => {
                log_warn!("Gateway status report to Aura failed: {}", e);
            }
        }
    })
}

pub async fn start(app: AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    let config = load_config(app.clone());

    // Create DICOM server
    let dicom_server = DICOMServer::new(config.clone(), app.clone());

    // Create a channel for shutdown signal
    let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();

    // Store the shutdown sender in the app state
    let app_state = app.state::<Arc<Mutex<ServerState>>>();
    {
        let mut state = app_state.lock().await;
        state.shutdown_sender = Some(shutdown_tx);

        // Start the query poller alongside the DICOM server
        let (poller_shutdown_tx, poller_shutdown_rx) = oneshot::channel::<()>();
        state.poller_state.shutdown_sender = Some(poller_shutdown_tx);
        poller::start_poller(app.clone(), poller_shutdown_rx);

        // Recover any uploads orphaned by a previous crash/restart (studies
        // left UPLOADING, or stale IN-PROGRESS) by re-queuing them, then start
        // the retry scheduler that drains QUEUED/RETRYING studies.
        let database = app.state::<Database>().inner().clone();
        match database.recover_pending_on_startup().await {
            Ok(count) => {
                if count > 0 {
                    log_info!("Startup recovery: re-queued {} pending studies", count);
                }
            }
            Err(e) => {
                log_error!("Startup recovery failed: {}", e);
            }
        }

        let (retry_shutdown_tx, retry_shutdown_rx) = oneshot::channel::<()>();
        state.retry_scheduler_state.shutdown_sender = Some(retry_shutdown_tx);
        retry_scheduler::start_retry_scheduler(app.clone(), retry_shutdown_rx);
    }

    // Detection fails on a machine with no usable interface. The receiver still
    // starts, and the Network endpoint row shows "unavailable".
    let local_ip = match local_ip() {
        Ok(ip) => Some(ip),
        Err(e) => {
            log_warn!("Could not detect LAN IP address: {}", e);
            None
        }
    };
    log_info!("local IP address: {:?}", local_ip);

    // The client is built from this config snapshot, after the skip rules pass.
    // The report task waits on `bound_rx`, so it posts only once the port is
    // bound. It is created before the receiver task below moves `config`.
    let (bound_tx, bound_rx) = oneshot::channel::<u16>();
    let report_task = gateway_status_client(&config)
        .map(|client| spawn_gateway_status_report(client, config.clone(), local_ip, bound_rx));

    // The only place the report handle is swapped. The earlier report is aborted
    // here, before this start's receiver can bind and let the new report post.
    {
        let mut state = app_state.lock().await;
        replace_gateway_status_task(
            &mut state.gateway_status_task,
            report_task.as_ref().map(|task| task.abort_handle()),
        );
    }

    // Spawn server in a background task. Clone the handle so the outer
    // function can still acquire a fresh `app.state(...)` after the move
    // in order to park the `JoinHandle` below.
    let spawn_app = app.clone();
    let receiver_task = tokio::spawn(async move {
        let app = spawn_app;
        emit_or_log(&app, "log", "Starting server");
        emit_or_log(&app, "running", true);

        let network_endpoint = match local_ip {
            Some(ip) => format!("tcp//{}:{}", ip, config.port),
            None => "unavailable".to_string(),
        };

        let details = json!([{
           "label": "Local endpoint",
           "value": format!("tcp//{}:{}", config.ip_address, config.port)
        },{
           "label": "Network endpoint",
           "value": network_endpoint
        },{
           "label": "Connected to",
           "value": config.get_api_endpoint().unwrap_or_else(|e| format!("Not connected: {}", e))
        },{
           "label": "AE Title",
           "value": config.ae_title
        },{
           "label": "Mode",
           "value": config.mode_from_api_key()
        }]);

        match serde_json::to_string(&details) {
            Ok(details_string) => emit_or_log(&app, "running-details", details_string),
            Err(e) => {
                log_error!("Failed to serialize running details: {}", e);
            }
        }

        // Wrap the server task in a select to handle shutdown
        tokio::select! {
            result = dicom_server.start(bound_tx) => {
                if let Err(err) = result {
                    log_error!("Dicom server error: {:?}", err);
                    emit_or_log(&app, "log", format!("Server error: {}", err));
                    emit_or_log(&app, "error", format!("Server error: {}", err));
                }
            }
            _ = shutdown_rx => {
                log_info!("Shutdown signal received");
                emit_or_log(&app, "log", "Server shutdown requested");
            }
        }

        // Signal that the server has stopped
        emit_or_log(&app, "running", false);
        emit_or_log(&app, "log", "Server stopped");
    });

    // Park the JoinHandle so `stop()` can await the listener actually
    // dropping before it returns.
    {
        let mut state = app_state.lock().await;
        state.receiver_task = Some(receiver_task);
    }

    Ok(())
}

#[allow(unused_assignments)]
pub async fn stop(app: AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    let app_state = app.state::<Arc<Mutex<ServerState>>>();

    // Take the shutdown senders and the receiver JoinHandle from the
    // state. The handle is awaited below so the `TcpListener` inside the
    // receiver task is fully dropped (and the port released) before this
    // function returns.
    let mut shutdown_sender = None;
    let mut poller_shutdown_sender = None;
    let mut retry_shutdown_sender = None;
    let mut receiver_task = None;
    let mut gateway_status_abort = None;
    {
        let mut state = app_state.lock().await;
        shutdown_sender = state.shutdown_sender.take();
        poller_shutdown_sender = state.poller_state.shutdown_sender.take();
        retry_shutdown_sender = state.retry_scheduler_state.shutdown_sender.take();
        receiver_task = state.receiver_task.take();
        gateway_status_abort = state.gateway_status_task.take();
    }

    // Abort the status report first, so it cannot post after this stop.
    if let Some(abort) = gateway_status_abort {
        if !abort.is_finished() {
            abort.abort();
            log_info!("Gateway status report task aborted");
        }
    }

    // Stop the query poller
    if let Some(sender) = poller_shutdown_sender {
        let _ = sender.send(());
        log_info!("Query poller shutdown signal sent");
    }

    // Stop the retry scheduler
    if let Some(sender) = retry_shutdown_sender {
        let _ = sender.send(());
        log_info!("Retry scheduler shutdown signal sent");
    }

    let sender_existed = shutdown_sender.is_some();
    let mut signal_delivered = false;
    if let Some(sender) = shutdown_sender {
        if sender.send(()).is_ok() {
            signal_delivered = true;
            emit_or_log(&app, "log", "Server stopping...");
        } else {
            emit_or_log(&app, "log", "Server already stopped");
            emit_or_log(&app, "running", false);
            log_info!("Dicom server message: {:?}", "Stopped");
        }
    } else {
        emit_or_log(&app, "log", "No running server to stop");
    }

    // Wait for the spawned receiver task to actually finish so the
    // `TcpListener` is dropped before we return. The accept loop polls
    // for shutdown every second, so a 5 second cap is generous; if it
    // ever blew through we abort the task to force the drop rather than
    // leaving the listener bound (AURA-2291).
    if let Some(handle) = receiver_task {
        if signal_delivered || sender_existed {
            let abort_handle = handle.abort_handle();
            match tokio::time::timeout(tokio::time::Duration::from_secs(5), handle).await {
                Ok(Ok(())) => {
                    log_info!("Receiver task exited cleanly");
                }
                Ok(Err(join_err)) => {
                    log_error!("Receiver task join error on stop: {}", join_err);
                }
                Err(_) => {
                    log_error!("Receiver task did not exit within 5s of shutdown signal; aborting");
                    abort_handle.abort();
                }
            }
        } else {
            handle.abort();
        }
    }

    Ok(())
}
