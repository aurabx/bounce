#[cfg(test)]
mod tests {
    use super::super::config::{
        api_key_from_value, validate_custom_domain, validated_dicom_uid, Config,
    };
    use std::path::PathBuf;

    #[test]
    fn test_region_from_api_key_valid() {
        let config = Config {
            api_key: "aura_au_bounce_user_ADASDASDASDASDASDA_production".to_string(),
            port: 9090,
            ip_address: "0.0.0.0".to_string(),
            ae_title: "BOUNCE".to_string(),
            base_dir: "./tmp/dicom_storage".to_string(),
            delete_after_success: "no".to_string(),
            send_logs: "no".to_string(),
            permissive_mode: "no".to_string(),
            max_upload_attempts: 10,
            retry_base_seconds: 30,
            retry_cap_seconds: 3600,
            disk_warn_mb: 2048,
            disk_critical_mb: 512,
            custom_domain: String::new(),
        };

        let region = config.region_from_api_key();
        assert_eq!(region, Some("au".to_string()));
    }

    #[test]
    fn test_region_from_api_key_us_region() {
        let config = Config {
            api_key: "aura_us_bounce_user_TOKEN_production".to_string(),
            port: 9090,
            ip_address: "0.0.0.0".to_string(),
            ae_title: "BOUNCE".to_string(),
            base_dir: "./tmp/dicom_storage".to_string(),
            delete_after_success: "no".to_string(),
            send_logs: "no".to_string(),
            permissive_mode: "no".to_string(),
            max_upload_attempts: 10,
            retry_base_seconds: 30,
            retry_cap_seconds: 3600,
            disk_warn_mb: 2048,
            disk_critical_mb: 512,
            custom_domain: String::new(),
        };

        let region = config.region_from_api_key();
        assert_eq!(region, Some("us".to_string()));
    }

    #[test]
    fn test_region_from_api_key_invalid_format() {
        let config = Config {
            api_key: "invalid_key_format".to_string(),
            port: 9090,
            ip_address: "0.0.0.0".to_string(),
            ae_title: "BOUNCE".to_string(),
            base_dir: "./tmp/dicom_storage".to_string(),
            delete_after_success: "no".to_string(),
            send_logs: "no".to_string(),
            permissive_mode: "no".to_string(),
            max_upload_attempts: 10,
            retry_base_seconds: 30,
            retry_cap_seconds: 3600,
            disk_warn_mb: 2048,
            disk_critical_mb: 512,
            custom_domain: String::new(),
        };

        let region = config.region_from_api_key();
        assert_eq!(region, None);
    }

    #[test]
    fn test_region_from_api_key_empty() {
        let config = Config {
            api_key: "".to_string(),
            port: 9090,
            ip_address: "0.0.0.0".to_string(),
            ae_title: "BOUNCE".to_string(),
            base_dir: "./tmp/dicom_storage".to_string(),
            delete_after_success: "no".to_string(),
            send_logs: "no".to_string(),
            permissive_mode: "no".to_string(),
            max_upload_attempts: 10,
            retry_base_seconds: 30,
            retry_cap_seconds: 3600,
            disk_warn_mb: 2048,
            disk_critical_mb: 512,
            custom_domain: String::new(),
        };

        let region = config.region_from_api_key();
        assert_eq!(region, None);
    }

    #[test]
    fn test_mode_from_api_key_production() {
        let config = Config {
            api_key: "aura_au_bounce_user_TOKEN_production".to_string(),
            port: 9090,
            ip_address: "0.0.0.0".to_string(),
            ae_title: "BOUNCE".to_string(),
            base_dir: "./tmp/dicom_storage".to_string(),
            delete_after_success: "no".to_string(),
            send_logs: "no".to_string(),
            permissive_mode: "no".to_string(),
            max_upload_attempts: 10,
            retry_base_seconds: 30,
            retry_cap_seconds: 3600,
            disk_warn_mb: 2048,
            disk_critical_mb: 512,
            custom_domain: String::new(),
        };

        let mode = config.mode_from_api_key();
        assert_eq!(mode, Some("production".to_string()));
    }

    #[test]
    fn test_mode_from_api_key_staging() {
        let config = Config {
            api_key: "aura_au_bounce_user_TOKEN_staging".to_string(),
            port: 9090,
            ip_address: "0.0.0.0".to_string(),
            ae_title: "BOUNCE".to_string(),
            base_dir: "./tmp/dicom_storage".to_string(),
            delete_after_success: "no".to_string(),
            send_logs: "no".to_string(),
            permissive_mode: "no".to_string(),
            max_upload_attempts: 10,
            retry_base_seconds: 30,
            retry_cap_seconds: 3600,
            disk_warn_mb: 2048,
            disk_critical_mb: 512,
            custom_domain: String::new(),
        };

        let mode = config.mode_from_api_key();
        assert_eq!(mode, Some("staging".to_string()));
    }

    #[test]
    fn test_mode_from_api_key_dev() {
        let config = Config {
            api_key: "aura_au_bounce_user_TOKEN_dev".to_string(),
            port: 9090,
            ip_address: "0.0.0.0".to_string(),
            ae_title: "BOUNCE".to_string(),
            base_dir: "./tmp/dicom_storage".to_string(),
            delete_after_success: "no".to_string(),
            send_logs: "no".to_string(),
            permissive_mode: "no".to_string(),
            max_upload_attempts: 10,
            retry_base_seconds: 30,
            retry_cap_seconds: 3600,
            disk_warn_mb: 2048,
            disk_critical_mb: 512,
            custom_domain: String::new(),
        };

        let mode = config.mode_from_api_key();
        assert_eq!(mode, Some("dev".to_string()));
    }

    #[test]
    fn test_mode_from_api_key_local() {
        let config = Config {
            api_key: "aura_au_bounce_user_TOKEN_local".to_string(),
            port: 9090,
            ip_address: "0.0.0.0".to_string(),
            ae_title: "BOUNCE".to_string(),
            base_dir: "./tmp/dicom_storage".to_string(),
            delete_after_success: "no".to_string(),
            send_logs: "no".to_string(),
            permissive_mode: "no".to_string(),
            max_upload_attempts: 10,
            retry_base_seconds: 30,
            retry_cap_seconds: 3600,
            disk_warn_mb: 2048,
            disk_critical_mb: 512,
            custom_domain: String::new(),
        };

        let mode = config.mode_from_api_key();
        assert_eq!(mode, Some("local".to_string()));
    }

    #[test]
    fn test_mode_from_api_key_invalid_defaults_to_production() {
        let config = Config {
            api_key: "invalid_key".to_string(),
            port: 9090,
            ip_address: "0.0.0.0".to_string(),
            ae_title: "BOUNCE".to_string(),
            base_dir: "./tmp/dicom_storage".to_string(),
            delete_after_success: "no".to_string(),
            send_logs: "no".to_string(),
            permissive_mode: "no".to_string(),
            max_upload_attempts: 10,
            retry_base_seconds: 30,
            retry_cap_seconds: 3600,
            disk_warn_mb: 2048,
            disk_critical_mb: 512,
            custom_domain: String::new(),
        };

        let mode = config.mode_from_api_key();
        assert_eq!(mode, Some("production".to_string()));
    }

    #[test]
    fn test_get_api_endpoint_production_au() {
        let config = Config {
            api_key: "aura_au_bounce_user_TOKEN_production".to_string(),
            port: 9090,
            ip_address: "0.0.0.0".to_string(),
            ae_title: "BOUNCE".to_string(),
            base_dir: "./tmp/dicom_storage".to_string(),
            delete_after_success: "no".to_string(),
            send_logs: "no".to_string(),
            permissive_mode: "no".to_string(),
            max_upload_attempts: 10,
            retry_base_seconds: 30,
            retry_cap_seconds: 3600,
            disk_warn_mb: 2048,
            disk_critical_mb: 512,
            custom_domain: String::new(),
        };

        let endpoint = config.get_api_endpoint().unwrap();
        assert_eq!(endpoint, "https://au.aurabox.app");
    }

    #[test]
    fn test_get_api_endpoint_production_us() {
        let config = Config {
            api_key: "aura_us_bounce_user_TOKEN_production".to_string(),
            port: 9090,
            ip_address: "0.0.0.0".to_string(),
            ae_title: "BOUNCE".to_string(),
            base_dir: "./tmp/dicom_storage".to_string(),
            delete_after_success: "no".to_string(),
            send_logs: "no".to_string(),
            permissive_mode: "no".to_string(),
            max_upload_attempts: 10,
            retry_base_seconds: 30,
            retry_cap_seconds: 3600,
            disk_warn_mb: 2048,
            disk_critical_mb: 512,
            custom_domain: String::new(),
        };

        let endpoint = config.get_api_endpoint().unwrap();
        assert_eq!(endpoint, "https://us.aurabox.app");
    }

    #[test]
    fn test_get_api_endpoint_staging() {
        let config = Config {
            api_key: "aura_au_bounce_user_TOKEN_staging".to_string(),
            port: 9090,
            ip_address: "0.0.0.0".to_string(),
            ae_title: "BOUNCE".to_string(),
            base_dir: "./tmp/dicom_storage".to_string(),
            delete_after_success: "no".to_string(),
            send_logs: "no".to_string(),
            permissive_mode: "no".to_string(),
            max_upload_attempts: 10,
            retry_base_seconds: 30,
            retry_cap_seconds: 3600,
            disk_warn_mb: 2048,
            disk_critical_mb: 512,
            custom_domain: String::new(),
        };

        // Environment suffixes no longer pick a host. Without a custom domain
        // a staging key goes to the region's production server.
        let endpoint = config.get_api_endpoint().unwrap();
        assert_eq!(endpoint, "https://au.aurabox.app");
    }

    #[test]
    fn test_get_api_endpoint_dev() {
        let config = Config {
            api_key: "aura_au_bounce_user_TOKEN_dev".to_string(),
            port: 9090,
            ip_address: "0.0.0.0".to_string(),
            ae_title: "BOUNCE".to_string(),
            base_dir: "./tmp/dicom_storage".to_string(),
            delete_after_success: "no".to_string(),
            send_logs: "no".to_string(),
            permissive_mode: "no".to_string(),
            max_upload_attempts: 10,
            retry_base_seconds: 30,
            retry_cap_seconds: 3600,
            disk_warn_mb: 2048,
            disk_critical_mb: 512,
            custom_domain: String::new(),
        };

        let endpoint = config.get_api_endpoint().unwrap();
        assert_eq!(endpoint, "https://au.aurabox.app");
    }

    #[test]
    fn test_get_api_endpoint_local() {
        let config = Config {
            api_key: "aura_au_bounce_user_TOKEN_local".to_string(),
            port: 9090,
            ip_address: "0.0.0.0".to_string(),
            ae_title: "BOUNCE".to_string(),
            base_dir: "./tmp/dicom_storage".to_string(),
            delete_after_success: "no".to_string(),
            send_logs: "no".to_string(),
            permissive_mode: "no".to_string(),
            max_upload_attempts: 10,
            retry_base_seconds: 30,
            retry_cap_seconds: 3600,
            disk_warn_mb: 2048,
            disk_critical_mb: 512,
            custom_domain: String::new(),
        };

        let endpoint = config.get_api_endpoint().unwrap();
        assert_eq!(endpoint, "https://au.aurabox.app");
    }

    #[test]
    fn test_resolve_study_path() {
        let config = Config {
            api_key: "aura_au_bounce_user_TOKEN_production".to_string(),
            port: 9090,
            ip_address: "0.0.0.0".to_string(),
            ae_title: "BOUNCE".to_string(),
            base_dir: "/tmp/dicom_storage".to_string(),
            delete_after_success: "no".to_string(),
            send_logs: "no".to_string(),
            permissive_mode: "no".to_string(),
            max_upload_attempts: 10,
            retry_base_seconds: 30,
            retry_cap_seconds: 3600,
            disk_warn_mb: 2048,
            disk_critical_mb: 512,
            custom_domain: String::new(),
        };

        let study_uid = "1.2.3.4.5".to_string();
        let path = config.resolve_study_path(&study_uid).unwrap();

        assert_eq!(path.to_str().unwrap(), "/tmp/dicom_storage/1.2.3.4.5");
    }

    #[test]
    fn test_resolve_study_path_with_null_terminator() {
        let config = Config {
            api_key: "aura_au_bounce_user_TOKEN_production".to_string(),
            port: 9090,
            ip_address: "0.0.0.0".to_string(),
            ae_title: "BOUNCE".to_string(),
            base_dir: "/tmp/dicom_storage".to_string(),
            delete_after_success: "no".to_string(),
            send_logs: "no".to_string(),
            permissive_mode: "no".to_string(),
            max_upload_attempts: 10,
            retry_base_seconds: 30,
            retry_cap_seconds: 3600,
            disk_warn_mb: 2048,
            disk_critical_mb: 512,
            custom_domain: String::new(),
        };

        let study_uid = "1.2.3.4.5\0\0".to_string();
        let path = config.resolve_study_path(&study_uid).unwrap();

        // Should trim null terminators
        assert_eq!(path.to_str().unwrap(), "/tmp/dicom_storage/1.2.3.4.5");
    }

    #[test]
    fn test_resolve_metadata_path() {
        let config = Config {
            api_key: "aura_au_bounce_user_TOKEN_production".to_string(),
            port: 9090,
            ip_address: "0.0.0.0".to_string(),
            ae_title: "BOUNCE".to_string(),
            base_dir: "/tmp/dicom_storage".to_string(),
            delete_after_success: "no".to_string(),
            send_logs: "no".to_string(),
            permissive_mode: "no".to_string(),
            max_upload_attempts: 10,
            retry_base_seconds: 30,
            retry_cap_seconds: 3600,
            disk_warn_mb: 2048,
            disk_critical_mb: 512,
            custom_domain: String::new(),
        };

        let study_uid = "1.2.3.4.5".to_string();
        let path = config.resolve_metadata_path(&study_uid).unwrap();

        assert_eq!(path.to_str().unwrap(), "/tmp/dicom_storage/1.2.3.4.5.json");
    }

    #[test]
    fn test_resolve_metadata_path_with_null_terminator() {
        let config = Config {
            api_key: "aura_au_bounce_user_TOKEN_production".to_string(),
            port: 9090,
            ip_address: "0.0.0.0".to_string(),
            ae_title: "BOUNCE".to_string(),
            base_dir: "/tmp/dicom_storage".to_string(),
            delete_after_success: "no".to_string(),
            send_logs: "no".to_string(),
            permissive_mode: "no".to_string(),
            max_upload_attempts: 10,
            retry_base_seconds: 30,
            retry_cap_seconds: 3600,
            disk_warn_mb: 2048,
            disk_critical_mb: 512,
            custom_domain: String::new(),
        };

        let study_uid = "1.2.3.4.5\0".to_string();
        let path = config.resolve_metadata_path(&study_uid).unwrap();

        assert_eq!(path.to_str().unwrap(), "/tmp/dicom_storage/1.2.3.4.5.json");
    }

    #[test]
    fn validated_dicom_uid_accepts_legal_uids() {
        assert_eq!(
            validated_dicom_uid("1.2.840.113619.2.5"),
            Some("1.2.840.113619.2.5")
        );
        assert_eq!(validated_dicom_uid("1.2.3\0\0"), Some("1.2.3"));
        let max = "1".repeat(64);
        assert_eq!(validated_dicom_uid(&max), Some(max.as_str()));
    }

    #[test]
    fn validated_dicom_uid_rejects_path_traversal() {
        for bad in [
            "..",
            ".",
            "../etc/passwd",
            "..\\windows",
            "1.2/../etc",
            "1.2.3/4",
            "1.2.3\\4",
            "1..2",
            ".123",
            "123.",
            "",
            "\0",
            "1.2.3.ankle",
        ] {
            assert!(
                validated_dicom_uid(bad).is_none(),
                "expected {:?} to be rejected",
                bad
            );
        }
        assert!(validated_dicom_uid(&"1".repeat(65)).is_none());
    }

    #[test]
    fn resolve_study_path_rejects_traversal() {
        let config = Config {
            api_key: "aura_au_bounce_user_TOKEN_production".to_string(),
            port: 9090,
            ip_address: "0.0.0.0".to_string(),
            ae_title: "BOUNCE".to_string(),
            base_dir: "/tmp/dicom_storage".to_string(),
            delete_after_success: "no".to_string(),
            send_logs: "no".to_string(),
            permissive_mode: "no".to_string(),
            max_upload_attempts: 10,
            retry_base_seconds: 30,
            retry_cap_seconds: 3600,
            disk_warn_mb: 2048,
            disk_critical_mb: 512,
            custom_domain: String::new(),
        };

        assert!(config.resolve_study_path("../../../etc/passwd").is_err());
        assert!(config.resolve_metadata_path("../x").is_err());
        assert!(config.resolve_retrieve_marker_path("..").is_err());

        let path = config.resolve_study_path("1.2.840.10008.1.2").unwrap();
        assert_eq!(path, PathBuf::from("/tmp/dicom_storage/1.2.840.10008.1.2"));
    }

    #[test]
    fn test_get_base_dir() {
        let config = Config {
            api_key: "aura_au_bounce_user_TOKEN_production".to_string(),
            port: 9090,
            ip_address: "0.0.0.0".to_string(),
            ae_title: "BOUNCE".to_string(),
            base_dir: "/custom/path".to_string(),
            delete_after_success: "no".to_string(),
            send_logs: "no".to_string(),
            permissive_mode: "no".to_string(),
            max_upload_attempts: 10,
            retry_base_seconds: 30,
            retry_cap_seconds: 3600,
            disk_warn_mb: 2048,
            disk_critical_mb: 512,
            custom_domain: String::new(),
        };

        assert_eq!(config.get_base_dir(), "/custom/path");
    }

    mod log_site_id {
        use super::super::super::config::log_site_id;

        const KEY: &str = "aura_au_bounce_user_S3cr3tT0kenValue123_production";

        #[test]
        fn has_region_prefix_and_short_hash() {
            let id = log_site_id(KEY);
            let (region, hash) = id.split_once('-').expect("REGION-HASH format");
            assert_eq!(region, "au");
            assert_eq!(hash.len(), 8);
            assert!(hash.chars().all(|c| c.is_ascii_hexdigit()));
        }

        #[test]
        fn never_contains_the_key_or_its_token() {
            let id = log_site_id(KEY);
            assert!(!id.contains(KEY));
            assert!(!id.contains("S3cr3tT0kenValue123"));
        }

        #[test]
        fn is_stable_for_one_key_and_differs_between_keys() {
            assert_eq!(log_site_id(KEY), log_site_id(KEY));
            assert_ne!(
                log_site_id(KEY),
                log_site_id("aura_au_bounce_user_OtherToken456_production")
            );
        }

        #[test]
        fn empty_key_is_unconfigured() {
            assert_eq!(log_site_id(""), "unconfigured");
            assert_eq!(log_site_id("   "), "unconfigured");
        }

        #[test]
        fn malformed_key_does_not_leak_through_region() {
            let id = log_site_id("aura_LongSecretLookingValue_x");
            assert!(id.starts_with("unknown-"), "got {}", id);
            assert!(log_site_id("notakey").starts_with("unknown-"));
        }
    }

    #[test]
    fn api_key_from_value_accepts_a_json_string() {
        assert_eq!(
            api_key_from_value(Some(serde_json::json!("aura_au_bounce_example"))),
            Some("aura_au_bounce_example".to_string())
        );
    }

    #[test]
    fn api_key_from_value_treats_missing_and_non_string_values_as_no_key() {
        assert_eq!(api_key_from_value(None), None);
        assert_eq!(api_key_from_value(Some(serde_json::json!(42))), None);
        assert_eq!(
            api_key_from_value(Some(serde_json::json!({"k": "v"}))),
            None
        );
        assert_eq!(api_key_from_value(Some(serde_json::Value::Null)), None);
    }

    fn custom_domain_config(api_key: &str, custom_domain: &str) -> Config {
        Config {
            api_key: api_key.to_string(),
            port: 9090,
            ip_address: "0.0.0.0".to_string(),
            ae_title: "BOUNCE".to_string(),
            base_dir: "./tmp/dicom_storage".to_string(),
            delete_after_success: "no".to_string(),
            send_logs: "no".to_string(),
            permissive_mode: "no".to_string(),
            max_upload_attempts: 10,
            retry_base_seconds: 30,
            retry_cap_seconds: 3600,
            disk_warn_mb: 2048,
            disk_critical_mb: 512,
            custom_domain: custom_domain.to_string(),
        }
    }

    #[test]
    fn test_get_api_endpoint_uses_custom_domain() {
        let config = custom_domain_config(
            "aura_au_bounce_user_TOKEN_staging",
            "https://staging.example.com",
        );
        assert_eq!(
            config.get_api_endpoint().unwrap(),
            "https://staging.example.com"
        );
    }

    #[test]
    fn test_get_api_endpoint_custom_domain_strips_trailing_slash_and_space() {
        let config = custom_domain_config(
            "aura_au_bounce_user_TOKEN_production",
            "  https://staging.example.com/  ",
        );
        assert_eq!(
            config.get_api_endpoint().unwrap(),
            "https://staging.example.com"
        );
    }

    #[test]
    fn test_get_api_endpoint_custom_domain_keeps_path() {
        let config = custom_domain_config(
            "aura_au_bounce_user_TOKEN_production",
            "https://example.com/aura/",
        );
        assert_eq!(
            config.get_api_endpoint().unwrap(),
            "https://example.com/aura"
        );
    }

    #[test]
    fn test_get_api_endpoint_whitespace_custom_domain_uses_default() {
        let config = custom_domain_config("aura_au_bounce_user_TOKEN_production", "   ");
        assert_eq!(config.get_api_endpoint().unwrap(), "https://au.aurabox.app");
    }

    #[test]
    fn test_get_api_endpoint_rejects_invalid_custom_domain() {
        // No fallback to production: callers send nothing on error.
        let config = custom_domain_config("aura_au_bounce_user_TOKEN_staging", "not a url");
        assert!(config.get_api_endpoint().is_err());
    }

    #[test]
    fn test_get_api_endpoint_rejects_plain_http_custom_domain() {
        // The API key is a Bearer token and must never go over plain HTTP,
        // even when store.json is edited by hand.
        let config = custom_domain_config(
            "aura_au_bounce_user_TOKEN_staging",
            "http://staging.example.com",
        );
        let err = config.get_api_endpoint().unwrap_err();
        assert!(err.contains("https://"), "{}", err);
    }

    #[test]
    fn test_get_api_endpoint_errors_without_region_or_custom_domain() {
        let config = custom_domain_config("not_a_key", "");
        assert!(config.get_api_endpoint().is_err());
    }

    #[test]
    fn test_get_api_endpoint_custom_domain_works_without_region() {
        let config = custom_domain_config("not_a_key", "https://staging.example.com");
        assert_eq!(
            config.get_api_endpoint().unwrap(),
            "https://staging.example.com"
        );
    }

    #[test]
    fn test_validate_custom_domain_empty_means_default() {
        assert_eq!(validate_custom_domain(""), Ok(None));
        assert_eq!(validate_custom_domain("   "), Ok(None));
    }

    #[test]
    fn test_validate_custom_domain_accepts_https_base_url() {
        assert_eq!(
            validate_custom_domain(" https://staging.example.com/ "),
            Ok(Some("https://staging.example.com".to_string()))
        );
        assert_eq!(
            validate_custom_domain("https://example.com:8443/aura"),
            Ok(Some("https://example.com:8443/aura".to_string()))
        );
    }

    #[test]
    fn test_validate_custom_domain_rejects_http() {
        let err = validate_custom_domain("http://staging.example.com").unwrap_err();
        assert!(err.contains("https://"), "{}", err);
    }

    #[test]
    fn test_validate_custom_domain_rejects_missing_scheme() {
        let err = validate_custom_domain("staging.example.com").unwrap_err();
        assert!(err.contains("not a valid URL"), "{}", err);
    }

    #[test]
    fn test_validate_custom_domain_rejects_query_and_fragment() {
        assert!(validate_custom_domain("https://example.com/?a=1").is_err());
        assert!(validate_custom_domain("https://example.com/#top").is_err());
    }
}
