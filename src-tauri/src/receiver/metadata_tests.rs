#[cfg(test)]
mod tests {
    use crate::db::database::Database;
    use crate::receiver::metadata::{Metadata, StudyInfo};
    use dicom::core::{DataElement, VR};
    use dicom::dicom_value;
    use dicom::dictionary_std::tags;
    use dicom::object::InMemDicomObject;
    use sqlx::SqlitePool;

    fn instance_object(study_uid: &str, series_uid: &str) -> InMemDicomObject {
        InMemDicomObject::from_element_iter([
            DataElement::new(
                tags::STUDY_INSTANCE_UID,
                VR::UI,
                dicom_value!(Str, study_uid.to_string()),
            ),
            DataElement::new(
                tags::SERIES_INSTANCE_UID,
                VR::UI,
                dicom_value!(Str, series_uid.to_string()),
            ),
        ])
    }

    #[test]
    fn test_create_study_info_from_dicom() {
        let study_uid = "1.2.840.10008.1.2.3.4.5";
        let series_uid = "1.2.840.10008.1.2.3.4.5.1";

        // Create a DICOM object with some tags
        let obj = InMemDicomObject::from_element_iter([
            DataElement::new(
                tags::STUDY_INSTANCE_UID,
                VR::UI,
                dicom_value!(Str, study_uid),
            ),
            DataElement::new(
                tags::SERIES_INSTANCE_UID,
                VR::UI,
                dicom_value!(Str, series_uid),
            ),
            DataElement::new(tags::PATIENT_NAME, VR::PN, dicom_value!(Str, "Doe^John")),
            DataElement::new(tags::MODALITY, VR::CS, dicom_value!(Str, "CT")),
            DataElement::new(
                tags::STUDY_DESCRIPTION,
                VR::LO,
                dicom_value!(Str, "Brain CT"),
            ),
        ]);

        let result = Metadata::create_new_study_info(&obj, study_uid);

        assert!(result.is_ok());
        let study_info = result.unwrap();

        assert_eq!(study_info.study_uid, study_uid);
        assert_eq!(study_info.patient_name, Some("Doe^John".to_string()));
        assert_eq!(study_info.study_description, Some("Brain CT".to_string()));

        // Note: Series are not populated by create_new_study_info, they are added later in update_study_metadata_json
        // but create_new_study_info initializes the map
        assert!(study_info.series.is_empty());
    }

    #[test]
    fn test_create_study_info_missing_optional_tags() {
        let study_uid = "1.2.840.10008.1.2.3.4.5";

        // Minimal DICOM object
        let obj = InMemDicomObject::from_element_iter([DataElement::new(
            tags::STUDY_INSTANCE_UID,
            VR::UI,
            dicom_value!(Str, study_uid),
        )]);

        let result = Metadata::create_new_study_info(&obj, study_uid);

        assert!(result.is_ok());
        let study_info = result.unwrap();

        assert_eq!(study_info.study_uid, study_uid);
        assert!(study_info.patient_name.is_none());
        assert!(study_info.study_description.is_none());
    }

    #[test]
    fn test_study_info_without_calling_ae_title_deserialises() {
        let json = r#"{"study_uid":"1.2.3","series":{},"images":0,"series_count":0}"#;

        let study_info: StudyInfo =
            serde_json::from_str(json).expect("metadata written before this field should parse");

        assert!(study_info.calling_ae_title.is_none());
    }

    #[test]
    fn test_study_info_calling_ae_title_is_read_and_omitted_when_unset() {
        let json = r#"{"study_uid":"1.2.3","series":{},"images":0,"series_count":0,"calling_ae_title":"CT01"}"#;
        let study_info: StudyInfo = serde_json::from_str(json).unwrap();
        assert_eq!(study_info.calling_ae_title.as_deref(), Some("CT01"));

        let mut unset = study_info.clone();
        unset.calling_ae_title = None;
        let value = serde_json::to_value(&unset).unwrap();
        assert!(value.get("calling_ae_title").is_none());
    }

    #[test]
    fn test_conflicting_calling_ae_title() {
        assert_eq!(
            Metadata::conflicting_calling_ae_title(Some("CT01"), Some("MR02")),
            Some("CT01".to_string())
        );
        assert_eq!(
            Metadata::conflicting_calling_ae_title(Some("CT01"), Some("CT01")),
            None
        );
        assert_eq!(
            Metadata::conflicting_calling_ae_title(None, Some("MR02")),
            None
        );
        assert_eq!(
            Metadata::conflicting_calling_ae_title(Some("CT01"), None),
            None
        );
        assert_eq!(Metadata::conflicting_calling_ae_title(None, None), None);
    }

    #[test]
    fn test_conflicting_calling_ae_title_ignores_blank_stored_title() {
        assert_eq!(
            Metadata::conflicting_calling_ae_title(Some(""), Some("MR02")),
            None
        );
        assert_eq!(
            Metadata::conflicting_calling_ae_title(Some("   "), Some("MR02")),
            None
        );
    }

    #[tokio::test]
    async fn test_update_study_metadata_keeps_first_calling_ae_title() {
        let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
        let database = Database::new_for_test(pool).await;
        let out_dir = tempfile::TempDir::new().unwrap();
        let study_uid = "1.2.840.10008.1.2.3.4.7";
        let obj = instance_object(study_uid, "1.2.840.10008.1.2.3.4.7.1");

        let first = Metadata::update_study_metadata_json(&database, out_dir.path(), &obj, "CT01")
            .await
            .unwrap();
        assert_eq!(first, None);

        let second = Metadata::update_study_metadata_json(&database, out_dir.path(), &obj, "MR02")
            .await
            .unwrap();
        assert_eq!(second.as_deref(), Some("CT01"));

        let study = database.get_study_by_uid(study_uid).await.unwrap();
        assert_eq!(study.calling_ae_title.as_deref(), Some("CT01"));

        let json_path = out_dir.path().join(format!("{study_uid}.json"));
        let json: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(json_path).unwrap()).unwrap();
        assert_eq!(json["studies"][study_uid]["calling_ae_title"], "CT01");
    }

    #[tokio::test]
    async fn test_invalid_first_calling_ae_title_is_not_stored_and_later_valid_title_is() {
        let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
        let database = Database::new_for_test(pool).await;
        let out_dir = tempfile::TempDir::new().unwrap();

        for (index, invalid) in ["CT\\01", "CT\t01"].into_iter().enumerate() {
            let study_uid = format!("1.2.840.10008.1.2.3.5.{index}");
            let obj = instance_object(&study_uid, &format!("{study_uid}.1"));

            let first =
                Metadata::update_study_metadata_json(&database, out_dir.path(), &obj, invalid)
                    .await
                    .unwrap();
            assert_eq!(first, None, "invalid first title must not conflict");

            let stored = database.get_study_by_uid(&study_uid).await.unwrap();
            assert_eq!(
                stored.calling_ae_title, None,
                "invalid title {invalid:?} must not be stored"
            );

            let json_path = out_dir.path().join(format!("{study_uid}.json"));
            let json: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(json_path).unwrap()).unwrap();
            assert!(json["studies"][&study_uid]
                .get("calling_ae_title")
                .is_none());

            let second =
                Metadata::update_study_metadata_json(&database, out_dir.path(), &obj, "MR02")
                    .await
                    .unwrap();
            assert_eq!(second, None, "a stored invalid title cannot conflict");

            let stored = database.get_study_by_uid(&study_uid).await.unwrap();
            assert_eq!(stored.calling_ae_title.as_deref(), Some("MR02"));
        }
    }
}
