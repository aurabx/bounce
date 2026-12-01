//! Error types and response handling shared by the Aurabox API clients.
//!
//! Aurabox (or a proxy in front of it) can answer a failed request with a
//! full HTML error page, sometimes with a stack trace. That body must never
//! reach the UI or the error strings we report back to Aurabox. The full body
//! goes to the log, capped in size. The error keeps only the status code and,
//! when the body is JSON, a short server message.

use crate::log_error;
use reqwest::{Response, StatusCode};
use serde_json::Value;
use std::fmt;

/// Longest server message kept in an [`ApiStatusError`], in characters.
const MAX_MESSAGE_CHARS: usize = 200;

/// Longest response body written to the log, in characters.
const MAX_LOGGED_BODY_CHARS: usize = 4000;

/// Aurabox answered with a non-success HTTP status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiStatusError {
    pub status: StatusCode,
    /// Short message from a JSON error body (`message` or `error` field).
    /// `None` when the body was not JSON or had no such field.
    pub message: Option<String>,
}

impl ApiStatusError {
    /// Build the error from a status and raw response body.
    ///
    /// Only a JSON `message` or `error` string is kept, cut to
    /// [`MAX_MESSAGE_CHARS`]. Any other body content is dropped.
    pub fn from_body(status: StatusCode, body: &str) -> Self {
        let message = serde_json::from_str::<Value>(body)
            .ok()
            .and_then(|json| {
                ["message", "error"].iter().find_map(|key| {
                    json.get(*key)
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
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
    let url = response.url().to_string();
    let body = response.text().await?;

    if !status.is_success() {
        log_error!(
            "API request to {} failed with status {}. Response body: {}",
            url,
            status,
            truncate_chars(&body, MAX_LOGGED_BODY_CHARS)
        );
        return Err(ApiStatusError::from_body(status, &body).into());
    }

    serde_json::from_str(&body).map_err(|e| {
        log_error!(
            "API response from {} was not valid JSON ({}). Response body: {}",
            url,
            e,
            truncate_chars(&body, MAX_LOGGED_BODY_CHARS)
        );
        ApiParseError {
            detail: e.to_string(),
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
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
                "Aurabox rejected the API key. Check the key is correct and has not been revoked."
                    .to_string()
            }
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
        if req_err.is_connect() || req_err.is_timeout() || req_err.is_request() {
            return format!(
                "Could not connect to {}. Check the network and firewall. {}",
                endpoint, SEE_LOGS
            );
        }
    }

    format!("Unexpected response from Aurabox. {}", SEE_LOGS)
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
            assert!(msg.starts_with("Aurabox rejected the API key."), "{}", msg);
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
        // Port 9 (discard) on localhost is closed on CI and dev machines.
        let err: anyhow::Error = reqwest::Client::new()
            .get("http://127.0.0.1:9/api/bounce/config")
            .send()
            .await
            .expect_err("connection should fail")
            .into();
        let msg = connectivity_user_message(&err, "http://127.0.0.1:9");
        assert!(
            msg.starts_with("Could not connect to http://127.0.0.1:9."),
            "{}",
            msg
        );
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
