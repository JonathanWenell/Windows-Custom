use crate::model::{AppAudio, Battery, Media, Settings};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Track,
    Volume,
    Charging,
    Timer,
}
#[derive(Clone)]
pub struct Notice {
    pub kind: Kind,
    pub title: String,
    pub detail: String,
    pub level: Option<f32>,
}
impl Notice {
    pub fn priority(&self) -> u8 {
        match self.kind {
            Kind::Timer => 3,
            Kind::Charging => 1,
            Kind::Track => 0,
            Kind::Volume => 2,
        }
    }
}
#[derive(Default)]
pub struct Popups {
    active: Option<Notice>,
    until: f64,
    observed: bool,
    track: String,
    battery: Option<Battery>,
    audio: Option<AppAudio>,
}
impl Popups {
    pub fn current(&self, now: f64) -> Option<&Notice> {
        self.active.as_ref().filter(|_| now < self.until)
    }
    pub fn push(&mut self, notice: Notice, now: f64) {
        if self
            .current(now)
            .is_some_and(|active| active.priority() > notice.priority())
        {
            return;
        }
        self.until = now + if notice.kind == Kind::Timer { 5.0 } else { 3.2 };
        self.active = Some(notice);
    }
    pub fn dismiss(&mut self) {
        self.active = None;
    }
    pub fn remaining(&self, now: f64) -> Option<f64> {
        self.current(now).map(|_| (self.until - now).max(0.001))
    }
    pub fn observe(
        &mut self,
        media: &Media,
        battery: Battery,
        audio: Option<&AppAudio>,
        now: f64,
        settings: &Settings,
    ) {
        let track = format!("{}|{}|{}", media.source_id, media.title, media.artist);
        if self.observed && settings.activity_popups {
            if settings.popup_tracks && track != self.track && !media.title.is_empty() {
                self.push(
                    Notice {
                        kind: Kind::Track,
                        title: media.title.clone(),
                        detail: if media.artist.is_empty() {
                            "Now playing".into()
                        } else {
                            media.artist.clone()
                        },
                        level: None,
                    },
                    now,
                );
            }
            if settings.popup_charging
                && self.battery.is_some_and(|old| {
                    old.percent.is_some()
                        && battery.percent.is_some()
                        && old.charging != battery.charging
                })
            {
                self.push(
                    Notice {
                        kind: Kind::Charging,
                        title: if battery.charging {
                            "Charging"
                        } else {
                            "On battery"
                        }
                        .into(),
                        detail: format!("{}% battery", battery.percent.unwrap_or(0)),
                        level: battery.percent.map(|p| p as f32 / 100.0),
                    },
                    now,
                );
            }
        }
        self.track = track;
        self.battery = Some(battery);
        self.observe_audio(audio, now, settings);
        self.observed = true;
    }
    pub fn observe_audio(&mut self, audio: Option<&AppAudio>, now: f64, settings: &Settings) {
        if settings.activity_popups && settings.popup_volume {
            if let (Some(old), Some(new)) = (&self.audio, audio) {
                if old.source_id == new.source_id
                    && old.controllable()
                    && new.controllable()
                    && old.control == new.control
                    && ((old.volume - new.volume).abs() >= 0.015 || old.muted != new.muted)
                {
                    self.push(
                        Notice {
                            kind: Kind::Volume,
                            title: if new.muted {
                                "Muted".into()
                            } else {
                                format!("Volume {}%", (new.volume * 100.0).round())
                            },
                            detail: new.app_name.clone(),
                            level: Some(if new.muted { 0.0 } else { new.volume }),
                        },
                        now,
                    );
                }
            }
        }
        self.audio = audio.cloned();
    }
    pub fn timer(&mut self, now: f64, settings: &Settings) {
        if settings.activity_popups && settings.popup_timer {
            self.push(
                Notice {
                    kind: Kind::Timer,
                    title: "Focus complete".into(),
                    detail: "Time for a little break.".into(),
                    level: Some(1.0),
                },
                now,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn notice(kind: Kind) -> Notice {
        Notice {
            kind,
            title: "Test".into(),
            detail: String::new(),
            level: None,
        }
    }
    #[test]
    fn initial_snapshots_are_quiet_and_position_updates_are_not_tracks() {
        let mut p = Popups::default();
        let mut s = Settings::default();
        s.popup_tracks = true;
        let mut m = Media {
            title: "Song".into(),
            ..Default::default()
        };
        let b = Battery {
            percent: Some(70),
            charging: true,
        };
        p.observe(&m, b, None, 0.0, &s);
        m.position = 10.0;
        p.observe(&m, b, None, 1.0, &s);
        assert!(p.current(1.0).is_none());
        m.title = "Next song".into();
        p.observe(&m, b, None, 2.0, &s);
        assert_eq!(p.current(2.0).unwrap().kind, Kind::Track);
    }
    #[test]
    fn higher_priority_notices_survive_volume_bursts_and_expire() {
        let mut p = Popups::default();
        p.push(notice(Kind::Timer), 0.0);
        for i in 0..20 {
            p.push(notice(Kind::Volume), i as f64 / 10.0);
        }
        assert_eq!(p.current(3.0).unwrap().kind, Kind::Timer);
        assert!(p.current(5.1).is_none());
        p.push(notice(Kind::Volume), 6.0);
        p.push(notice(Kind::Volume), 8.0);
        assert!(p.current(10.0).is_some());
        p.dismiss();
        assert!(p.current(10.0).is_none());
    }
    #[test]
    fn disabled_popups_still_advance_baselines_without_replaying_old_events() {
        let mut p = Popups::default();
        let mut s = Settings::default();
        s.activity_popups = false;
        let m = Media {
            title: "Song".into(),
            ..Default::default()
        };
        p.observe(&m, Battery::default(), None, 0.0, &s);
        s.activity_popups = true;
        p.observe(&m, Battery::default(), None, 1.0, &s);
        assert!(p.current(1.0).is_none());
    }
    #[test]
    fn losing_local_volume_capability_does_not_create_a_fake_zero_volume_popup() {
        use crate::model::{AudioControl, AudioUnavailable};
        let mut p = Popups::default();
        let s = Settings::default();
        let mut audio = AppAudio {
            source_id: "Spotify.exe".into(),
            app_name: "Spotify".into(),
            volume: 0.6,
            muted: false,
            control: AudioControl::Spotify,
        };
        p.observe_audio(Some(&audio), 0.0, &s);
        audio.control = AudioControl::Unavailable(AudioUnavailable::NoLocalAudio);
        audio.volume = 0.0;
        p.observe_audio(Some(&audio), 1.0, &s);
        assert!(p.current(1.0).is_none());
        audio.control = AudioControl::Spotify;
        audio.volume = 0.26;
        p.observe_audio(Some(&audio), 2.0, &s);
        assert!(p.current(2.0).is_none());
        audio.volume = 0.5;
        p.observe_audio(Some(&audio), 3.0, &s);
        assert_eq!(p.current(3.0).unwrap().kind, Kind::Volume);
    }
}
