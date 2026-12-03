//! Low-cost app-session metering is isolated from artwork, volume automation and UI.
use crate::{model::Media, seek::Track, waveform, worker::Event};
use std::{
    sync::mpsc::{Receiver, RecvTimeoutError, Sender},
    time::{Duration, Instant},
};
pub fn run(rx: Receiver<Media>, tx: Sender<Event>, ctx: egui::Context) {
    let mut audio = crate::app_audio::Audio::new();
    let mut snapshot: Option<(Media, Instant)> = None;
    loop {
        let active = snapshot.as_ref().is_some_and(|(m, at)| {
            m.playing && waveform::eligible(m.duration) && at.elapsed() < Duration::from_secs(3)
        });
        match rx.recv_timeout(Duration::from_millis(if active { 80 } else { 500 })) {
            Ok(mut media) => {
                while let Ok(latest) = rx.try_recv() {
                    media = latest;
                }
                snapshot = Some((media, Instant::now()));
            }
            Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => {}
        }
        let Some((m, at)) = &snapshot else {
            continue;
        };
        // Check before enumerating audio sessions or reading any meter.
        if !waveform::eligible(m.duration) || !m.playing || at.elapsed() >= Duration::from_secs(3) {
            continue;
        }
        if let Some(peak) = audio.peak(&m.source_id) {
            let position = (m.position + at.elapsed().as_secs_f64()).min(m.duration);
            if tx
                .send(Event::WaveSample(Track::of(m), m.duration, position, peak))
                .is_err()
            {
                return;
            }
            ctx.request_repaint();
        }
    }
}
