#[cfg(test)]
mod tests {
    use crate::aura::aura_api::{
        build_upload_init_payload, resolve_recorded_calling_ae_title, validate_calling_ae_title,
    };
    use serde_json::{json, Value};

    fn studies_with_title() -> Value {
        json!({
            "1.2.3": {
                "study_uid": "1.2.3",
                "calling_ae_title": "CT01",
                "series": {},
                "images": 2,
                "series_count": 1
            }
        })
    }

    fn studies_without_title() -> Value {
        json!({
            "1.2.3": {
                "study_uid": "1.2.3",
                "series": {},
                "images": 2,
                "series_count": 1
            }
        })
    }

    fn metadata_with_title(title: &str) -> Value {
        json!({ "studies": { "1.2.3": { "study_uid": "1.2.3", "calling_ae_title": title } } })
    }

    fn metadata_without_title() -> Value {
        json!({ "studies": { "1.2.3": { "study_uid": "1.2.3" } } })
    }

    fn top_level_keys(payload: &Value) -> Vec<String> {
        let mut keys: Vec<String> = payload
            .as_object()
            .expect("payload is a JSON object")
            .keys()
            .cloned()
            .collect();
        keys.sort();
        keys
    }

    #[test]
    fn test_validate_accepts_printable_ascii_titles() {
        assert_eq!(validate_calling_ae_title("CT01"), Ok("CT01"));
        assert_eq!(validate_calling_ae_title("  MR 02  "), Ok("MR 02"));
        assert_eq!(
            validate_calling_ae_title("ABCDEFGHIJKLMNOP"),
            Ok("ABCDEFGHIJKLMNOP")
        );
    }

    #[test]
    fn test_validate_rejects_empty_titles() {
        assert!(validate_calling_ae_title("").is_err());
        assert!(validate_calling_ae_title("   ").is_err());
    }

    #[test]
    fn test_validate_rejects_titles_longer_than_16_characters() {
        assert!(validate_calling_ae_title("ABCDEFGHIJKLMNOPQ").is_err());
    }

    #[test]
    fn test_validate_rejects_backslash() {
        assert!(validate_calling_ae_title("CT\\01").is_err());
    }

    #[test]
    fn test_validate_rejects_non_printable_and_non_ascii() {
        assert!(validate_calling_ae_title("CT\t01").is_err());
        assert!(validate_calling_ae_title("CT\u{e9}01").is_err());
    }

    #[test]
    fn test_payload_includes_valid_calling_ae_title_at_top_level() {
        let payload =
            build_upload_init_payload(&studies_with_title(), "sig", "upload-1", None, Some("CT01"));

        assert_eq!(payload["calling_ae_title"], "CT01");
        assert_eq!(payload["mode"], "bulk");
        assert_eq!(payload["type"], "lift");
        assert_eq!(payload["signature"], "sig");
        assert_eq!(payload["upload_id"], "upload-1");
        assert!(payload.get("patient_id").is_none());
    }

    #[test]
    fn test_payload_studies_match_input_without_nested_calling_ae_title() {
        let payload =
            build_upload_init_payload(&studies_with_title(), "sig", "upload-1", None, Some("CT01"));

        assert_eq!(payload["studies"], studies_without_title());
    }

    #[test]
    fn test_payload_top_level_keys_without_patient_id() {
        let with_title =
            build_upload_init_payload(&studies_with_title(), "sig", "upload-1", None, Some("CT01"));
        assert_eq!(
            top_level_keys(&with_title),
            vec![
                "calling_ae_title",
                "mode",
                "signature",
                "studies",
                "type",
                "upload_id"
            ]
        );

        let without_title =
            build_upload_init_payload(&studies_with_title(), "sig", "upload-1", None, None);
        assert_eq!(
            top_level_keys(&without_title),
            vec!["mode", "signature", "studies", "type", "upload_id"]
        );
    }

    #[test]
    fn test_payload_top_level_keys_with_patient_id() {
        let with_title = build_upload_init_payload(
            &studies_with_title(),
            "sig",
            "upload-1",
            Some("P-123"),
            Some("CT01"),
        );
        assert_eq!(
            top_level_keys(&with_title),
            vec![
                "calling_ae_title",
                "mode",
                "patient_id",
                "signature",
                "studies",
                "type",
                "upload_id"
            ]
        );

        let without_title = build_upload_init_payload(
            &studies_with_title(),
            "sig",
            "upload-1",
            Some("P-123"),
            None,
        );
        assert_eq!(
            top_level_keys(&without_title),
            vec![
                "mode",
                "patient_id",
                "signature",
                "studies",
                "type",
                "upload_id"
            ]
        );
    }

    #[test]
    fn test_payload_omits_calling_ae_title_when_absent() {
        let payload =
            build_upload_init_payload(&studies_with_title(), "sig", "upload-1", None, None);

        assert!(payload.get("calling_ae_title").is_none());
    }

    #[test]
    fn test_payload_omits_invalid_calling_ae_title() {
        for invalid in ["", "   ", "ABCDEFGHIJKLMNOPQ", "CT\\01", "CT\u{e9}01"] {
            let payload = build_upload_init_payload(
                &studies_with_title(),
                "sig",
                "upload-1",
                None,
                Some(invalid),
            );

            assert!(
                payload.get("calling_ae_title").is_none(),
                "title {invalid:?} should be omitted"
            );
        }
    }

    #[test]
    fn test_payload_keeps_calling_ae_title_on_retry_with_new_upload_id() {
        let first =
            build_upload_init_payload(&studies_with_title(), "sig", "upload-1", None, Some("CT01"));
        let retry =
            build_upload_init_payload(&studies_with_title(), "sig", "upload-2", None, Some("CT01"));

        assert_eq!(first["calling_ae_title"], "CT01");
        assert_eq!(retry["calling_ae_title"], "CT01");
        assert_ne!(first["upload_id"], retry["upload_id"]);
    }

    #[test]
    fn test_payload_keeps_patient_id_alongside_calling_ae_title() {
        let payload = build_upload_init_payload(
            &studies_with_title(),
            "sig",
            "upload-1",
            Some("P-123"),
            Some("CT01"),
        );

        assert_eq!(payload["patient_id"], "P-123");
        assert_eq!(payload["calling_ae_title"], "CT01");
    }

    #[test]
    fn test_resolve_prefers_studies_row_title() {
        let resolved = resolve_recorded_calling_ae_title(
            Ok(Some("CT01".to_string())),
            "1.2.3",
            &metadata_with_title("MR02"),
        );

        assert_eq!(resolved.as_deref(), Some("CT01"));
    }

    #[test]
    fn test_resolve_uses_metadata_when_row_title_is_null() {
        let resolved =
            resolve_recorded_calling_ae_title(Ok(None), "1.2.3", &metadata_with_title("CT01"));

        assert_eq!(resolved.as_deref(), Some("CT01"));
    }

    #[test]
    fn test_resolve_uses_metadata_when_there_is_no_row() {
        let no_row = Err(anyhow::anyhow!("Study not found"));
        let resolved =
            resolve_recorded_calling_ae_title(no_row, "1.2.3", &metadata_with_title("CT01"));

        assert_eq!(resolved.as_deref(), Some("CT01"));
    }

    #[test]
    fn test_resolve_returns_none_when_neither_has_a_title() {
        let no_row = Err(anyhow::anyhow!("Study not found"));
        assert_eq!(
            resolve_recorded_calling_ae_title(no_row, "1.2.3", &metadata_without_title()),
            None
        );
        assert_eq!(
            resolve_recorded_calling_ae_title(Ok(None), "1.2.3", &metadata_without_title()),
            None
        );
    }

    #[test]
    fn test_resolve_treats_blank_titles_as_missing() {
        let blank_row_falls_back = resolve_recorded_calling_ae_title(
            Ok(Some("  ".to_string())),
            "1.2.3",
            &metadata_with_title("CT01"),
        );
        assert_eq!(blank_row_falls_back.as_deref(), Some("CT01"));

        let blank_everywhere = resolve_recorded_calling_ae_title(
            Ok(Some(String::new())),
            "1.2.3",
            &metadata_with_title(""),
        );
        assert_eq!(blank_everywhere, None);
    }
}
