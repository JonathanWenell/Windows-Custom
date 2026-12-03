use std::time::{Duration, Instant};
pub const MAX_SECONDS: u64 = 24 * 60 * 60 - 1;
pub const ORANGE: egui::Color32 = egui::Color32::from_rgb(255, 171, 0);

pub struct Timer {
    pub end: Option<Instant>,
    pub left: Duration,
    pub length: Duration,
}
impl Default for Timer {
    fn default() -> Self {
        Self {
            end: None,
            left: Duration::from_secs(900),
            length: Duration::from_secs(900),
        }
    }
}
impl Timer {
    pub fn configure(&mut self, seconds: u64) -> bool {
        if self.end.is_some() {
            return false;
        }
        self.length = Duration::from_secs(seconds.clamp(1, MAX_SECONDS));
        self.left = self.length;
        true
    }
    pub fn tick(&mut self, now: Instant) -> bool {
        let Some(end) = self.end else {
            return false;
        };
        self.left = end.saturating_duration_since(now);
        if self.left.is_zero() {
            self.end = None;
            true
        } else {
            false
        }
    }
    pub fn toggle(&mut self, now: Instant) {
        if self.end.is_some() {
            self.tick(now);
            self.end = None;
        } else {
            if self.left.is_zero() {
                self.left = self.length;
            }
            self.end = Some(now + self.left);
        }
    }
    pub fn cancel(&mut self) {
        self.end = None;
        self.left = self.length;
    }
    pub fn idle(&self) -> bool {
        self.end.is_none() && self.left == self.length
    }
}
pub fn parts(seconds: u64) -> [u64; 3] {
    let seconds = seconds.min(MAX_SECONDS);
    [seconds / 3600, seconds / 60 % 60, seconds % 60]
}
pub fn seconds(parts: [u64; 3]) -> u64 {
    (parts[0].min(23) * 3600 + parts[1].min(59) * 60 + parts[2].min(59)).max(1)
}
pub fn display(duration: Duration) -> String {
    let seconds = duration.as_secs() + u64::from(duration.subsec_nanos() > 0);
    if seconds >= 3600 {
        format!(
            "{}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        )
    } else {
        format!("{}:{:02}", seconds / 60, seconds % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn custom_durations_are_bounded_and_roundtrip_all_fields() {
        for seconds in [1, 59, 60, 1500, 3600, 3723, MAX_SECONDS] {
            assert_eq!(self::seconds(parts(seconds)), seconds);
        }
        assert_eq!(seconds([0, 0, 0]), 1);
        assert_eq!(seconds([u64::MAX; 3]), MAX_SECONDS);
        assert_eq!(display(Duration::from_millis(3_723_001)), "1:02:04");
    }
    #[test]
    fn pause_resume_cancel_and_completion_preserve_a_custom_duration() {
        let now = Instant::now();
        let mut timer = Timer::default();
        timer.configure(3723);
        timer.toggle(now);
        assert!(!timer.configure(60));
        timer.toggle(now + Duration::from_secs(23));
        assert_eq!(timer.left.as_secs(), 3700);
        timer.toggle(now + Duration::from_secs(60));
        assert!(!timer.tick(now + Duration::from_secs(3759)));
        assert!(timer.tick(now + Duration::from_secs(3760)));
        assert!(!timer.tick(now + Duration::from_secs(3761)));
        timer.toggle(now + Duration::from_secs(4000));
        assert_eq!(timer.left.as_secs(), 3723);
        timer.cancel();
        assert!(timer.idle());
        assert_eq!(timer.length.as_secs(), 3723);
    }
}

#[derive(Default)]
pub struct Stopwatch {
    started: Option<Instant>,
    accumulated: Duration,
}
impl Stopwatch {
    pub fn running(&self) -> bool {
        self.started.is_some()
    }
    pub fn elapsed(&self, now: Instant) -> Duration {
        self.accumulated
            + self
                .started
                .map(|start| now.saturating_duration_since(start))
                .unwrap_or_default()
    }
    pub fn toggle(&mut self, now: Instant) {
        if self.started.is_some() {
            self.accumulated = self.elapsed(now);
            self.started = None;
        } else {
            self.started = Some(now);
        }
    }
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}
#[cfg(test)]
mod stopwatch_tests {
    use super::*;
    #[test]
    fn pause_excludes_stopped_time_and_reset_clears_the_running_clock() {
        let mut clock = Stopwatch::default();
        let now = Instant::now();
        clock.toggle(now);
        clock.toggle(now + Duration::from_secs(12));
        assert_eq!(clock.elapsed(now + Duration::from_secs(30)).as_secs(), 12);
        clock.toggle(now + Duration::from_secs(40));
        assert_eq!(clock.elapsed(now + Duration::from_secs(45)).as_secs(), 17);
        clock.reset();
        assert!(!clock.running());
        assert!(clock.elapsed(now + Duration::from_secs(60)).is_zero());
    }
}
