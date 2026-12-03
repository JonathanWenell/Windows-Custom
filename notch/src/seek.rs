//! Presentation clock and transactional scrubbing. Native seeks happen on release,
//! while pointer feedback never waits for a media-app round trip.
use crate::model::Media;
use std::time::{Duration, Instant};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Track(pub String, pub String, pub String, pub u64);
impl Track {
    pub fn of(m: &Media) -> Self {
        Self(
            m.source_id.clone(),
            m.title.clone(),
            m.artist.clone(),
            if m.duration.is_finite() {
                (m.duration.max(0.) * 10.).round() as u64
            } else {
                0
            },
        )
    }
}
struct Anchor {
    track: Track,
    position: f64,
    duration: f64,
    at: Instant,
}
struct Pending {
    id: u64,
    position: f64,
    at: Instant,
    acknowledged: bool,
}
#[derive(Default)]
pub struct Scrub {
    anchor: Option<Anchor>,
    drag: Option<f64>,
    pending: Option<Pending>,
    drag_cancelled: bool,
}
fn bounded(value: f64, duration: f64) -> f64 {
    if value.is_finite() && duration.is_finite() {
        value.clamp(0., duration.max(0.))
    } else {
        0.
    }
}
pub fn snapshot_position(
    position: f64,
    duration: f64,
    playing: bool,
    updated: Option<i64>,
    now: i64,
) -> f64 {
    let elapsed = if playing {
        updated.filter(|t| *t > 0).map_or(0., |t| {
            (now.saturating_sub(t).max(0) as f64 / 10_000_000.).min(duration.max(0.))
        })
    } else {
        0.
    };
    bounded(position + elapsed, duration)
}
impl Scrub {
    pub fn observe(&mut self, m: &Media, now: Instant) {
        let track = Track::of(m);
        if self.anchor.as_ref().is_none_or(|a| a.track != track) {
            self.cancel_drag();
            self.pending = None;
        }
        if let Some(p) = &self.pending {
            let expected = p.position
                + if m.playing {
                    now.duration_since(p.at).as_secs_f64()
                } else {
                    0.
                };
            if now.duration_since(p.at) >= Duration::from_secs(3)
                || (p.acknowledged && (m.position - expected).abs() < 1.5)
            {
                self.pending = None;
            }
        }
        self.anchor = Some(Anchor {
            track,
            position: m.position,
            duration: m.duration,
            at: now,
        });
    }
    pub fn value(&self, m: &Media, now: Instant) -> f64 {
        let Some(a) = self.anchor.as_ref().filter(|a| a.track == Track::of(m)) else {
            return bounded(m.position, m.duration);
        };
        if let Some(v) = self.drag {
            return bounded(v, a.duration);
        }
        let (position, at) = self
            .pending
            .as_ref()
            .filter(|p| now.duration_since(p.at) < Duration::from_secs(3))
            .map_or((a.position, a.at), |p| (p.position, p.at));
        bounded(
            position
                + if m.playing {
                    now.duration_since(at).as_secs_f64()
                } else {
                    0.
                },
            a.duration,
        )
    }
    pub fn begin(&mut self, m: &Media, now: Instant) {
        if self.drag_cancelled {
            return;
        }
        if self.anchor.as_ref().is_none_or(|a| a.track != Track::of(m)) {
            self.observe(m, now);
        }
        self.drag = Some(self.value(m, now));
    }
    pub fn drag(&mut self, position: f64, duration: f64) {
        if self.drag.is_some() {
            self.drag = Some(bounded(position, duration));
        }
    }
    pub fn take_drag(&mut self) -> Option<f64> {
        if self.drag_cancelled {
            self.drag_cancelled = false;
            self.drag = None;
            return None;
        }
        self.drag.take()
    }
    pub fn cancel_drag(&mut self) {
        if self.drag.is_some() {
            self.drag_cancelled = true;
        }
        self.drag = None;
    }
    pub fn submitted(&mut self, id: u64, position: f64, m: &Media, now: Instant) {
        if self.anchor.as_ref().is_none_or(|a| a.track != Track::of(m)) {
            self.observe(m, now);
        }
        self.pending = Some(Pending {
            id,
            position: bounded(position, m.duration),
            at: now,
            acknowledged: false,
        });
    }
    pub fn finish(&mut self, id: u64, ok: bool) {
        if let Some(p) = self.pending.as_mut().filter(|p| p.id == id) {
            if ok {
                p.acknowledged = true;
            } else {
                self.pending = None;
            }
        }
    }
    pub fn playback_changed(&mut self, m: &Media, now: Instant) {
        if let Some(p) = &mut self.pending {
            p.position = m.position;
            p.at = now;
        }
        self.anchor = Some(Anchor {
            track: Track::of(m),
            position: m.position,
            duration: m.duration,
            at: now,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn media() -> Media {
        Media {
            source_id: "player".into(),
            title: "track".into(),
            position: 10.,
            duration: 100.,
            playing: true,
            ..Default::default()
        }
    }
    #[test]
    fn snapshot_uses_the_providers_timestamp_and_paused_tracks_do_not_advance() {
        assert_eq!(
            snapshot_position(10., 100., true, Some(10_000_000), 35_000_000),
            12.5
        );
        assert_eq!(
            snapshot_position(10., 100., false, Some(10_000_000), 35_000_000),
            10.
        );
        assert_eq!(
            snapshot_position(10., 100., true, Some(40_000_000), 35_000_000),
            10.
        );
        assert_eq!(snapshot_position(10., 100., true, Some(0), 35_000_000), 10.);
        assert_eq!(
            snapshot_position(99., 100., true, Some(10_000_000), 35_000_000),
            100.
        );
    }
    #[test]
    fn pausing_an_optimistic_seek_freezes_the_displayed_position() {
        let now = Instant::now();
        let mut m = media();
        let mut s = Scrub::default();
        s.submitted(1, 70., &m, now);
        m.position = s.value(&m, now + Duration::from_secs(1));
        m.playing = false;
        s.playback_changed(&m, now + Duration::from_secs(1));
        assert_eq!(s.value(&m, now + Duration::from_secs(2)), 71.);
    }
    #[test]
    fn escape_cancels_the_whole_pointer_gesture() {
        let now = Instant::now();
        let m = media();
        let mut s = Scrub::default();
        s.begin(&m, now);
        s.drag(80., 100.);
        s.cancel_drag();
        s.begin(&m, now);
        s.drag(90., 100.);
        assert_eq!(s.take_drag(), None);
        s.begin(&m, now);
        s.drag(50., 100.);
        assert_eq!(s.take_drag(), Some(50.));
    }
    #[test]
    fn drag_is_immediate_and_does_not_run_or_get_replaced_by_stale_polling() {
        let now = Instant::now();
        let m = media();
        let mut s = Scrub::default();
        s.observe(&m, now);
        assert_eq!(s.value(&m, now + Duration::from_millis(250)), 10.25);
        s.begin(&m, now);
        s.drag(70., m.duration);
        s.observe(&m, now + Duration::from_secs(1));
        assert_eq!(s.value(&m, now + Duration::from_secs(2)), 70.);
        assert_eq!(s.take_drag(), Some(70.));
        assert_eq!(s.take_drag(), None);
    }
    #[test]
    fn optimistic_seek_survives_old_snapshots_and_rejected_seek_rolls_back() {
        let now = Instant::now();
        let m = media();
        let mut s = Scrub::default();
        s.observe(&m, now);
        s.submitted(1, 70., &m, now);
        s.finish(1, true);
        s.observe(&m, now);
        assert_eq!(s.value(&m, now), 70.);
        s.submitted(2, 80., &m, now);
        s.finish(1, false);
        assert_eq!(s.value(&m, now), 80.);
        s.finish(2, false);
        assert_eq!(s.value(&m, now), 10.);
        s.submitted(3, 60., &m, now);
        assert_eq!(s.value(&m, now + Duration::from_secs(4)), 14.);
    }
    #[test]
    fn track_change_cancels_drag_and_pending_seek_and_bounds_are_safe() {
        let now = Instant::now();
        let mut m = media();
        let mut s = Scrub::default();
        s.begin(&m, now);
        s.drag(999., m.duration);
        assert_eq!(s.take_drag(), Some(100.));
        s.begin(&m, now);
        s.submitted(1, 70., &m, now);
        m.title = "next".into();
        m.position = 0.;
        s.observe(&m, now);
        assert_eq!(s.take_drag(), None);
        assert_eq!(s.value(&m, now), 0.);
        s.begin(&m, now);
        s.drag(f64::NAN, m.duration);
        assert_eq!(s.take_drag(), Some(0.));
    }
}
