use std::time::{Duration, Instant};

/// A pending drag never replaces a confirmed audio snapshot. Out-of-order
/// acknowledgements cannot move a newer drag or report an old write as success.
#[derive(Default)]
pub struct Edit {
    sequence: u64,
    source: String,
    pending: Option<(f32, Instant)>,
}
impl Edit {
    pub fn begin(&mut self, source: &str, value: f32, now: Instant) -> u64 {
        self.sequence = self.sequence.wrapping_add(1);
        self.source = source.into();
        self.pending = Some((value, now));
        self.sequence
    }
    pub fn value(&self, source: &str, confirmed: f32) -> f32 {
        self.pending
            .filter(|_| self.source == source)
            .map_or(confirmed, |(v, _)| v)
    }
    pub fn pending(&self, source: &str) -> bool {
        self.source == source && self.pending.is_some()
    }
    pub fn finish(&mut self, source: &str, sequence: u64) -> bool {
        if self.source != source || self.sequence != sequence {
            return false;
        }
        self.pending = None;
        true
    }
    pub fn cancel(&mut self) {
        self.pending = None;
    }
    pub fn timed_out(&mut self, now: Instant) -> bool {
        if self
            .pending
            .is_some_and(|(_, sent)| now.saturating_duration_since(sent) > Duration::from_secs(5))
        {
            self.pending = None;
            true
        } else {
            false
        }
    }
}

/// UI Automation ranges can be either 0..1 or 0..100. Use the provider's range,
/// reject invalid values, and never turn a missing range into a usable slider.
#[derive(Clone, Copy, Debug)]
pub struct Range {
    pub min: f64,
    pub max: f64,
    pub value: f64,
    pub writable: bool,
}
impl Range {
    pub fn normalized(self) -> Option<f32> {
        if !self.min.is_finite()
            || !self.max.is_finite()
            || !self.value.is_finite()
            || self.max <= self.min
            || !(self.max - self.min).is_finite()
            || self.value < self.min - 0.001
            || self.value > self.max + 0.001
        {
            return None;
        }
        Some(((self.value - self.min) / (self.max - self.min)).clamp(0.0, 1.0) as f32)
    }
    pub fn target(self, value: f32) -> Result<f64, String> {
        if !self.writable || self.normalized().is_none() || !value.is_finite() {
            return Err("Spotify's volume control is unavailable or read-only.".into());
        }
        // Avoid 0.52f32 becoming 51.999998 in a 0..100 native provider, which
        // may truncate it to 51. Keep finer precision than a volume UI needs.
        let fraction = (value.clamp(0.0, 1.0) as f64 * 1_000_000.0).round() / 1_000_000.0;
        let target = self.min + fraction * (self.max - self.min);
        let target = if target.abs() < 1_000_000.0 {
            (target * 1_000_000_000.0).round() / 1_000_000_000.0
        } else {
            target
        };
        Ok(target.clamp(self.min, self.max))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn older_acknowledgements_cannot_overwrite_a_newer_drag() {
        let now = Instant::now();
        let mut edit = Edit::default();
        let old = edit.begin("Spotify", 0.2, now);
        let latest = edit.begin("Spotify", 0.7, now);
        assert!(!edit.finish("Spotify", old));
        assert!(edit.pending("Spotify"));
        assert_eq!(edit.value("Spotify", 0.1), 0.7);
        assert_eq!(edit.value("Other", 0.5), 0.5);
        assert!(edit.finish("Spotify", latest));
        assert_eq!(edit.value("Spotify", 0.37), 0.37);
        edit.begin("Spotify", 0.8, now);
        assert!(edit.timed_out(now + Duration::from_secs(6)));
        assert_eq!(edit.value("Spotify", 0.37), 0.37);
    }
    #[test]
    fn native_range_units_are_preserved_and_invalid_controls_are_rejected() {
        for max in [1.0, 100.0] {
            let range = Range {
                min: 0.0,
                max,
                value: max * 0.26,
                writable: true,
            };
            assert!((range.normalized().unwrap() - 0.26).abs() < 0.0001);
            assert!((range.target(0.52).unwrap() - max * 0.52).abs() < 0.0001);
            assert!(
                Range {
                    writable: false,
                    ..range
                }
                .target(0.5)
                .is_err()
            );
        }
        for range in [
            Range {
                min: 0.0,
                max: 0.0,
                value: 0.0,
                writable: true,
            },
            Range {
                min: 0.0,
                max: 1.0,
                value: f64::NAN,
                writable: true,
            },
            Range {
                min: 0.0,
                max: 1.0,
                value: 90.0,
                writable: true,
            },
        ] {
            assert!(range.normalized().is_none());
            assert!(range.target(0.5).is_err());
        }
    }
    #[test]
    fn integer_native_providers_do_not_truncate_float_noise_to_the_previous_percent() {
        let range = Range {
            min: 0.0,
            max: 100.0,
            value: 26.0,
            writable: true,
        };
        for percent in 0..=100 {
            let target = range.target(percent as f32 / 100.0).unwrap();
            assert_eq!(target as i32, percent, "{percent}% mapped to {target}");
        }
    }
}
