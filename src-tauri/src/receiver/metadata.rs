use crate::aura::aura_api::validate_calling_ae_title;
use crate::db::database::Database;
use crate::db::models::Study;
use crate::receiver::dicom_server::DICOMServer;
use crate::{log_debug, log_error, log_info};
use dicom::object::InMemDicomObject;
use dicom_dictionary_std::tags;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct Metadata {}

/// Represents a DICOM study in the JSON format
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StudyInfo {
    pub study_uid: String,
    pub study_description: Option<String>,
    pub institution_name: Option<String>,
    pub institution_address: Option<String>,
    pub patient_id: Option<String>,
    pub other_patient_ids: Option<String>,
    pub accession_no: Option<String>,
    pub patient_name: Option<String>,
    pub issuer_of_patient_id: Option<String>,
    pub patient_birth_date: Option<String>,
    pub patient_sex: Option<String>,
    pub referring_physician_name: Option<String>,
    pub study_date: Option<String>,
    pub study_time: Option<String>,
    pub tz_offset: Option<String>,
    /// AE title of the modality that first sent the study. Mirrors the
    /// `studies` row. Left out of the JSON when unset, so older files parse
    /// and are not rewritten with an extra key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calling_ae_title: Option<String>,
    pub series: HashMap<String, self::SeriesInfo>,
    pub images: usize,
    pub series_count: usize,
}

/// Represents a DICOM series in the JSON format
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SeriesInfo {
    pub study_instance_uid: String,
    pub series_instance_uid: String,
    pub modality: Option<String>,
    pub series_description: Option<String>,
    pub body_part_examined: Option<String>,
    pub series_date: Option<String>,
    pub series_time: Option<String>,
}

impl Metadata {
    /// Update the study metadata JSON file with study_uid as the key
    ///
    /// `calling_ae_title` is the trimmed AE title of the sending association.
    /// The first title stored for a study is kept. When a different title was
    /// already stored, that stored title is returned so the caller can log it.
    pub async fn update_study_metadata_json(
        database: &Database,
        out_path: &Path,
        obj: &InMemDicomObject,
        calling_ae_title: &str,
    ) -> Result<Option<String>, Box<dyn std::error::Error>> {
        // Extract required tags for study and series info
        let study_uid = DICOMServer::extract_string_tag(obj, tags::STUDY_INSTANCE_UID)?;
        let series_uid = DICOMServer::extract_string_tag(obj, tags::SERIES_INSTANCE_UID)?;

        // Path to the JSON metadata file
        let study_path = out_path.join(study_uid.clone());
        let json_path = out_path.join(study_uid.clone() + ".json");

        // Create new HashMap for studies if no file exists or load existing
        let mut studies_map: HashMap<String, StudyInfo> = if json_path.exists() {
            // Read and parse existing JSON file
            let json_content = fs::read_to_string(&json_path)
                .map_err(|e| format!("Failed to read study metadata file: {}", e))?;

            let json_value: Value = serde_json::from_str(&json_content)
                .map_err(|e| format!("Failed to parse study metadata JSON: {}", e))?;

            // Extract the studies object
            if let Some(studies) = json_value.get("studies").and_then(|s| s.as_object()) {
                // Convert to our HashMap
                let mut map = HashMap::new();
                for (study_id, study_value) in studies {
                    match serde_json::from_value::<StudyInfo>(study_value.clone()) {
                        Ok(study_info) => {
                            map.insert(study_id.clone(), study_info);
                        }
                        Err(e) => {
                            log_error!("Failed to deserialize study info for {}: {}", study_id, e);
                            // Continue with other studies
                        }
                    }
                }
                map
            } else {
                HashMap::new()
            }
        } else {
            HashMap::new()
        };

        // Get or create the study info
        let study_info = studies_map.entry(study_uid.clone()).or_insert_with(|| {
            // Create new study info
            Self::create_new_study_info(obj, &study_uid).unwrap_or_else(|e| {
                log_error!("Error creating study info: {}", e);
                // Return a default study info with only the UID
                StudyInfo {
                    study_uid: study_uid.clone(),
                    study_description: None,
                    institution_name: None,
                    institution_address: None,
                    patient_id: None,
                    other_patient_ids: None,
                    accession_no: None,
                    patient_name: None,
                    issuer_of_patient_id: None,
                    patient_birth_date: None,
                    patient_sex: None,
                    referring_physician_name: None,
                    study_date: None,
                    study_time: None,
                    tz_offset: None,
                    calling_ae_title: None,
                    series: HashMap::new(),
                    images: 0,
                    series_count: 0,
                }
            })
        });

        // Update or add series info
        let series_info = SeriesInfo {
            study_instance_uid: study_uid.clone(),
            series_instance_uid: series_uid.clone(),
            modality: DICOMServer::extract_string_tag_optional(obj, tags::MODALITY),
            series_description: DICOMServer::extract_string_tag_optional(
                obj,
                tags::SERIES_DESCRIPTION,
            ),
            body_part_examined: DICOMServer::extract_string_tag_optional(
                obj,
                tags::BODY_PART_EXAMINED,
            ),
            series_date: DICOMServer::extract_string_tag_optional(obj, tags::SERIES_DATE),
            series_time: DICOMServer::extract_string_tag_optional(obj, tags::SERIES_TIME),
        };

        // Add or update the series info
        study_info.series.insert(series_uid, series_info);

        let series_count = study_info.series.len();

        // Update counts
        study_info.series_count = series_count;

        // Count images (one approach is to count DCM files in the study directory)
        let mut image_count = 0;
        for _entry in walkdir::WalkDir::new(study_path)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| e.path().extension().is_some_and(|ext| ext == "dcm"))
        {
            image_count += 1;
        }
        study_info.images = image_count;

        // Get database from app state
        // let database = app_handle.state::<Database>();

        // Only a title Aura can use may claim the study. An invalid title is
        // stored as missing, so a later valid title from another AE still can.
        let incoming_calling_ae_title = match validate_calling_ae_title(calling_ae_title) {
            Ok(title) => Some(title),
            Err(reason) => {
                // Debug, not info: this runs once per instance, and a
                // 2,000-instance study would otherwise ship 2,000 lines.
                log_debug!(
                    "Not storing calling AE title for study {:?}: {}",
                    study_uid,
                    reason
                );
                None
            }
        };

        // Create or update a study
        let new_study = Study {
            id: None,
            study_uid: study_uid.clone(),
            study_description: DICOMServer::extract_string_tag_optional(
                obj,
                tags::STUDY_DESCRIPTION,
            ),
            institution_name: DICOMServer::extract_string_tag_optional(obj, tags::INSTITUTION_NAME),
            institution_address: DICOMServer::extract_string_tag_optional(
                obj,
                tags::INSTITUTION_ADDRESS,
            ),
            patient_id: DICOMServer::extract_string_tag_optional(obj, tags::PATIENT_ID),
            other_patient_ids: DICOMServer::extract_string_tag_optional(
                obj,
                tags::OTHER_PATIENT_NAMES,
            ),
            accession_no: DICOMServer::extract_string_tag_optional(obj, tags::ACCESSION_NUMBER),
            patient_name: DICOMServer::extract_string_tag_optional(obj, tags::PATIENT_NAME),
            issuer_of_patient_id: DICOMServer::extract_string_tag_optional(
                obj,
                tags::ISSUER_OF_PATIENT_ID,
            ),
            patient_birth_date: DICOMServer::extract_string_tag_optional(
                obj,
                tags::PATIENT_BIRTH_DATE,
            ),
            patient_sex: DICOMServer::extract_string_tag_optional(obj, tags::PATIENT_SEX),
            referring_physician_name: DICOMServer::extract_string_tag_optional(
                obj,
                tags::REFERRING_PHYSICIAN_NAME,
            ),
            study_date: DICOMServer::extract_string_tag_optional(obj, tags::STUDY_DATE),
            study_time: DICOMServer::extract_string_tag_optional(obj, tags::STUDY_TIME),
            tz_offset: None, // TZ offset isn't directly in standard DICOM tags
            calling_ae_title: incoming_calling_ae_title.map(str::to_string),
            images: image_count as i64,
            series_count: series_count as i64,
            status: "".to_string(),
            attempts: 0,
            last_attempt_at: None,
            next_retry_at: None,
            last_error: None,
            created_at: Default::default(),
            updated_at: Default::default(),
            sent_at: None,
        };

        let study = database.create_or_update_study(new_study).await?;
        log_info!("Created/updated study: {}", study.study_uid);

        let conflicting_calling_ae_title = Self::conflicting_calling_ae_title(
            study.calling_ae_title.as_deref(),
            incoming_calling_ae_title,
        );

        // Mirror the title the database kept, so the JSON never disagrees with the row.
        if let Some(study_info) = studies_map.get_mut(&study_uid) {
            study_info.calling_ae_title = study.calling_ae_title.clone();
        }

        // Create the final JSON object with the studies map
        let json_obj = json!({
            "studies": studies_map,
            "status": "IN-PROGRESS",
        });

        // Write the JSON to file
        fs::write(&json_path, serde_json::to_string_pretty(&json_obj)?)
            .map_err(|e| format!("Failed to write study metadata file: {}", e))?;

        log_info!("Updated study metadata JSON: {}", json_path.display());

        Ok(conflicting_calling_ae_title)
    }

    /// Returns the stored AE title when it differs from the incoming one.
    ///
    /// A study keeps the first title it was stored with. A difference means a
    /// second modality sent instances for the same study.
    pub(crate) fn conflicting_calling_ae_title(
        stored: Option<&str>,
        incoming: Option<&str>,
    ) -> Option<String> {
        let stored = stored.map(str::trim).filter(|title| !title.is_empty());
        match (stored, incoming) {
            (Some(stored), Some(incoming)) if stored != incoming => Some(stored.to_string()),
            _ => None,
        }
    }
    /// Create a new StudyInfo object from a DICOM object
    pub fn create_new_study_info(
        obj: &InMemDicomObject,
        study_uid: &str,
    ) -> Result<StudyInfo, Box<dyn std::error::Error>> {
        Ok(StudyInfo {
            study_uid: study_uid.to_string(),
            study_description: DICOMServer::extract_string_tag_optional(
                obj,
                tags::STUDY_DESCRIPTION,
            ),
            institution_name: DICOMServer::extract_string_tag_optional(obj, tags::INSTITUTION_NAME),
            institution_address: DICOMServer::extract_string_tag_optional(
                obj,
                tags::INSTITUTION_ADDRESS,
            ),
            patient_id: DICOMServer::extract_string_tag_optional(obj, tags::PATIENT_ID),
            other_patient_ids: DICOMServer::extract_string_tag_optional(
                obj,
                tags::OTHER_PATIENT_NAMES,
            ),
            accession_no: DICOMServer::extract_string_tag_optional(obj, tags::ACCESSION_NUMBER),
            patient_name: DICOMServer::extract_string_tag_optional(obj, tags::PATIENT_NAME),
            issuer_of_patient_id: DICOMServer::extract_string_tag_optional(
                obj,
                tags::ISSUER_OF_PATIENT_ID,
            ),
            patient_birth_date: DICOMServer::extract_string_tag_optional(
                obj,
                tags::PATIENT_BIRTH_DATE,
            ),
            patient_sex: DICOMServer::extract_string_tag_optional(obj, tags::PATIENT_SEX),
            referring_physician_name: DICOMServer::extract_string_tag_optional(
                obj,
                tags::REFERRING_PHYSICIAN_NAME,
            ),
            study_date: DICOMServer::extract_string_tag_optional(obj, tags::STUDY_DATE),
            study_time: DICOMServer::extract_string_tag_optional(obj, tags::STUDY_TIME),
            tz_offset: None, // TZ offset isn't directly in standard DICOM tags
            calling_ae_title: None,
            series: HashMap::new(),
            images: 0,
            series_count: 0,
        })
    }

    /// Update the study metadata JSON file with study_uid as the key
    pub async fn update_study_metadata_status(
        database: &Database,
        study_uid: String,
        status: &str,
    ) -> Result<(), Box<dyn std::error::Error>> {
        // let database = app_handle.state::<Database>();

        database.update_study_status(&study_uid, status).await?;
        log_info!("Updated study status: {} -> {}", study_uid, status);

        Ok(())
    }
}
