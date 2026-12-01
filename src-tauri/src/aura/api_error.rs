//! Error types and response handling shared by the Aurabox API clients.
//!
//! Aurabox (or a proxy in front of it) can answer a failed request with a
//! full HTML error page, sometimes with a stack trace. That body must never
//! reach the UI or the error strings we report back to Aurabox. The full body
//! goes to the log as a short escaped preview. The error keeps only the
//! status code and, for 4xx JSON bodies, a short server message.

use crate::log_error;
use reqwest::{Response, StatusCode};
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::fmt;

/// Longest server message kept in an [`ApiStatusError`], in characters.
const MAX_MESSAGE_CHARS: usize = 200;

/// Longest response-body preview written to the log, in characters.
///
/// Logs at Info and above are shipped to Better Stack when remote logging is
/// on, and the app's log level is Info, so there is no local-only level to
/// put the full body at. The start of an error page holds the useful part.
const MAX_LOGGED_BODY_CHARS: usize = 1000;

/// Aurabox answered with a non-success HTTP status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiStatusError {
    pub status: StatusCode,
    /// Short message from a 4xx JSON error body (`message` or `error`
    /// field). `None` for other statuses, non-JSON bodies, or no such field.
    pub message: Option<String>,
}

impl ApiStatusError {
    /// Build the error from a status and raw response body.
    ///
    /// For 4xx statuses, a JSON `message` or `error` string is kept, cut to
    /// [`MAX_MESSAGE_CHARS`]. Any other body content is dropped.
    pub fn from_body(status: StatusCode, body: &str) -> Self {
        // 5xx messages are often internal exception text (SQL, file paths),
        // so only 4xx messages are kept.
        if !status.is_client_error() {
            return Self {
                status,
                message: None,
            };
        }

        let message = serde_json::from_str::<Value>(body)
            .ok()
            .and_then(|json| {
                ["message", "error"].iter().find_map(|key| {
                    json.get(*key)
                        .and_then(Value::as_str)
                        .map(strip_control_chars)
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                })
            })
            .map(|m| truncate_chars(&m, MAX_MESSAGE_CHARS));

        Self { status, message }
    }
}

impl fmt::Display for ApiStatusError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "API request failed with status {}", self.status)?;
        if let Some(message) = &self.message {
            write!(f, ": {}", message)?;
        }
        Ok(())
    }
}

impl std::error::Error for ApiStatusError {}

/// Aurabox answered with a success status, but the body was not valid JSON.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiParseError {
    pub detail: String,
}

impl fmt::Display for ApiParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Failed to parse API response: {}", self.detail)
    }
}

impl std::error::Error for ApiParseError {}

/// Turn an Aurabox HTTP response into JSON, or a typed error.
///
/// Non-success statuses become [`ApiStatusError`]. Bodies that are not JSON
/// become [`ApiParseError`]. In both cases the body is logged, capped at
/// [`MAX_LOGGED_BODY_CHARS`], and left out of the error text.
pub async fn handle_api_response(response: Response) -> anyhow::Result<Value> {
    let status = response.status();
    let url = loggable_url(response.url());
    let body = response.text().await?;

    if !status.is_success() {
        log_error!(
            "API request to {} failed with status {}. Response body: {}",
            url,
            status,
            log_preview(&body)
        );
        return Err(ApiStatusError::from_body(status, &body).into());
    }

    serde_json::from_str(&body).map_err(|e| {
        log_error!(
            "API response from {} was not valid JSON ({}). Response body: {}",
            url,
            e,
            log_preview(&body)
        );
        ApiParseError {
            detail: e.to_string(),
        }
        .into()
    })
}

/// Like [`handle_api_response`], then deserialise the JSON into `T`.
///
/// A shape mismatch becomes [`ApiParseError`]. Serde's message for a shape
/// mismatch can quote a value from the body, which may be patient data. So
/// neither the log nor the error includes that message.
pub async fn handle_api_response_as<T: DeserializeOwned>(response: Response) -> anyhow::Result<T> {
    let url = loggable_url(response.url());
    let value = handle_api_response(response).await?;
    serde_json::from_value(value).map_err(|e| {
        log_error!(
            "API response from {} did not match the expected {} shape ({:?} error)",
            url,
            std::any::type_name::<T>(),
            e.classify()
        );
        ApiParseError {
            detail: "response did not match the expected shape".to_string(),
        }
        .into()
    })
}

/// Convert a connectivity-check failure into one short sentence for the UI.
///
/// `endpoint` is the Aurabox base URL, used only for network failures.
pub fn connectivity_user_message(err: &anyhow::Error, endpoint: &str) -> String {
    const SEE_LOGS: &str = "See Logs for details.";

    if let Some(api_err) = err.downcast_ref::<ApiStatusError>() {
        let code = api_err.status.as_u16();
        let summary = match api_err.status {
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => format!(
                "Access was refused (HTTP {}). Check the API key is correct and has not been revoked, \
                 and that no network proxy is blocking Aurabox.",
                code
            ),
            StatusCode::NOT_FOUND => {
                "The Aurabox endpoint was not found (HTTP 404). Check the API key's region."
                    .to_string()
            }
            s if s.is_server_error() => {
                format!(
                    "Aurabox had a server error (HTTP {}). Try again later.",
                    code
                )
            }
            _ => format!("Unexpected response from Aurabox (HTTP {}).", code),
        };
        return format!("{} {}", summary, SEE_LOGS);
    }

    if let Some(req_err) = err.downcast_ref::<reqwest::Error>() {
        if req_err.is_builder() {
            return format!(
                "The request to Aurabox could not be built. Check the API key has no stray characters. {}",
                SEE_LOGS
            );
        }
        if req_err.is_connect() || req_err.is_timeout() || req_err.is_request() {
            return format!(
                "Could not connect to {}. Check the network and firewall. {}",
                endpoint, SEE_LOGS
            );
        }
    }

    format!("Unexpected response from Aurabox. {}", SEE_LOGS)
}

/// The response URL without its query string or credentials.
///
/// The response URL is the final one after redirects, so a proxy or captive
/// portal chooses it. Its query string can carry session tokens.
pub(crate) fn loggable_url(url: &reqwest::Url) -> String {
    let mut url = url.clone();
    url.set_query(None);
    url.set_fragment(None);
    // These only fail for URLs that cannot have credentials; nothing to strip.
    let _ = url.set_username("");
    let _ = url.set_password(None);
    url.to_string()
}

/// A capped, escaped body for one log line. Escaping newlines stops a
/// response body from forging extra lines in the local log file.
pub(crate) fn log_preview(body: &str) -> String {
    truncate_chars(body, MAX_LOGGED_BODY_CHARS)
        .escape_debug()
        .to_string()
}

/// Replace control characters (including newlines) with spaces.
fn strip_control_chars(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

/// Cut `s` to at most `max` characters, adding an ellipsis when cut.
fn truncate_chars(s: &str, max: usize) -> String {
    match s.char_indices().nth(max) {
        Some((idx, _)) => format!("{}…", &s[..idx]),
        None => s.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HTML_500: &str = "<!DOCTYPE html>\n<html><body>ViewException: Vite manifest not found at /app/public/build/manifest.json</body></html>";

    #[test]
    fn from_body_drops_html() {
        let err = ApiStatusError::from_body(StatusCode::INTERNAL_SERVER_ERROR, HTML_500);
        assert_eq!(err.message, None);
        let text = err.to_string();
        assert!(text.contains("500"), "{}", text);
        assert!(!text.contains("DOCTYPE"), "{}", text);
        assert!(!text.contains("manifest"), "{}", text);
    }

    #[test]
    fn from_body_keeps_json_message() {
        let err = ApiStatusError::from_body(
            StatusCode::UNAUTHORIZED,
            r#"{"message":"Unauthenticated."}"#,
        );
        assert_eq!(err.message.as_deref(), Some("Unauthenticated."));
        assert_eq!(
            err.to_string(),
            "API request failed with status 401 Unauthorized: Unauthenticated."
        );
    }

    #[test]
    fn from_body_falls_back_to_error_field() {
        let err = ApiStatusError::from_body(StatusCode::BAD_REQUEST, r#"{"error":"bad key"}"#);
        assert_eq!(err.message.as_deref(), Some("bad key"));
    }

    #[test]
    fn from_body_ignores_non_string_message() {
        let err = ApiStatusError::from_body(StatusCode::BAD_REQUEST, r#"{"message":{"a":1}}"#);
        assert_eq!(err.message, None);
    }

    #[test]
    fn from_body_truncates_long_message() {
        let long = "é".repeat(500);
        let body = serde_json::json!({ "message": long }).to_string();
        let err = ApiStatusError::from_body(StatusCode::BAD_REQUEST, &body);
        let message = err.message.expect("message");
        assert_eq!(message.chars().count(), MAX_MESSAGE_CHARS + 1);
        assert!(message.ends_with('…'));
    }

    #[test]
    fn from_body_strips_control_chars_from_message() {
        let err = ApiStatusError::from_body(
            StatusCode::BAD_REQUEST,
            r#"{"message":"bad\n[INFO] forged line"}"#,
        );
        assert_eq!(err.message.as_deref(), Some("bad [INFO] forged line"));
    }

    #[test]
    fn log_preview_escapes_newlines_and_caps_length() {
        let preview = log_preview("line one\nline two");
        assert_eq!(preview, "line one\\nline two");
        let long = log_preview(&"a".repeat(MAX_LOGGED_BODY_CHARS * 2));
        assert!(long.chars().count() <= MAX_LOGGED_BODY_CHARS + 1);
    }

    #[test]
    fn loggable_url_strips_query_and_credentials() {
        let url = reqwest::Url::parse("https://user:pw@portal.example/login?mac=aa&token=x#f")
            .expect("url");
        assert_eq!(loggable_url(&url), "https://portal.example/login");
    }

    #[test]
    fn truncate_chars_leaves_short_strings() {
        assert_eq!(truncate_chars("abc", 3), "abc");
        assert_eq!(truncate_chars("abcd", 3), "abc…");
    }

    fn status_message(status: StatusCode) -> String {
        let err: anyhow::Error = ApiStatusError::from_body(status, HTML_500).into();
        connectivity_user_message(&err, "https://example.test")
    }

    #[test]
    fn user_message_for_auth_failures() {
        for status in [StatusCode::UNAUTHORIZED, StatusCode::FORBIDDEN] {
            let msg = status_message(status);
            assert!(msg.starts_with("Access was refused (HTTP 40"), "{}", msg);
            assert!(msg.contains("proxy"), "{}", msg);
        }
    }

    #[test]
    fn user_message_for_not_found() {
        assert!(status_message(StatusCode::NOT_FOUND).contains("HTTP 404"));
    }

    #[test]
    fn user_message_for_server_error_has_no_body() {
        let msg = status_message(StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(
            msg,
            "Aurabox had a server error (HTTP 500). Try again later. See Logs for details."
        );
    }

    #[test]
    fn user_message_for_other_status() {
        assert!(status_message(StatusCode::IM_A_TEAPOT)
            .starts_with("Unexpected response from Aurabox (HTTP 418)."));
    }

    #[test]
    fn user_message_for_parse_error() {
        let err: anyhow::Error = ApiParseError {
            detail: "expected value".into(),
        }
        .into();
        assert_eq!(
            connectivity_user_message(&err, "https://example.test"),
            "Unexpected response from Aurabox. See Logs for details."
        );
    }

    #[tokio::test]
    async fn user_message_for_connection_refused() {
        // Reserve a free port, then release it so nothing is listening there.
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .expect("bind")
            .local_addr()
            .expect("addr")
            .port();
        let endpoint = format!("http://127.0.0.1:{}", port);
        let err: anyhow::Error = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(5))
            .build()
            .expect("client")
            .get(format!("{}/api/bounce/config", endpoint))
            .send()
            .await
            .expect_err("connection should fail")
            .into();
        let msg = connectivity_user_message(&err, &endpoint);
        assert!(
            msg.starts_with(&format!("Could not connect to {}.", endpoint)),
            "{}",
            msg
        );
    }

    #[test]
    fn from_body_drops_message_on_server_error() {
        let err = ApiStatusError::from_body(
            StatusCode::INTERNAL_SERVER_ERROR,
            r#"{"message":"SQLSTATE[42S02]: table missing"}"#,
        );
        assert_eq!(err.message, None);
    }

    #[tokio::test]
    async fn handle_api_response_as_hides_body_values() {
        #[derive(Debug, serde::Deserialize)]
        #[allow(dead_code)]
        struct Expect {
            count: u32,
        }
        let mut server = mockito::Server::new_async().await;
        let mock = server
            .mock("GET", "/shape")
            .with_status(200)
            .with_body(r#"{"count":"SMITH^JOHN"}"#)
            .create_async()
            .await;

        let response = reqwest::get(format!("{}/shape", server.url()))
            .await
            .expect("request");
        let err = handle_api_response_as::<Expect>(response)
            .await
            .expect_err("should fail");
        assert!(err.downcast_ref::<ApiParseError>().is_some());
        assert!(!err.to_string().contains("SMITH"), "{}", err);

        mock.assert_async().await;
    }

    #[tokio::test]
    async fn handle_api_response_hides_html_body() {
        let mut server = mockito::Server::new_async().await;
        let mock = server
            .mock("GET", "/api/bounce/config")
            .with_status(500)
            .with_header("content-type", "text/html")
            .with_body(HTML_500)
            .create_async()
            .await;

        let response = reqwest::get(format!("{}/api/bounce/config", server.url()))
            .await
            .expect("request");
        let err = handle_api_response(response)
            .await
            .expect_err("should fail");
        let text = err.to_string();
        assert!(text.contains("500"), "{}", text);
        assert!(!text.contains("DOCTYPE"), "{}", text);
        assert!(err.downcast_ref::<ApiStatusError>().is_some());

        mock.assert_async().await;
    }

    #[tokio::test]
    async fn handle_api_response_hides_non_json_success_body() {
        let mut server = mockito::Server::new_async().await;
        let mock = server
            .mock("GET", "/api/bounce/config")
            .with_status(200)
            .with_body("<html>captive portal</html>")
            .create_async()
            .await;

        let response = reqwest::get(format!("{}/api/bounce/config", server.url()))
            .await
            .expect("request");
        let err = handle_api_response(response)
            .await
            .expect_err("should fail");
        assert!(!err.to_string().contains("captive portal"), "{}", err);
        assert!(err.downcast_ref::<ApiParseError>().is_some());

        mock.assert_async().await;
    }
}
