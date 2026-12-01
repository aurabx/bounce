#[cfg(test)]
mod tests {
    use super::super::pacs_refresh::{
        api_key_configured, bounded_fetch, PacsRefreshGate, RefreshThrottle,
    };
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    const WINDOW: Duration = Duration::from_secs(10);

    #[test]
    fn first_attempt_is_admitted() {
        let throttle = RefreshThrottle::new(WINDOW);
        assert!(throttle.try_acquire(Instant::now()));
    }

    #[test]
    fn attempt_inside_window_is_denied() {
        let throttle = RefreshThrottle::new(WINDOW);
        let start = Instant::now();
        assert!(throttle.try_acquire(start));
        assert!(!throttle.try_acquire(start + Duration::from_secs(3)));
    }

    #[test]
    fn attempt_once_window_has_elapsed_is_admitted() {
        let throttle = RefreshThrottle::new(WINDOW);
        let start = Instant::now();
        assert!(throttle.try_acquire(start));
        assert!(throttle.try_acquire(start + WINDOW));
    }

    #[test]
    fn denied_attempt_does_not_extend_the_window() {
        let throttle = RefreshThrottle::new(WINDOW);
        let start = Instant::now();
        assert!(throttle.try_acquire(start));
        assert!(!throttle.try_acquire(start + Duration::from_secs(5)));
        // The window counts from the admitted attempt at `start`, not from the
        // denial at +5s, so +10s from `start` is admitted.
        assert!(throttle.try_acquire(start + WINDOW));
    }

    #[test]
    fn gate_refuses_a_second_refresh_while_one_is_running() {
        let gate = PacsRefreshGate::new();
        let first = gate.try_begin();
        assert!(first.is_some());
        assert!(gate.try_begin().is_none());
        drop(first);
        assert!(gate.try_begin().is_some());
    }

    #[tokio::test]
    async fn begin_waits_until_the_running_refresh_finishes() {
        let gate = Arc::new(PacsRefreshGate::new());
        let held = gate.begin().await;

        let waiter_gate = Arc::clone(&gate);
        let waiter = tokio::spawn(async move {
            let _guard = waiter_gate.begin().await;
        });

        tokio::time::sleep(Duration::from_millis(20)).await;
        assert!(
            !waiter.is_finished(),
            "waiter must not pass while the gate is held"
        );

        drop(held);
        waiter
            .await
            .expect("waiter task should finish once the gate frees");
    }

    #[tokio::test]
    async fn bounded_fetch_passes_through_a_successful_fetch() {
        let result: Result<u8, String> =
            bounded_fetch(Duration::from_secs(5), async { Ok::<u8, String>(7) }).await;
        assert_eq!(result, Ok(7));
    }

    #[tokio::test]
    async fn bounded_fetch_adds_context_to_a_fetch_error() {
        let result: Result<u8, String> =
            bounded_fetch(Duration::from_secs(5), async { Err::<u8, &str>("boom") }).await;
        assert_eq!(
            result,
            Err("Failed to fetch PACS services: boom".to_string())
        );
    }

    #[tokio::test]
    async fn bounded_fetch_reports_a_hung_fetch_as_timed_out() {
        let result: Result<u8, String> = bounded_fetch(
            Duration::from_millis(10),
            std::future::pending::<Result<u8, String>>(),
        )
        .await;
        let err = result.expect_err("a fetch that never completes must time out");
        assert!(
            err.starts_with("Timed out fetching PACS services after"),
            "unexpected message: {err}"
        );
    }

    #[test]
    fn api_key_configured_rejects_empty_and_blank_keys() {
        assert!(!api_key_configured(""));
        assert!(!api_key_configured("   "));
    }

    #[test]
    fn api_key_configured_accepts_a_key() {
        assert!(api_key_configured("test-key"));
    }
}
