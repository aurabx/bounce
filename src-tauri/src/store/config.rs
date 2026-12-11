use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::str::FromStr;
use tauri::AppHandle;
use tauri_plugin_store::StoreExt;

/// Parse a numeric setting from the store, accepting either a JSON string
/// (how the Settings UI persists values) or a JSON number, and falling back to
/// `default` when absent or malformed.
fn parse_numeric<T>(value: &Option<serde_json::Value>, default: T) -> T
where
    T: FromStr + Copy,
{
    match value {
        None => default,
        Some(v) => {
            if let Some(s) = v.as_str() {
                s.trim().parse().unwrap_or(default)
            } else if let Some(n) = v.as_u64() {
                n.to_string().parse().unwrap_or(default)
            } else {
                default
            }
        }
    }
}

/// Parse a string setting from the store, falling back to `default` when the
/// value is absent or is not a JSON string. Avoids panicking on a malformed
/// `store.json` (e.g. a value persisted as a number or object).
fn parse_string(value: &Option<serde_json::Value>, default: &str) -> String {
    match value {
        Some(v) => v.as_str().unwrap_or(default).to_string(),
        None => default.to_string(),
    }
}

/// Region code of an API key in the "aura_REGION_bounce_TOKEN" format, or
/// `None` when the key does not match that format.
fn region_of_api_key(api_key: &str) -> Option<String> {
    let parts: Vec<&str> = api_key.split('_').collect();
    if parts.len() >= 3 && parts[0] == "aura" {
        return Some(parts[1].to_string());
    }
    None
}

/// Check a custom Aurabox domain setting.
///
/// Returns `Ok(None)` for an empty value, which means the default server.
/// Returns the normalised base URL, without a trailing slash, for a valid
/// value. The API key travels as a Bearer token, so only `https` is accepted.
/// A query string or fragment is rejected because request paths are appended
/// to the base URL.
pub fn validate_custom_domain(raw: &str) -> Result<Option<String>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }

    let url = reqwest::Url::parse(trimmed).map_err(|e| {
        format!(
            "Custom Aurabox domain \"{}\" is not a valid URL ({}). Use a full base URL such as https://example.com.",
            trimmed, e
        )
    })?;

    if url.scheme() != "https" {
        return Err(format!(
            "Custom Aurabox domain \"{}\" must start with https://.",
            trimmed
        ));
    }
    if url.host_str().map_or(true, str::is_empty) {
        return Err(format!(
            "Custom Aurabox domain \"{}\" has no host name.",
            trimmed
        ));
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err(format!(
            "Custom Aurabox domain \"{}\" must not contain a query string or fragment.",
            trimmed
        ));
    }

    Ok(Some(url.as_str().trim_end_matches('/').to_string()))
}

/// A DICOM Unique Identifier (PS3.5) used as a filesystem path component.
///
/// Legal UIDs are 1–64 characters of digits and dots, with no leading,
/// trailing, or consecutive dots. Values that fail this check (path
/// separators, `..`, letters, empty) must not be joined onto the storage
/// directory.
pub fn validated_dicom_uid(uid: &str) -> Option<&str> {
    let uid = uid.trim_end_matches('\0');
    if uid.is_empty() || uid.len() > 64 {
        return None;
    }
    if !uid.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        return None;
    }
    if uid.starts_with('.') || uid.ends_with('.') || uid.contains("..") {
        return None;
    }
    Some(uid)
}

fn invalid_study_uid() -> String {
    "invalid DICOM study UID".to_string()
}

/// Number of hex characters of the SHA-256 digest kept in a log site ID.
/// 8 characters (32 bits) tell sites apart without being reversible to the
/// key, which carries far more entropy than the truncated digest.
const LOG_SITE_HASH_HEX_LEN: usize = 8;

/// Build the non-secret identifier sent with remote log records, in the form
/// `REGION-HASH` (e.g. `au-3f9a1c2b`).
///
/// The API key is a Bearer credential and must never leave the machine in a
/// log record. Support staff can map an ID back to a site by hashing the keys
/// they hold. The ID changes when the key is rotated.
///
/// Returns `unconfigured` for an empty key. A key without a recognisable
/// region uses `unknown` as the region. The region is limited to ASCII
/// alphanumerics so a malformed key cannot leak its contents through it.
pub fn log_site_id(api_key: &str) -> String {
    use sha2::{Digest, Sha256};

    let key = api_key.trim();
    if key.is_empty() {
        return "unconfigured".to_string();
    }

    let region = region_of_api_key(key)
        .filter(|r| !r.is_empty() && r.len() <= 8 && r.chars().all(|c| c.is_ascii_alphanumeric()))
        .unwrap_or_else(|| "unknown".to_string());

    let digest = Sha256::digest(key.as_bytes());
    let hash: String = digest
        .iter()
        .map(|b| format!("{:02x}", b))
        .collect::<String>()
        .chars()
        .take(LOG_SITE_HASH_HEX_LEN)
        .collect();

    format!("{}-{}", region, hash)
}

/// Read the API key from `store.json` without panicking.
///
/// Applies the same rule as `Config::load`: only a JSON string counts. Returns
/// `None` when the store cannot be opened or holds no string key. Use this on
/// paths that must not panic, such as the unauthenticated receive path, where
/// `Config::load` would unwrap a store-open failure.
pub fn read_api_key(app_handle: &AppHandle) -> Option<String> {
    let store = app_handle.store("store.json").ok()?;
    api_key_from_value(store.get("api_key"))
}

/// Extract the API key from a raw store value. Only a JSON string counts.
pub(crate) fn api_key_from_value(value: Option<serde_json::Value>) -> Option<String> {
    value.and_then(|v| v.as_str().map(str::to_owned))
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Config {
    pub base_dir: String,
    pub api_key: String,
    pub port: u16,
    pub ip_address: String,
    pub ae_title: String,
    pub delete_after_success: String,
    pub send_logs: String,
    /// When "yes", accept associations from any AE title and store received
    /// data locally without forwarding it to Aurabox. Intended for diagnostic
    /// or staging use only — the Settings UI surfaces a prominent warning.
    pub permissive_mode: String,
    /// Maximum upload attempts before a study is marked terminally FAILED.
    pub max_upload_attempts: u32,
    /// Base delay (seconds) before the first retry; grows exponentially.
    pub retry_base_seconds: u64,
    /// Cap (seconds) the exponential retry backoff is clamped to.
    pub retry_cap_seconds: u64,
    /// Free-space threshold (MB) below which a disk warning is surfaced.
    pub disk_warn_mb: u64,
    /// Free-space threshold (MB) below which new uploads are paused.
    pub disk_critical_mb: u64,
    /// Base URL of a non-default Aurabox server, such as staging. Empty means
    /// the region's production server. See `Config::get_api_endpoint`.
    pub custom_domain: String,
}

impl Config {
    pub fn load(app_handle: AppHandle) -> Self {
        let store = app_handle
            .store("store.json")
            .map_err(|e| format!("Failed to load store: {}", e))
            .unwrap();

        let mut keyed_config = HashMap::new();
        let config = store.entries();
        for (key, value) in config {
            keyed_config.insert(key, value);
        }

        Config {
            api_key: match store.get("api_key") {
                None => "".to_string(),
                Some(value) => match value.as_str() {
                    Some(str_value) => str_value.parse().unwrap_or_else(|_| "".to_string()),
                    None => "".to_string(),
                },
            },

            port: match store.get("port") {
                None => 9090,
                Some(value) => match value.as_str() {
                    Some(str_value) => str_value.parse().unwrap_or(9090),
                    None => 9090,
                },
            },

            ip_address: match store.get("ip_address") {
                None => "0.0.0.0".to_string(),
                Some(value) => match value.as_str() {
                    Some(str_value) => {
                        if str_value.trim().is_empty() {
                            "0.0.0.0".to_string()
                        } else {
                            str_value.parse().unwrap_or_else(|_| "0.0.0.0".to_string())
                        }
                    }
                    None => "0.0.0.0".to_string(),
                },
            },

            ae_title: match store.get("ae_title") {
                None => "BOUNCE".to_string(),
                Some(value) => match value.as_str() {
                    Some(str_value) => str_value.parse().unwrap_or_else(|_| "BOUNCE".to_string()),
                    None => "BOUNCE".to_string(),
                },
            },

            base_dir: parse_string(&store.get("base_dir"), "./tmp/dicom_storage"),

            delete_after_success: parse_string(&store.get("delete_after_success"), "yes"),

            send_logs: parse_string(&store.get("send_logs"), "yes"),

            permissive_mode: parse_string(&store.get("permissive_mode"), "no"),

            max_upload_attempts: parse_numeric(&store.get("max_upload_attempts"), 10),
            retry_base_seconds: parse_numeric(&store.get("retry_base_seconds"), 30),
            retry_cap_seconds: parse_numeric(&store.get("retry_cap_seconds"), 3600),
            disk_warn_mb: parse_numeric(&store.get("disk_warn_mb"), 2048),
            disk_critical_mb: parse_numeric(&store.get("disk_critical_mb"), 512),

            custom_domain: parse_string(&store.get("custom_domain"), "")
                .trim()
                .to_string(),
        }
    }

    pub fn get_base_dir(&self) -> String {
        self.base_dir.clone()
    }

    // Existing methods...

    /// Extracts the region code from the API key
    ///
    /// The API key format is expected to be "aura_REGION_bounce_TOKEN"
    /// where REGION is the region code (e.g., "au")
    ///
    /// # Examples
    ///
    /// ```
    /// let config = Config { api_key: "aura_au_bounce_ADASDASDASDASDASDA".to_string(), ... };
    /// assert_eq!(config.region_from_api_key(), Some("au".to_string()));
    /// ```
    ///
    /// Returns None if the API key doesn't match the expected format
    pub fn region_from_api_key(&self) -> Option<String> {
        region_of_api_key(&self.api_key)
    }

    pub fn mode_from_api_key(&self) -> Option<String> {
        let parts: Vec<&str> = self.api_key.split('_').collect();

        // Check if the API key has at least 3 parts (aura_REGION_bounce_USER_TOKEN_ENV)
        if parts.len() >= 6 && parts[0] == "aura" {
            // Return the second part (index 1) which should be the region code
            return Some(parts[5].to_string());
        }

        Some("production".to_string())
    }

    /// Base URL of the Aurabox API this gateway talks to.
    ///
    /// A filled custom domain wins once it passes `validate_custom_domain`.
    /// Otherwise the region in the API key picks `https://{region}.aurabox.app`.
    ///
    /// Returns an error, and never a fallback URL, when the custom domain is
    /// invalid or the key names no region. Every request carries the API key
    /// as a Bearer token, so callers must not send a request on error: that
    /// keeps the key off plain HTTP and keeps staging data out of production.
    pub fn get_api_endpoint(&self) -> Result<String, String> {
        if let Some(url) = validate_custom_domain(&self.custom_domain)? {
            return Ok(url);
        }

        let region = self.region_from_api_key().ok_or_else(|| {
            "API key does not name a region, so no Aurabox URL is available.".to_string()
        })?;
        Ok(format!("https://{}.aurabox.app", region))
    }

    pub fn resolve_study_path(&self, study_uid: &str) -> Result<PathBuf, String> {
        let uid = validated_dicom_uid(study_uid).ok_or_else(invalid_study_uid)?;
        let mut file_path = PathBuf::from(&self.get_base_dir());
        file_path.push(uid);
        Ok(file_path)
    }

    pub fn resolve_metadata_path(&self, study_uid: &str) -> Result<PathBuf, String> {
        let uid = validated_dicom_uid(study_uid).ok_or_else(invalid_study_uid)?;
        let mut file_path = PathBuf::from(&self.get_base_dir());
        file_path.push(format!("{}.json", uid));
        Ok(file_path)
    }

    /// Path for a retrieve marker file that stores the Aura patient_id
    /// for a study retrieved via C-MOVE.
    pub fn resolve_retrieve_marker_path(&self, study_uid: &str) -> Result<PathBuf, String> {
        let uid = validated_dicom_uid(study_uid).ok_or_else(invalid_study_uid)?;
        let mut file_path = PathBuf::from(&self.get_base_dir());
        file_path.push(format!("{}.retrieve", uid));
        Ok(file_path)
    }
}
