use std::time::{Duration, Instant};

/// The first updates of a burst might be a keystroke and its echo. Only
/// throttle traffic that is actually arriving faster than the frame clock.
#[derive(Default)]
pub(super) struct Refresh {
    last: Option<Instant>,
    burst: u8,
}

impl Refresh {
    pub fn delay(&mut self, now: Instant) -> Duration {
        let Some(last) = self.last else {
            return Duration::ZERO;
        };
        let gap = now.saturating_duration_since(last);
        if gap >= Duration::from_millis(3) {
            self.burst = 0;
            return Duration::ZERO;
        }
        self.burst = self.burst.saturating_add(1);
        if self.burst < 3 {
            return Duration::ZERO;
        }
        Duration::from_millis(6).saturating_sub(gap)
    }

    pub fn sent(&mut self, now: Instant) {
        self.last = Some(now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coalesces_floods_but_allows_per_frame_keystrokes_and_final_echo() {
        let mut throttle = Refresh::default();
        let start = Instant::now();
        for ms in [0, 7, 14, 21, 22, 23] {
            let t = start + Duration::from_millis(ms);
            assert!(throttle.delay(t).is_zero());
            throttle.sent(t);
        }
        for ms in [24, 30, 36] {
            let t = start + Duration::from_millis(ms);
            let wait = throttle.delay(t);
            assert_eq!(wait, Duration::from_millis(5));
            throttle.sent(t + wait);
        }
        assert!(throttle.delay(start + Duration::from_millis(50)).is_zero());
    }
}
