#[cfg(test)]
mod tests {
    use crate::aura::query_api::QueryApiClient;
    use crate::db::database::Database;
    use crate::receiver::dicom_server::DICOMServer;
    use crate::receiver::server::{
        ae_title_skip_reason, build_gateway_status_payload, gateway_status_client,
        gateway_status_skip_reason, normalise_bind_ip, receiver_bound, replace_gateway_status_task,
        spawn_gateway_status_report,
    };
    use crate::store::config::Config;
    use dicom::core::{DataElement, VR};
    use dicom::dicom_value;
    use dicom::dictionary_std::tags;
    use dicom::encoding::TransferSyntaxIndex;
    use dicom::object::InMemDicomObject;
    use dicom_ul::association::ClientAssociationOptions;
    use dicom_ul::pdu::Pdu;
    use sqlx::SqlitePool;
    use std::sync::Arc;
    use tempfile::TempDir;
    use tokio::net::TcpListener;

    async fn setup() -> (DICOMServer, TempDir) {
        let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
        let db = Database::new_for_test(pool).await;
        let temp_dir = TempDir::new().unwrap();

        let config = Config {
            api_key: "test_key".to_string(),
            port: 0, // Not used in run_store_sync
            ip_address: "127.0.0.1".to_string(),
            ae_title: "BOUNCE".to_string(),
            base_dir: temp_dir.path().to_string_lossy().to_string(),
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

        let server = DICOMServer::new_for_test(config, db);
        (server, temp_dir)
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_cecho_handling() {
        let (server, _temp_dir) = setup().await;

        // Create a listener
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        // Spawn client
        let client_handle = tokio::spawn(async move {
            let mut association = ClientAssociationOptions::new()
                .with_abstract_syntax("1.2.840.10008.1.1") // Verification SOP Class
                .establish_async(&addr)
                .await
                .expect("Failed to establish association");

            // Send C-ECHO
            let pc = association.presentation_contexts().first().unwrap().id;

            // Construct C-ECHO-RQ Command Object
            let command = InMemDicomObject::command_from_element_iter([
                DataElement::new(
                    tags::AFFECTED_SOP_CLASS_UID,
                    VR::UI,
                    dicom_value!(Str, "1.2.840.10008.1.1"),
                ),
                DataElement::new(tags::COMMAND_FIELD, VR::US, dicom_value!(U16, [0x0030])), // C-ECHO-RQ
                DataElement::new(tags::MESSAGE_ID, VR::US, dicom_value!(U16, [1])),
                DataElement::new(
                    tags::COMMAND_DATA_SET_TYPE,
                    VR::US,
                    dicom_value!(U16, [0x0101]),
                ), // No dataset
            ]);

            let mut command_data = Vec::new();
            // Commands are always Implicit VR Little Endian
            let ts = dicom::transfer_syntax::TransferSyntaxRegistry
                .get("1.2.840.10008.1.2")
                .expect("Implicit VR LE not found");

            command
                .write_dataset_with_ts(&mut command_data, ts)
                .expect("Failed to write command");

            let msg = dicom_ul::pdu::PDataValue {
                presentation_context_id: pc,
                value_type: dicom_ul::pdu::PDataValueType::Command,
                is_last: true,
                data: command_data,
            };

            association
                .send(&Pdu::PData { data: vec![msg] })
                .await
                .expect("Failed to send C-ECHO");

            // Receive response
            let pdu = association
                .receive()
                .await
                .expect("Failed to receive response");
            match pdu {
                Pdu::PData { data } => {
                    // Basic validation that we got a response
                    assert!(!data.is_empty());
                }
                _ => panic!("Expected PData response"),
            }

            association.release().await.expect("Failed to release");
        });

        // Accept connection
        let (stream, _) = listener.accept().await.unwrap();
        let out_dir = std::path::PathBuf::from(_temp_dir.path());

        // Convert tokio stream to std stream because run_store_sync takes std::net::TcpStream
        // Wait, run_store_sync signature:
        // pub async fn run_store_sync(&self, scu_stream: TcpStream, out_dir: &PathBuf)
        // The signature says TcpStream. Which one?
        // In dicom_server.rs: use std::net::{Ipv4Addr, SocketAddrV4, TcpStream};
        // So it expects std::net::TcpStream.

        let std_stream = stream.into_std().unwrap();
        std_stream.set_nonblocking(false).unwrap();

        let server_clone = server.clone();
        let out_dir_clone = out_dir.clone();

        // Run the server handler in a blocking task to avoid blocking the async runtime
        let server_handle = tokio::task::spawn_blocking(move || {
            // We need a runtime to block on the async fn because it uses async internally?
            // Actually, run_store_sync is async fn, so we must run it on a runtime.
            // But since it blocks, we can't run it on the current thread if single threaded.
            // With 'multi_thread', it should be fine to call it, but to be safe:

            // The problem is that run_store_sync uses synchronous blocking I/O (dicom-ul standard)
            // inside an async function.
            // When we await it, we block the executor thread.

            // So we spawn a new runtime or block_on?
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();

            rt.block_on(async {
                server_clone
                    .run_store_sync(std_stream, &out_dir_clone)
                    .await
                    .unwrap();
            });
        });

        client_handle.await.unwrap();
        server_handle.await.unwrap();
    }

    // -----------------------------------------------------------------------
    // Gateway status report (receiver::server::start)
    // -----------------------------------------------------------------------

    fn status_test_config(api_key: &str, ip_address: &str) -> Config {
        Config {
            base_dir: "./tmp/unused".to_string(),
            api_key: api_key.to_string(),
            port: 104,
            ip_address: ip_address.to_string(),
            ae_title: "BOUNCE".to_string(),
            delete_after_success: "no".to_string(),
            send_logs: "no".to_string(),
            permissive_mode: "no".to_string(),
            max_upload_attempts: 10,
            retry_base_seconds: 30,
            retry_cap_seconds: 3600,
            disk_warn_mb: 2048,
            disk_critical_mb: 512,
            custom_domain: String::new(),
        }
    }

    /// Mock Aura's status route and record the body of every request it receives.
    async fn status_route(
        aura: &mut mockito::ServerGuard,
        expected_requests: usize,
    ) -> (mockito::Mock, Arc<std::sync::Mutex<Vec<String>>>) {
        let bodies = Arc::new(std::sync::Mutex::new(Vec::new()));
        let recorded = Arc::clone(&bodies);
        let mock = aura
            .mock("POST", "/api/bounce/status")
            .match_header("Authorization", "Bearer aura_au_bounce_TOKEN")
            .with_status(200)
            .with_header("content-type", "application/json")
            .with_body_from_request(move |request| {
                let body = request
                    .utf8_lossy_body()
                    .map(|text| text.into_owned())
                    .unwrap_or_default();
                recorded.lock().unwrap().push(body);
                br#"{"status":"ok"}"#.to_vec()
            })
            .expect(expected_requests)
            .create_async()
            .await;
        (mock, bodies)
    }

    #[test]
    fn test_normalise_bind_ip_blank_unparseable_and_unspecified_mean_all_interfaces() {
        assert_eq!(normalise_bind_ip(""), None);
        assert_eq!(normalise_bind_ip("   "), None);
        assert_eq!(normalise_bind_ip("0.0.0.0"), None);
        assert_eq!(normalise_bind_ip("::"), None);
        assert_eq!(normalise_bind_ip("not-an-ip"), None);
    }

    #[test]
    fn test_normalise_bind_ip_keeps_specific_addresses() {
        assert_eq!(
            normalise_bind_ip("192.168.1.10"),
            Some("192.168.1.10".to_string())
        );
        assert_eq!(normalise_bind_ip("fe80::1"), Some("fe80::1".to_string()));
    }

    #[test]
    fn test_normalise_bind_ip_trims_surrounding_whitespace() {
        assert_eq!(
            normalise_bind_ip(" 10.0.0.5 "),
            Some("10.0.0.5".to_string())
        );
    }

    #[test]
    fn test_ae_title_skip_reason_rejects_empty_and_over_long_titles() {
        assert!(ae_title_skip_reason("").is_some());
        assert!(ae_title_skip_reason("   ").is_some());
        assert!(ae_title_skip_reason(&"A".repeat(17)).is_some());
    }

    #[test]
    fn test_ae_title_skip_reason_accepts_up_to_sixteen_characters_after_trimming() {
        assert_eq!(ae_title_skip_reason("BOUNCE"), None);
        assert_eq!(ae_title_skip_reason(" BOUNCE "), None);
        assert_eq!(ae_title_skip_reason(&"A".repeat(16)), None);
        assert_eq!(ae_title_skip_reason(&format!(" {} ", "A".repeat(16))), None);
    }

    #[test]
    fn test_build_gateway_status_payload_reports_bound_port_and_trimmed_ae_title() {
        let mut config = status_test_config("aura_au_bounce_TOKEN", "192.168.1.10");
        config.ae_title = " BOUNCE ".to_string();
        let payload =
            build_gateway_status_payload(&config, Some("192.168.1.20".parse().unwrap()), 4242);

        assert_eq!(payload.ae_title, "BOUNCE");
        assert_eq!(
            payload.port, 4242,
            "the bound port is reported, not config.port (104)"
        );
        assert_eq!(payload.bind_ip.as_deref(), Some("192.168.1.10"));
        assert_eq!(payload.network_ip.as_deref(), Some("192.168.1.20"));
        assert_eq!(payload.version.as_deref(), Some(env!("CARGO_PKG_VERSION")));
    }

    #[test]
    fn test_build_gateway_status_payload_all_interfaces_and_unknown_lan_ip() {
        let config = status_test_config("aura_au_bounce_TOKEN", "0.0.0.0");
        let payload = build_gateway_status_payload(&config, None, 104);

        assert_eq!(payload.bind_ip, None);
        assert_eq!(payload.network_ip, None);
    }

    #[test]
    fn test_gateway_status_skip_reason_without_api_key() {
        let config = status_test_config("", "0.0.0.0");
        assert!(gateway_status_skip_reason(&config).is_some());
    }

    #[test]
    fn test_gateway_status_skip_reason_api_key_without_region() {
        let config = status_test_config("test_key", "0.0.0.0");
        assert!(gateway_status_skip_reason(&config).is_some());
    }

    #[test]
    fn test_gateway_status_skip_reason_none_for_linked_gateway() {
        let config = status_test_config("aura_au_bounce_TOKEN", "0.0.0.0");
        assert_eq!(gateway_status_skip_reason(&config), None);
    }

    #[test]
    fn test_gateway_status_client_none_without_key_or_region() {
        assert!(gateway_status_client(&status_test_config("", "0.0.0.0")).is_none());
        assert!(gateway_status_client(&status_test_config("test_key", "0.0.0.0")).is_none());
    }

    #[test]
    fn test_gateway_status_client_none_for_invalid_ae_title() {
        let mut config = status_test_config("aura_au_bounce_TOKEN", "0.0.0.0");
        config.ae_title = "THIS_AE_TITLE_IS_TOO_LONG".to_string();
        assert!(gateway_status_client(&config).is_none());

        config.ae_title = "   ".to_string();
        assert!(gateway_status_client(&config).is_none());
    }

    #[test]
    fn test_gateway_status_client_none_for_plain_http_custom_domain() {
        let config = Config {
            custom_domain: "http://staging.example.com".to_string(),
            ..status_test_config("aura_au_bounce_TOKEN", "0.0.0.0")
        };
        assert!(gateway_status_client(&config).is_none());
    }

    #[test]
    fn test_gateway_status_client_some_for_linked_gateway() {
        let config = status_test_config("aura_au_bounce_TOKEN", "0.0.0.0");
        assert!(gateway_status_client(&config).is_some());
    }

    #[tokio::test]
    async fn test_receiver_bound_returns_port_when_bind_signal_sent() {
        let (bound_tx, bound_rx) = tokio::sync::oneshot::channel::<u16>();
        bound_tx.send(4242).unwrap();
        assert_eq!(receiver_bound(bound_rx).await, Some(4242));
    }

    #[tokio::test]
    async fn test_receiver_bound_none_when_sender_dropped() {
        let (bound_tx, bound_rx) = tokio::sync::oneshot::channel::<u16>();
        drop(bound_tx);
        assert_eq!(receiver_bound(bound_rx).await, None);
    }

    #[tokio::test]
    async fn test_dicom_server_start_drops_bind_signal_when_output_dir_fails() {
        let temp_dir = TempDir::new().unwrap();
        // A regular file in place of the parent directory makes create_dir_all
        // fail, so start() returns before it tries to bind.
        let blocker = temp_dir.path().join("not-a-dir");
        std::fs::write(&blocker, b"x").unwrap();
        let config = Config {
            base_dir: blocker.join("child").to_string_lossy().to_string(),
            ..status_test_config("aura_au_bounce_TOKEN", "127.0.0.1")
        };
        let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
        let db = Database::new_for_test(pool).await;
        let server = DICOMServer::new_for_test(config, db);
        let (bound_tx, bound_rx) = tokio::sync::oneshot::channel::<u16>();

        assert!(server.start(bound_tx).await.is_err());
        assert_eq!(receiver_bound(bound_rx).await, None);
    }

    #[tokio::test]
    async fn test_dicom_server_start_reports_bound_port_when_configured_port_is_zero() {
        let temp_dir = TempDir::new().unwrap();
        // Port 0 asks the OS for a free loopback port, as test_cecho_handling does.
        let config = Config {
            base_dir: temp_dir.path().to_string_lossy().to_string(),
            port: 0,
            ..status_test_config("aura_au_bounce_TOKEN", "127.0.0.1")
        };
        let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
        let db = Database::new_for_test(pool).await;
        let server = DICOMServer::new_for_test(config, db);
        let (bound_tx, bound_rx) = tokio::sync::oneshot::channel::<u16>();

        // start() serves until it is dropped, so race it against the bind signal.
        // The timeout turns a missing signal into a failure instead of a hang.
        tokio::select! {
            result = server.start(bound_tx) => {
                panic!("start() returned before binding: {:?}", result.err());
            }
            bound = tokio::time::timeout(
                tokio::time::Duration::from_secs(5),
                receiver_bound(bound_rx),
            ) => {
                match bound {
                    Ok(Some(port)) => assert_ne!(port, 0, "the OS-chosen port should be reported"),
                    other => panic!("bind signal should carry the bound port, got {:?}", other),
                }
            }
        }
    }

    #[tokio::test]
    async fn test_gateway_status_task_posts_once_with_bound_port_after_bind_signal() {
        let mut aura = mockito::Server::new_async().await;
        let (route, bodies) = status_route(&mut aura, 1).await;
        let config = status_test_config("aura_au_bounce_TOKEN", "127.0.0.1");
        let client = QueryApiClient::new(aura.url(), config.api_key.clone());
        let (bound_tx, bound_rx) = tokio::sync::oneshot::channel::<u16>();

        let task = spawn_gateway_status_report(client, config, None, bound_rx);

        // Let the task run as far as it can. It must still wait for the bind signal.
        for _ in 0..10 {
            tokio::task::yield_now().await;
        }
        assert!(
            bodies.lock().unwrap().is_empty(),
            "no report may be sent before the bind signal"
        );

        bound_tx.send(4242).unwrap();
        tokio::time::timeout(tokio::time::Duration::from_secs(10), task)
            .await
            .expect("report task should finish after the bind signal")
            .unwrap();

        route.assert_async().await;
        let recorded = bodies.lock().unwrap();
        let sent: serde_json::Value = serde_json::from_str(&recorded[0]).unwrap();
        assert_eq!(sent["port"], 4242);
        assert_eq!(sent["ae_title"], "BOUNCE");
        assert_eq!(sent["bind_ip"], "127.0.0.1");
        assert_eq!(sent["network_ip"], serde_json::Value::Null);
    }

    #[tokio::test]
    async fn test_gateway_status_task_sends_nothing_when_receiver_never_binds() {
        let mut aura = mockito::Server::new_async().await;
        let (route, _bodies) = status_route(&mut aura, 0).await;
        let config = status_test_config("aura_au_bounce_TOKEN", "127.0.0.1");
        let client = QueryApiClient::new(aura.url(), config.api_key.clone());
        let (bound_tx, bound_rx) = tokio::sync::oneshot::channel::<u16>();

        let task = spawn_gateway_status_report(client, config, None, bound_rx);
        drop(bound_tx);

        tokio::time::timeout(tokio::time::Duration::from_secs(10), task)
            .await
            .expect("report task should end once the receiver never binds")
            .unwrap();
        route.assert_async().await;
    }

    #[tokio::test]
    async fn test_gateway_status_task_aborted_before_bind_sends_nothing() {
        let mut aura = mockito::Server::new_async().await;
        let (route, _bodies) = status_route(&mut aura, 0).await;
        let config = status_test_config("aura_au_bounce_TOKEN", "127.0.0.1");
        let client = QueryApiClient::new(aura.url(), config.api_key.clone());
        let (bound_tx, bound_rx) = tokio::sync::oneshot::channel::<u16>();

        let task = spawn_gateway_status_report(client, config, None, bound_rx);
        // stop() aborts the report through this handle, so the test does the same.
        task.abort_handle().abort();
        let joined = tokio::time::timeout(tokio::time::Duration::from_secs(10), task)
            .await
            .expect("aborted report task should finish");
        assert!(joined.unwrap_err().is_cancelled());

        // The receiver binds after the abort. The task is gone, so nothing posts.
        let _ = bound_tx.send(4242);
        route.assert_async().await;
    }

    #[tokio::test]
    async fn test_replace_gateway_status_task_aborts_the_replaced_task() {
        let old_task = tokio::spawn(std::future::pending::<()>());
        let new_task = tokio::spawn(std::future::pending::<()>());
        let mut slot = Some(old_task.abort_handle());

        replace_gateway_status_task(&mut slot, Some(new_task.abort_handle()));

        let joined = tokio::time::timeout(tokio::time::Duration::from_secs(5), old_task)
            .await
            .expect("replaced task should finish once aborted");
        assert!(joined.unwrap_err().is_cancelled());
        assert!(!new_task.is_finished(), "the new task must keep running");
        assert!(slot.is_some(), "the new handle must be installed");
        new_task.abort();
    }

    #[tokio::test]
    async fn test_replace_gateway_status_task_with_none_aborts_and_clears() {
        let old_task = tokio::spawn(std::future::pending::<()>());
        let mut slot = Some(old_task.abort_handle());

        replace_gateway_status_task(&mut slot, None);

        let joined = tokio::time::timeout(tokio::time::Duration::from_secs(5), old_task)
            .await
            .expect("replaced task should finish once aborted");
        assert!(joined.unwrap_err().is_cancelled());
        assert!(slot.is_none(), "a skipped report must clear the handle");
    }
}
