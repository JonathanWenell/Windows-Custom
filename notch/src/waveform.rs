//! Bounded amplitude history; unknown portions are distinct from measured silence.
use crate::{model::Media, seek::Track};
pub const LIMIT: f64 = 480.;
pub const BINS: usize = 384;
pub fn eligible(duration: f64) -> bool {
    duration.is_finite() && duration > 0. && duration <= LIMIT
}
#[derive(Default)]
pub struct Waveform {
    pub track: Track,
    pub peaks: Vec<Option<f32>>,
    pub complete: bool,
    pub loading: bool,
    pub error: String,
}
impl Waveform {
    pub fn select(&mut self, media: &Media) {
        let track = Track::of(media);
        if self.track != track {
            *self = Self {
                track,
                peaks: if eligible(media.duration) {
                    vec![None; BINS]
                } else {
                    Vec::new()
                },
                ..Default::default()
            };
        }
    }
    pub fn sample(&mut self, track: &Track, duration: f64, position: f64, peak: f32) {
        if self.track != *track
            || self.complete
            || !eligible(duration)
            || !position.is_finite()
            || position < 0.
            || position > duration
            || !peak.is_finite()
            || self.peaks.len() != BINS
        {
            return;
        }
        let index = ((position / duration) * BINS as f64) as usize;
        let slot = &mut self.peaks[index.min(BINS - 1)];
        *slot = Some(slot.unwrap_or(0.).max(peak.clamp(0., 1.)));
    }
    pub fn load(&mut self, track: &Track, result: Result<Vec<Option<f32>>, String>) {
        if self.track != *track {
            return;
        }
        self.loading = false;
        match result {
            Ok(peaks) if peaks.len() == BINS => {
                self.peaks = peaks;
                self.complete = true;
                self.error.clear();
            }
            Ok(_) => self.error = "Invalid waveform.".into(),
            Err(error) => self.error = error,
        }
    }
    pub fn level(&self, from: usize, to: usize) -> Option<f32> {
        self.peaks
            .get(from..to.min(self.peaks.len()))?
            .iter()
            .flatten()
            .copied()
            .reduce(f32::max)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exactly_eight_minutes_is_allowed_but_long_and_unknown_media_never_allocate_bins() {
        for duration in [480.001, 3600., 0., -1., f64::NAN, f64::INFINITY] {
            assert!(!eligible(duration));
            let mut w = Waveform::default();
            w.select(&Media {
                title: "fixture".into(),
                duration,
                ..Default::default()
            });
            assert!(w.peaks.is_empty());
        }
        assert!(eligible(480.));
    }
    #[test]
    fn silence_is_zero_and_unheard_audio_is_unknown_not_invented() {
        let m = Media {
            title: "fixture".into(),
            duration: 120.,
            ..Default::default()
        };
        let mut w = Waveform::default();
        w.select(&m);
        let track = Track::of(&m);
        w.sample(&track, 120., 0., 0.);
        w.sample(&track, 120., 30., 0.8);
        assert_eq!(w.peaks[0], Some(0.));
        assert_eq!(w.peaks[96], Some(0.8));
        assert_eq!(w.peaks[97], None);
        w.sample(&Track::default(), 120., 40., 1.);
        assert_eq!(w.peaks[128], None);
        w.load(&Track::default(), Ok(vec![Some(1.); BINS]));
        assert!(!w.complete);
    }
}
