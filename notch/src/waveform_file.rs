//! Optional local-file analysis. Never downloads audio or decodes long media.
use crate::{
    seek::Track,
    waveform::{self, BINS},
};
use std::{
    fs::File,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
use symphonia::core::{
    audio::SampleBuffer, codecs::DecoderOptions, errors::Error, formats::FormatOptions,
    io::MediaSourceStream, meta::MetadataOptions, probe::Hint,
};

pub fn analyze(
    path: &Path,
    duration: f64,
    cancel: &AtomicBool,
) -> Result<Vec<Option<f32>>, String> {
    // This guard precedes even opening the file, let alone creating a decoder.
    if !waveform::eligible(duration) {
        return Err("Waveforms are available for tracks up to 8 minutes.".into());
    }
    let file = File::open(path).map_err(|_| "Couldn't open this audio file.")?;
    if file
        .metadata()
        .map_err(|_| "Couldn't read this file.")?
        .len()
        > 256 * 1024 * 1024
    {
        return Err("Choose an audio file smaller than 256 MB.".into());
    }
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let mut format = symphonia::default::get_probe()
        .format(
            &hint,
            MediaSourceStream::new(Box::new(file), Default::default()),
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|_| "This audio format isn't supported.")?
        .format;
    let track = format
        .default_track()
        .ok_or("No audio track in this file.")?;
    let params = &track.codec_params;
    let rate = params
        .sample_rate
        .ok_or("This file doesn't report its sample rate.")?;
    let base = params
        .time_base
        .ok_or("This file doesn't report its duration.")?;
    let frames = params
        .n_frames
        .ok_or("This file doesn't report its duration; no analysis was started.")?;
    let length = base.calc_time(frames);
    let seconds = length.seconds as f64 + length.frac;
    if !waveform::eligible(seconds) {
        return Err("This file is longer than 8 minutes or has no duration.".into());
    }
    if (seconds - duration).abs() > 2. {
        return Err(
            "Choose the audio file for the currently playing track (duration must match).".into(),
        );
    }
    if rate == 0 || rate > 192_000 || params.channels.is_none_or(|c| c.count() > 8) {
        return Err("Unsupported audio sample format.".into());
    }
    let track_id = track.id;
    let start_ts = params.start_ts;
    let mut decoder = symphonia::default::get_codecs()
        .make(params, &DecoderOptions::default())
        .map_err(|_| "This audio codec isn't supported.")?;
    let mut peaks = vec![None; BINS];
    let mut decoded_frames = 0u64;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("Analysis cancelled.".into());
        }
        if Instant::now() >= deadline {
            return Err("Analysis stopped after 15 seconds.".into());
        }
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(Error::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(_) => return Err("Couldn't read the entire audio file.".into()),
        };
        if packet.track_id() != track_id {
            continue;
        }
        let t = base.calc_time(packet.ts().saturating_sub(start_ts));
        let position = t.seconds as f64 + t.frac;
        if position > waveform::LIMIT {
            return Err("Audio exceeds the 8-minute limit.".into());
        }
        let decoded = decoder
            .decode(&packet)
            .map_err(|_| "Couldn't decode this audio file.")?;
        let spec = *decoded.spec();
        if spec.rate != rate || spec.channels.count() > 8 || decoded.capacity() > 192_000 {
            return Err("Unsupported audio format change.".into());
        }
        let mut buffer = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
        buffer.copy_interleaved_ref(decoded);
        let channels = spec.channels.count();
        if channels == 0 {
            return Err("No audio channels.".into());
        }
        decoded_frames += (buffer.samples().len() / channels) as u64;
        if decoded_frames as f64 / rate as f64 > waveform::LIMIT + 0.1 {
            return Err("Audio exceeds the 8-minute limit.".into());
        }
        for (frame, samples) in buffer.samples().chunks_exact(channels).enumerate() {
            let at = position + frame as f64 / rate as f64;
            let index = ((at / duration) * BINS as f64) as usize;
            if index >= BINS {
                continue;
            }
            let peak = samples
                .iter()
                .filter(|v| v.is_finite())
                .fold(0.0_f32, |p, v| p.max(v.abs().min(1.)));
            peaks[index] = Some(peaks[index].unwrap_or(0.0_f32).max(peak));
        }
    }
    if decoded_frames == 0 {
        return Err("This file contains no audio samples.".into());
    }
    Ok(peaks)
}

type Loaded = (Track, Result<Option<Vec<Option<f32>>>, String>);
#[derive(Default)]
pub struct Loader {
    job: Option<(Track, Arc<AtomicBool>, mpsc::Receiver<Loaded>)>,
}
impl Loader {
    pub fn select(&mut self, track: &Track) {
        if self.job.as_ref().is_some_and(|j| &j.0 != track) {
            self.cancel();
        }
    }
    pub fn cancel(&mut self) {
        if let Some((_, cancel, _)) = self.job.take() {
            cancel.store(true, Ordering::Relaxed);
        }
    }
    pub fn start(&mut self, track: Track, duration: f64, ctx: egui::Context) {
        if self.job.is_some() || !waveform::eligible(duration) {
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        let (tx, rx) = mpsc::channel();
        self.job = Some((track.clone(), cancel, rx));
        std::thread::Builder::new()
            .name("notch-waveform-file".into())
            .spawn(move || {
                let path = rfd::FileDialog::new()
                    .set_title("Choose the audio file for this track")
                    .add_filter("Audio", &["wav", "mp3", "flac", "m4a", "ogg"])
                    .pick_file();
                let result = if stop.load(Ordering::Relaxed) {
                    Ok(None)
                } else {
                    path.map_or(Ok(None), |p| analyze(&p, duration, &stop).map(Some))
                };
                let _ = tx.send((track, result));
                ctx.request_repaint();
            })
            .expect("Couldn't start waveform analysis");
    }
    pub fn poll(&mut self) -> Option<Loaded> {
        let result = self.job.as_ref()?.2.try_recv().ok()?;
        self.job = None;
        Some(result)
    }
}
impl Drop for Loader {
    fn drop(&mut self) {
        self.cancel();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn wav(seconds: u32) -> Vec<u8> {
        let rate = 8000u32;
        let bytes = seconds * rate * 2;
        let mut b = Vec::new();
        b.extend(b"RIFF");
        b.extend((36 + bytes).to_le_bytes());
        b.extend(b"WAVEfmt ");
        b.extend(16u32.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(rate.to_le_bytes());
        b.extend((rate * 2).to_le_bytes());
        b.extend(2u16.to_le_bytes());
        b.extend(16u16.to_le_bytes());
        b.extend(b"data");
        b.extend(bytes.to_le_bytes());
        for i in 0..seconds * rate {
            b.extend(
                (if i < 30 * rate {
                    0i16
                } else {
                    if i % 2 == 0 { 16000i16 } else { -16000i16 }
                })
                .to_le_bytes(),
            );
        }
        b
    }
    #[test]
    fn pcm_waveform_preserves_a_thirty_second_silent_intro() {
        let path = std::env::temp_dir().join(format!("notch-wave-test-{}.wav", std::process::id()));
        std::fs::write(&path, wav(40)).unwrap();
        let peaks = analyze(&path, 40., &AtomicBool::new(false)).unwrap();
        std::fs::remove_file(path).unwrap();
        assert!(peaks[..280].iter().all(|p| *p == Some(0.)));
        assert!(peaks[290..380].iter().all(|p| p.unwrap_or(0.) > 0.45));
    }
    #[test]
    fn long_media_is_rejected_before_opening_a_file() {
        assert!(
            analyze(
                Path::new("this-file-does-not-exist"),
                3600.,
                &AtomicBool::new(false)
            )
            .unwrap_err()
            .contains("8 minutes")
        );
    }
    #[test]
    fn long_file_header_and_cancelled_work_never_decode_audio() {
        let path =
            std::env::temp_dir().join(format!("notch-wave-limit-{}.wav", std::process::id()));
        let mut header = wav(0);
        let bytes = 3600u32 * 8000 * 2;
        header[4..8].copy_from_slice(&(bytes + 36).to_le_bytes());
        header[40..44].copy_from_slice(&bytes.to_le_bytes());
        std::fs::write(&path, header).unwrap();
        assert!(analyze(&path, 120., &AtomicBool::new(false)).is_err());
        std::fs::write(&path, wav(1)).unwrap();
        assert!(
            analyze(&path, 1., &AtomicBool::new(true))
                .unwrap_err()
                .contains("cancelled")
        );
        std::fs::remove_file(path).unwrap();
    }
}
