use crate::aura::api_error::handle_api_response;
use crate::aura::query_api::{MoveResolveOutcome, QueryApiClient};
use crate::db::database::Database;
use crate::query::models::{
    CfindResult, FindStudiesResponse, FindStudyRequest, MoveResolveRequest, PendingEchosResponse,
    PendingJobsResponse, PendingQueriesResponse, ServicesResponse,
};
use crate::{load_config, log_debug, log_info};
use anyhow::Error;
use reqwest::{Client, Response};
use serde_json::{json, Map, Value};
use std::fs;
use tauri::{AppHandle, Manager};

/// Name of the calling AE title field, both at the top level of the upload init
/// payload and on each study in the metadata JSON.
const CALLING_AE_TITLE_FIELD: &str = "calling_ae_title";

/// Longest calling AE title Aura accepts. Matches the DICOM AE value length.
const MAX_CALLING_AE_TITLE_LEN: usize = 16;

#[derive(Clone, Debug)]
pub struct AuraApi {
    client: Client,
    app_handle: AppHandle,
}

impl AuraApi {
    pub fn new(app: AppHandle) -> Self {
        Self {
            client: Client::new(),
            app_handle: app,
        }
    }

    /// Build a [`QueryApiClient`] from the current Tauri config.
    ///
    /// This resolves the base URL and API key from the Tauri Store so the
    /// underlying client can be constructed without a Tauri dependency.
    ///
    /// Fails, so no request is sent, when the Aurabox URL is invalid.
    fn query_client(&self) -> anyhow::Result<QueryApiClient> {
        let config = load_config(self.app_handle.clone());
        let endpoint = config.get_api_endpoint().map_err(anyhow::Error::msg)?;
        Ok(QueryApiClient::new(endpoint, config.api_key))
    }

    pub async fn upload_config(&self) -> anyhow::Result<Value> {
        let config = load_config(self.app_handle.clone());

        let url = format!(
            "{}/api/bounce/config",
            config.get_api_endpoint().map_err(anyhow::Error::msg)?
        );

        println!("pulling uploader config (url: {})", url);

        let response = self
            .client
            .get(&url)
            .header("Content-Type", "application/json")
            .header("Authorization", format!("Bearer {}", config.api_key))
            .send()
            .await?;

        log_info!("uploader config status {}", response.status());

        Self::handle_response(response).await
    }

    pub async fn upload_init(
        &self,
        study_uid: String,
        signature: String,
        upload_id: String,
    ) -> anyhow::Result<Value> {
        println!(
            "upload_start (study_uid: {}), (signature: {}), (signature: {})",
            study_uid, signature, upload_id
        );

        let config = load_config(self.app_handle.clone());
        let json_path = config
            .resolve_metadata_path(&study_uid)
            .map_err(anyhow::Error::msg)?;

        let json_content = fs::read_to_string(&json_path)?;
        let json_value: Value = serde_json::from_str::<Value>(&json_content)?;
        let studies = json_value.get("studies").ok_or_else(|| {
            anyhow::anyhow!("metadata for study {:?} has no studies object", study_uid)
        })?;

        // Check for a retrieve marker file. If present, the study was
        // retrieved via C-MOVE and we know the Aura patient_id to include
        // in the upload init so the transfer is auto-matched to the patient.
        let retrieve_marker_path = config
            .resolve_retrieve_marker_path(&study_uid)
            .map_err(anyhow::Error::msg)?;

        log_info!(
            "upload_init: checking for retrieve marker at {:?} (exists={})",
            retrieve_marker_path,
            retrieve_marker_path.exists(),
        );

        let patient_id = fs::read_to_string(&retrieve_marker_path).ok();

        if patient_id.is_some() {
            // The patient_id value stays out of the log: Info lines are
            // shipped off-site when remote logging is on.
            log_info!("upload_init: found retrieve marker for study {}", study_uid,);
        } else {
            log_info!(
                "upload_init: no retrieve marker found for study {}",
                study_uid,
            );
        }

        let recorded_calling_ae_title = self
            .recorded_calling_ae_title(&study_uid, &json_value)
            .await;
        match recorded_calling_ae_title.as_deref() {
            None => {
                log_debug!(
                    "upload_init: no calling AE title recorded for study {:?}",
                    study_uid
                );
            }
            Some(raw) => {
                if let Err(reason) = validate_calling_ae_title(raw) {
                    log_info!(
                        "upload_init: not sending calling AE title for study {:?}: {}",
                        study_uid,
                        reason
                    );
                }
            }
        }

        let url = format!(
            "{}/api/bounce/upload/init",
            config.get_api_endpoint().map_err(anyhow::Error::msg)?
        );

        let payload = build_upload_init_payload(
            studies,
            &signature,
            &upload_id,
            patient_id.as_deref(),
            recorded_calling_ae_title.as_deref(),
        );

        let response = self
            .client
            .post(&url)
            .json(&payload)
            .header("Content-Type", "application/json")
            .header("Accepts", "application/json")
            .header("Authorization", format!("Bearer {}", config.api_key))
            .send()
            .await?;

        Self::handle_response(response).await
    }

    /// Returns the calling AE title recorded for a study, before validation.
    ///
    /// Reads the `studies` row and hands the result to
    /// [`resolve_recorded_calling_ae_title`], which picks the title to use.
    async fn recorded_calling_ae_title(
        &self,
        study_uid: &str,
        json_value: &Value,
    ) -> Option<String> {
        let study_row = match self.app_handle.try_state::<Database>() {
            Some(database) => database
                .get_study_by_uid(study_uid)
                .await
                .map(|study| study.calling_ae_title),
            None => Err(anyhow::anyhow!("database state is not managed")),
        };
        if let Err(err) = &study_row {
            log_debug!(
                "upload_init: no studies row for study {:?}: {}",
                study_uid,
                err
            );
        }

        resolve_recorded_calling_ae_title(study_row, study_uid, json_value)
    }

    pub async fn upload_save(
        &self,
        upload_id: String,
        assembly_id: String,
        method: &str,
    ) -> anyhow::Result<Value> {
        println!(
            "upload_update (upload_id: {}), (assembly_id: {})",
            upload_id, assembly_id
        );

        let config = load_config(self.app_handle.clone());
        let path = match method {
            "complete" => "complete".to_string(),
            _ => "start".to_string(),
        };

        let url = format!(
            "{}/api/bounce/upload/{}",
            config.get_api_endpoint().map_err(anyhow::Error::msg)?,
            path
        );

        log_info!("upload_save url {}", url);
        log_info!("upload_save assembly_id {}", assembly_id);
        log_info!("upload_save upload_id {}", upload_id);

        let response = self
            .client
            .post(&url)
            .json(&json!({
                "assembly_id" : assembly_id,
                "type": "lift",
                "upload_id" : upload_id,
            }))
            .header("Content-Type", "application/json")
            .header("Accepts", "application/json")
            .header("Authorization", format!("Bearer {}", config.api_key))
            .send()
            .await?;

        Self::handle_response(response).await
    }

    // -----------------------------------------------------------------------
    // C-FIND query polling endpoints
    //
    // These delegate to [`QueryApiClient`] which contains the HTTP logic
    // and can be tested independently with a mock HTTP server.
    // -----------------------------------------------------------------------

    /// Fetch pending C-FIND queries from Aurabox for this gateway.
    pub async fn fetch_pending_queries(&self) -> anyhow::Result<PendingQueriesResponse> {
        self.query_client()?.fetch_pending_queries().await
    }

    /// Fetch configured DICOM services (remote PACS) from Aurabox.
    pub async fn fetch_services(&self) -> anyhow::Result<ServicesResponse> {
        self.query_client()?.fetch_services().await
    }

    /// Post C-FIND results back to Aurabox.
    pub async fn post_query_results(
        &self,
        query_id: &str,
        results: Vec<CfindResult>,
    ) -> anyhow::Result<Value> {
        log_info!("Posting C-FIND results for query {}", query_id);
        self.query_client()?
            .post_query_results(query_id, results)
            .await
    }

    /// Query Aura's study database on behalf of an inbound C-FIND from a
    /// connected SCU.
    ///
    /// Calls `POST /api/bounce/find` and returns the matching studies.
    #[allow(dead_code)] // called from dicom_server at runtime
    pub async fn find_studies(
        &self,
        request: &FindStudyRequest,
    ) -> anyhow::Result<FindStudiesResponse> {
        self.query_client()?.find_studies(request).await
    }

    /// Report a C-FIND query failure to Aurabox.
    pub async fn post_query_failed(&self, query_id: &str, error: String) -> anyhow::Result<Value> {
        log_info!("Posting C-FIND failure for query {}", query_id);
        self.query_client()?
            .post_query_failed(query_id, error)
            .await
    }

    // -------------------------------------------------------------------
    // Unified jobs polling endpoint
    //
    // Returns a tagged-union list of retrieves and sends in one call.
    // -------------------------------------------------------------------

    /// Fetch all pending jobs (retrieves + sends) for this gateway.
    pub async fn fetch_pending_jobs(&self) -> anyhow::Result<PendingJobsResponse> {
        self.query_client()?.fetch_pending_jobs().await
    }

    // -------------------------------------------------------------------
    // Workstation-initiated retrieve resolution (Bounce as C-MOVE / C-GET SCP)
    // -------------------------------------------------------------------

    /// Resolve a study UID to a WADO-RS source so Bounce can serve a
    /// workstation-initiated retrieve.
    #[allow(dead_code)] // called from dicom_server at runtime via QueryApiClient
    pub async fn resolve_move(
        &self,
        request: &MoveResolveRequest,
    ) -> anyhow::Result<MoveResolveOutcome> {
        self.query_client()?.resolve_move(request).await
    }

    // -------------------------------------------------------------------
    // C-MOVE retrieve lifecycle endpoints
    // -------------------------------------------------------------------

    /// Report a C-MOVE retrieve as completed to Aurabox.
    pub async fn post_retrieve_completed(&self, retrieve_id: &str) -> anyhow::Result<Value> {
        log_info!("Posting C-MOVE retrieve completed for {}", retrieve_id);
        self.query_client()?
            .post_retrieve_completed(retrieve_id)
            .await
    }

    /// Report a C-MOVE retrieve failure to Aurabox.
    pub async fn post_retrieve_failed(
        &self,
        retrieve_id: &str,
        error: String,
    ) -> anyhow::Result<Value> {
        log_info!("Posting C-MOVE retrieve failure for {}", retrieve_id);
        self.query_client()?
            .post_retrieve_failed(retrieve_id, error)
            .await
    }

    // -------------------------------------------------------------------
    // C-STORE send lifecycle endpoints
    // -------------------------------------------------------------------

    /// Report mid-send progress to Aurabox.
    pub async fn post_send_progress(
        &self,
        send_id: &str,
        instances_sent: u32,
        instance_count: Option<u32>,
    ) -> anyhow::Result<Value> {
        self.query_client()?
            .post_send_progress(send_id, instances_sent, instance_count)
            .await
    }

    /// Mark a send as completed.
    pub async fn post_send_completed(&self, send_id: &str) -> anyhow::Result<Value> {
        log_info!("Posting C-STORE send completed for {}", send_id);
        self.query_client()?.post_send_completed(send_id).await
    }

    /// Report a send failure to Aurabox.
    pub async fn post_send_failed(&self, send_id: &str, error: String) -> anyhow::Result<Value> {
        log_info!("Posting C-STORE send failure for {}", send_id);
        self.query_client()?.post_send_failed(send_id, error).await
    }

    // -------------------------------------------------------------------
    // C-ECHO verification lifecycle endpoints
    // -------------------------------------------------------------------

    /// Fetch pending C-ECHO verifications for this gateway.
    pub async fn fetch_pending_echos(&self) -> anyhow::Result<PendingEchosResponse> {
        self.query_client()?.fetch_pending_echos().await
    }

    /// Report a C-ECHO as completed to Aurabox.
    pub async fn post_echo_completed(&self, echo_id: &str) -> anyhow::Result<Value> {
        log_info!("Posting C-ECHO completed for {}", echo_id);
        self.query_client()?.post_echo_completed(echo_id).await
    }

    /// Report a C-ECHO failure to Aurabox.
    pub async fn post_echo_failed(&self, echo_id: &str, error: String) -> anyhow::Result<Value> {
        log_info!("Posting C-ECHO failure for {}", echo_id);
        self.query_client()?.post_echo_failed(echo_id, error).await
    }

    async fn handle_response(response: Response) -> Result<Value, Error> {
        handle_api_response(response).await
    }
}

/// Chooses the calling AE title to use for a study.
///
/// The `studies` row wins when it holds a non-blank title. Otherwise the metadata
/// JSON is used. A failed row lookup counts as no row. A blank title counts as
/// missing in both places.
pub(crate) fn resolve_recorded_calling_ae_title(
    study_row: anyhow::Result<Option<String>>,
    study_uid: &str,
    json_value: &Value,
) -> Option<String> {
    let from_row = study_row
        .ok()
        .flatten()
        .filter(|title| !title.trim().is_empty());

    from_row.or_else(|| {
        json_value
            .get("studies")
            .and_then(|studies| studies.get(study_uid))
            .and_then(|study| study.get(CALLING_AE_TITLE_FIELD))
            .and_then(Value::as_str)
            .filter(|title| !title.trim().is_empty())
            .map(str::to_string)
    })
}

/// Checks a recorded calling AE title against the rules Aura applies.
///
/// Aura accepts 1 to 16 printable ASCII characters with no backslash, matched
/// exactly after trimming. Returns the trimmed title, or the reason it cannot be sent.
pub(crate) fn validate_calling_ae_title(raw: &str) -> Result<&str, &'static str> {
    let title = raw.trim();
    if title.is_empty() {
        return Err("title is empty");
    }
    if !title.bytes().all(|byte| (0x20..=0x7E).contains(&byte)) {
        return Err("title has non-printable or non-ASCII characters");
    }
    if title.contains('\\') {
        return Err("title contains a backslash");
    }
    if title.len() > MAX_CALLING_AE_TITLE_LEN {
        return Err("title is longer than 16 characters");
    }
    Ok(title)
}

/// Builds the body for `POST /api/bounce/upload/init`.
///
/// `recorded_calling_ae_title` goes out as the top-level `calling_ae_title` only
/// when it passes [`validate_calling_ae_title`]. Otherwise the key is left out.
pub(crate) fn build_upload_init_payload(
    studies: &Value,
    signature: &str,
    upload_id: &str,
    patient_id: Option<&str>,
    recorded_calling_ae_title: Option<&str>,
) -> Value {
    let mut payload = Map::new();
    payload.insert(
        "studies".to_string(),
        studies_without_nested_calling_ae_title(studies),
    );
    payload.insert("mode".to_string(), json!("bulk"));
    payload.insert("type".to_string(), json!("lift"));
    payload.insert("signature".to_string(), json!(signature));
    payload.insert("upload_id".to_string(), json!(upload_id));

    if let Some(patient_id) = patient_id {
        payload.insert("patient_id".to_string(), json!(patient_id));
    }

    let sendable_calling_ae_title =
        recorded_calling_ae_title.and_then(|raw| validate_calling_ae_title(raw).ok());
    if let Some(title) = sendable_calling_ae_title {
        payload.insert(CALLING_AE_TITLE_FIELD.to_string(), json!(title));
    }

    Value::Object(payload)
}

/// Copies `studies` without the per-study `calling_ae_title` copy.
///
/// The title goes at the top level of the payload only. The `studies` map keeps
/// the shape Aura already accepts.
fn studies_without_nested_calling_ae_title(studies: &Value) -> Value {
    let mut studies = studies.clone();
    if let Some(entries) = studies.as_object_mut() {
        for study in entries.values_mut() {
            if let Some(fields) = study.as_object_mut() {
                fields.remove(CALLING_AE_TITLE_FIELD);
            }
        }
    }
    studies
}
