#[cfg(test)]
mod tests {
    use crate::aura::aura_api::{build_upload_init_payload, validate_calling_ae_title};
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
    fn test_payload_removes_nested_calling_ae_title_from_studies() {
        let payload =
            build_upload_init_payload(&studies_with_title(), "sig", "upload-1", None, Some("CT01"));

        assert!(payload["studies"]["1.2.3"]
            .get("calling_ae_title")
            .is_none());
        assert_eq!(payload["studies"]["1.2.3"]["study_uid"], "1.2.3");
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
}
