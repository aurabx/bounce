#[cfg(test)]
mod tests {
    use super::super::pacs_refresh::RefreshThrottle;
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
}
