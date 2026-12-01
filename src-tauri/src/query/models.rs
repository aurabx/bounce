use serde::{Deserialize, Serialize};
use std::fmt;

/// `Debug` stand-in for a field that may hold patient-identifying data.
///
/// Logs at Info and above are shipped off-site when remote logging is on, so
/// patient name, ID, birth date and accession number must never reach a log
/// line. This prints only whether the field was set.
pub(crate) struct Redacted<'a>(pub(crate) &'a Option<String>);

impl fmt::Debug for Redacted<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            Some(_) => f.write_str("<redacted>"),
            None => f.write_str("None"),
        }
    }
}

/// PACS connection details provided by Aurabox for each query.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct PacsService {
    pub ae_title: String,
    pub host: String,
    pub port: u16,
}

/// Filter criteria for a C-FIND query.
///
/// Populated fields act as match keys; `None` fields are omitted from the
/// query identifier (the PACS will not filter on them but may still return
/// the corresponding tag values as return keys).
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct QueryFilters {
    pub patient_name: Option<String>,
    pub patient_id: Option<String>,
    pub study_date: Option<String>,
    pub accession_number: Option<String>,
    pub modality: Option<String>,
    pub study_instance_uid: Option<String>,
}

/// Patient fields are redacted so filters can be logged safely.
impl fmt::Debug for QueryFilters {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("QueryFilters")
            .field("patient_name", &Redacted(&self.patient_name))
            .field("patient_id", &Redacted(&self.patient_id))
            .field("study_date", &self.study_date)
            .field("accession_number", &Redacted(&self.accession_number))
            .field("modality", &self.modality)
            .field("study_instance_uid", &self.study_instance_uid)
            .finish()
    }
}

/// A single pending query request fetched from Aurabox.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct PacsQueryRequest {
    pub id: String,
    pub service: PacsService,
    pub query_level: String,
    pub filters: QueryFilters,
}

/// The wrapper returned by `GET /api/bounce/queries/pending`.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct PendingQueriesResponse {
    pub queries: Vec<PacsQueryRequest>,
}

/// A single result from a C-FIND response.
///
/// Contains fields for STUDY-level, SERIES-level, and PATIENT-level queries.
/// Study-level fields (`study_date`, `study_instance_uid`, etc.) are
/// `None` for PATIENT-level results, and patient-level fields
/// (`patient_birth_date`, `patient_sex`, etc.) are `None` for
/// STUDY-level results.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct CfindResult {
    // Common fields (present at both levels)
    pub patient_name: Option<String>,
    pub patient_id: Option<String>,

    // Study-level fields
    pub study_date: Option<String>,
    pub study_time: Option<String>,
    pub study_description: Option<String>,
    pub accession_number: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub study_instance_uid: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub modality: Option<String>,
    pub modalities_in_study: Option<String>,
    pub number_of_series: Option<u32>,
    pub number_of_instances: Option<u32>,

    // Series-level fields
    #[serde(skip_serializing_if = "Option::is_none")]
    pub series_instance_uid: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub series_description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub series_number: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub series_date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub series_time: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body_part_examined: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub laterality: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub institution_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub referring_physician_name: Option<String>,

    // Patient-level fields
    #[serde(skip_serializing_if = "Option::is_none")]
    pub patient_birth_date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub patient_sex: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number_of_patient_related_studies: Option<u32>,
}

/// Payload sent to `POST /api/bounce/queries/{id}/results`.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct QueryResultsPayload {
    pub results: Vec<CfindResult>,
}

/// A DICOM service (remote PACS) configured in Aurabox.
///
/// Returned by `GET /api/bounce/queries/services`. This extends the
/// connection-only [`PacsService`] with an Aurabox `id` and a human-readable
/// `label` so the Bounce UI can display available PACS endpoints.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct DicomService {
    pub id: String,
    pub label: String,
    pub ae_title: String,
    pub host: String,
    pub port: u16,
}

/// Convert a [`DicomService`] into the lighter [`PacsService`] used by C-FIND
/// execution, discarding the Aurabox-specific `id` and `label` fields.
impl From<DicomService> for PacsService {
    fn from(svc: DicomService) -> Self {
        PacsService {
            ae_title: svc.ae_title,
            host: svc.host,
            port: svc.port,
        }
    }
}

/// The wrapper returned by `GET /api/bounce/queries/services`.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ServicesResponse {
    pub services: Vec<DicomService>,
}

/// Payload sent to `POST /api/bounce/queries/{id}/failed`.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct QueryFailedPayload {
    pub error: String,
}

// ---------------------------------------------------------------------------
// C-MOVE retrieve models
// ---------------------------------------------------------------------------

/// PACS service details included in a retrieve request.
///
/// Extends [`PacsService`] with an Aurabox service `id` so Bounce can
/// reference the service when reporting back.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct RetrieveService {
    pub id: String,
    pub ae_title: String,
    pub host: String,
    pub port: u16,
}

/// Convert a [`RetrieveService`] into the lighter [`PacsService`] used by
/// C-MOVE execution, discarding the Aurabox-specific `id` field.
impl From<RetrieveService> for PacsService {
    fn from(svc: RetrieveService) -> Self {
        PacsService {
            ae_title: svc.ae_title,
            host: svc.host,
            port: svc.port,
        }
    }
}

/// Payload sent to `POST /api/bounce/retrieves/{id}/failed`.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct RetrieveFailedPayload {
    pub error: String,
}

// ---------------------------------------------------------------------------
// Aura-find models (POST /api/bounce/find)
// ---------------------------------------------------------------------------

/// Request body sent to `POST /api/bounce/find`.
///
/// All fields are optional. Omitting a field means "no filter on this
/// attribute" (return all values). Field values follow DICOM wildcard
/// conventions: `*` = any sequence, `?` = single character.
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct FindStudyRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub patient_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub patient_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub study_date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accession_number: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub modality: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub study_instance_uid: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub study_description: Option<String>,
    /// Maximum results to return. Capped by Aura at 200.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
}

/// Patient fields are redacted so the request can be logged safely.
impl fmt::Debug for FindStudyRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FindStudyRequest")
            .field("patient_name", &Redacted(&self.patient_name))
            .field("patient_id", &Redacted(&self.patient_id))
            .field("study_date", &self.study_date)
            .field("accession_number", &Redacted(&self.accession_number))
            .field("modality", &self.modality)
            .field("study_instance_uid", &self.study_instance_uid)
            .field("study_description", &self.study_description)
            .field("limit", &self.limit)
            .finish()
    }
}

impl FindStudyRequest {
    /// Build a `FindStudyRequest` from a `QueryFilters` value.
    ///
    /// Only STUDY-level filters are supported; the `limit` field is left at
    /// its server-side default (200) unless the caller sets it explicitly.
    pub fn from_filters(filters: &QueryFilters) -> Self {
        Self {
            patient_name: filters.patient_name.clone(),
            patient_id: filters.patient_id.clone(),
            study_date: filters.study_date.clone(),
            accession_number: filters.accession_number.clone(),
            modality: filters.modality.clone(),
            study_instance_uid: filters.study_instance_uid.clone(),
            study_description: None,
            limit: None,
        }
    }
}

/// A single study returned by `POST /api/bounce/find`.
///
/// Field names mirror the DICOM C-FIND STUDY-level response shape used
/// by `PacsQueryResultsRequest` on the Aura side.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct FindStudyResult {
    pub study_instance_uid: Option<String>,
    pub study_date: Option<String>,
    pub study_time: Option<String>,
    pub study_description: Option<String>,
    pub accession_number: Option<String>,
    pub modalities_in_study: Option<serde_json::Value>,
    pub number_of_series: Option<u32>,
    pub number_of_instances: Option<u32>,
    pub institution_name: Option<String>,
    pub referring_physician_name: Option<String>,
    pub patient_name: Option<String>,
    pub patient_id: Option<String>,
    pub patient_birth_date: Option<String>,
    pub patient_sex: Option<String>,
}

impl FindStudyResult {
    /// Convert an Aura find result into a [`CfindResult`] that Bounce can
    /// encode into DICOM C-FIND response PDUs.
    pub fn into_cfind_result(self) -> CfindResult {
        // Aura returns modalities_in_study as an array (e.g. ["CT","MR"]).
        // DICOM represents it as a backslash-separated string.
        let modalities_in_study = match &self.modalities_in_study {
            Some(serde_json::Value::Array(arr)) => {
                let joined: Vec<String> = arr
                    .iter()
                    .filter_map(|v| v.as_str().map(String::from))
                    .collect();
                if joined.is_empty() {
                    None
                } else {
                    Some(joined.join("\\"))
                }
            }
            Some(serde_json::Value::String(s)) if !s.is_empty() => Some(s.clone()),
            _ => None,
        };

        CfindResult {
            patient_name: self.patient_name,
            patient_id: self.patient_id,
            study_date: self.study_date,
            study_time: self.study_time,
            study_description: self.study_description,
            accession_number: self.accession_number,
            study_instance_uid: self.study_instance_uid,
            modality: None,
            modalities_in_study,
            number_of_series: self.number_of_series,
            number_of_instances: self.number_of_instances,
            series_instance_uid: None,
            series_description: None,
            series_number: None,
            series_date: None,
            series_time: None,
            body_part_examined: None,
            laterality: None,
            institution_name: self.institution_name,
            referring_physician_name: self.referring_physician_name,
            patient_birth_date: self.patient_birth_date,
            patient_sex: self.patient_sex,
            number_of_patient_related_studies: None,
        }
    }
}

/// Response envelope returned by `POST /api/bounce/find`.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct FindStudiesResponse {
    pub studies: Vec<FindStudyResult>,
}

// ---------------------------------------------------------------------------
// Unified jobs endpoint (`GET /api/bounce/jobs/pending`)
// ---------------------------------------------------------------------------

/// Destination PACS service for an outbound C-STORE send.
///
/// Same connection shape as [`RetrieveService`], but conceptually distinct:
/// a retrieve fetches *from* a PACS, a send pushes *to* one.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct SendDestination {
    pub id: String,
    pub ae_title: String,
    pub host: String,
    pub port: u16,
}

impl From<SendDestination> for PacsService {
    fn from(svc: SendDestination) -> Self {
        PacsService {
            ae_title: svc.ae_title,
            host: svc.host,
            port: svc.port,
        }
    }
}

/// WADO-RS source describing where Bounce should fetch the study bytes from.
///
/// `wado_base_url` + `study_path` form the absolute URL to GET. `jwt` is a
/// short-lived, study-scoped bearer token minted by Aura at job creation time
/// and accepted by Uhura's WADO-RS surface. `study_id` is the Aura DB UUID of
/// the study, present on responses from the synchronous resolve endpoint and
/// useful for diagnostic logging — it's not required for the WADO fetch
/// itself.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct WadoSource {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub study_id: Option<String>,
    pub wado_base_url: String,
    pub study_path: String,
    pub jwt: String,
}

/// A retrieve job entry within the unified jobs payload.
#[derive(Serialize, Deserialize, Clone)]
pub struct RetrieveJob {
    pub id: String,
    pub service: RetrieveService,
    pub study_instance_uid: String,
    pub patient_id: Option<String>,
}

/// `patient_id` is redacted so the job can be logged safely.
impl fmt::Debug for RetrieveJob {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RetrieveJob")
            .field("id", &self.id)
            .field("service", &self.service)
            .field("study_instance_uid", &self.study_instance_uid)
            .field("patient_id", &Redacted(&self.patient_id))
            .finish()
    }
}

/// A send job entry within the unified jobs payload.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct SendJob {
    pub id: String,
    pub destination: SendDestination,
    pub study_instance_uid: String,
    /// `None` means send all series; `Some(_)` restricts to the listed UIDs.
    pub series_uids: Option<Vec<String>>,
    pub source: WadoSource,
}

/// Tagged-union representation of a pending job.
///
/// Aura discriminates on the `type` field:
///   - `"retrieve"` → C-MOVE pull from a remote PACS into Aurabox
///   - `"send"`     → C-STORE push from Aurabox out to a remote PACS
#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Job {
    Retrieve(RetrieveJob),
    Send(SendJob),
}

/// Wrapper returned by `GET /api/bounce/jobs/pending`.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct PendingJobsResponse {
    pub jobs: Vec<Job>,
}

/// Payload sent to `POST /api/bounce/sends/{id}/progress`.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct SendProgressPayload {
    pub instances_sent: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instance_count: Option<u32>,
}

/// Payload sent to `POST /api/bounce/sends/{id}/failed`.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct SendFailedPayload {
    pub error: String,
}

// ---------------------------------------------------------------------------
// C-ECHO verification models
//
// The Aura-side Connect-a-Modality wizard creates a pending echo when a new
// PACS is registered. Bounce polls for these, runs a DICOM C-ECHO against
// the target service, and reports back. Echos are intentionally separate
// from the unified `jobs` endpoint because they have no payload, take a
// few seconds at most, and are scoped to UI verification flows rather than
// the continuous DICOM workload.
// ---------------------------------------------------------------------------

/// PACS service details included in an echo job. Structurally identical to
/// [`RetrieveService`] but kept distinct so the verification flow can evolve
/// independently of the retrieve flow.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct EchoService {
    pub id: String,
    pub ae_title: String,
    pub host: String,
    pub port: u16,
}

/// Convert an [`EchoService`] into the lighter [`PacsService`] used by the
/// C-ECHO SCU, discarding the Aurabox-specific `id` field.
impl From<EchoService> for PacsService {
    fn from(svc: EchoService) -> Self {
        PacsService {
            ae_title: svc.ae_title,
            host: svc.host,
            port: svc.port,
        }
    }
}

/// A single pending C-ECHO verification fetched from Aurabox.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct EchoJob {
    pub id: String,
    pub service: EchoService,
}

/// Wrapper returned by `GET /api/bounce/echos/pending`.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct PendingEchosResponse {
    pub echos: Vec<EchoJob>,
}

/// Payload sent to `POST /api/bounce/echos/{id}/failed`.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct EchoFailedPayload {
    pub error: String,
}

// ---------------------------------------------------------------------------
// C-MOVE / C-GET SCP — workstation-initiated retrieves from Aurabox
// ---------------------------------------------------------------------------

/// Request body for `POST /api/bounce/move/resolve`.
///
/// `study_instance_uid` is mandatory. `move_destination_ae` is set when an
/// inbound C-MOVE-RQ was received (so Aura also resolves the destination
/// service); for C-GET, leave it `None`.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct MoveResolveRequest {
    pub study_instance_uid: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub move_destination_ae: Option<String>,
}

/// Destination DICOM service resolved by `move/resolve` for a C-MOVE-RQ.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct MoveDestination {
    pub id: String,
    pub ae_title: String,
    pub host: String,
    pub port: u16,
}

impl From<MoveDestination> for PacsService {
    fn from(svc: MoveDestination) -> Self {
        PacsService {
            ae_title: svc.ae_title,
            host: svc.host,
            port: svc.port,
        }
    }
}

/// Response body returned by `POST /api/bounce/move/resolve`.
///
/// `source` is always present when the study is resolvable in the gateway's
/// realm. `destination` is present only when the request included a
/// `move_destination_ae` and Aura matched it to a configured DICOM service
/// for the team with outbound sending enabled.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct MoveResolveResponse {
    pub source: WadoSource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub destination: Option<MoveDestination>,
}

// ---------------------------------------------------------------------------
// Gateway status report
//
// Sent once the DICOM receiver has bound its port. Receiver restarts happen on
// every settings save, so Aura's copy of this gateway's DICOM config stays
// current.
// ---------------------------------------------------------------------------

/// Payload sent to `POST /api/bounce/status`.
///
/// `port` is the port the receiver actually bound. It can differ from the
/// configured port, for example when the configured port is 0. `bind_ip` is
/// `None` when the receiver listens on all interfaces. The optional fields
/// serialise as JSON `null` rather than being omitted, because the API contract
/// lists every field in every request.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct GatewayStatusPayload {
    pub ae_title: String,
    pub port: u16,
    pub bind_ip: Option<String>,
    pub network_ip: Option<String>,
    pub version: Option<String>,
}
