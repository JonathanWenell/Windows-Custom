use crate::{
    audio_match,
    model::{AppAudio, AudioControl, AudioUnavailable},
    spotify_volume::{self, Spotify},
};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::*,
        Media::Audio::*,
        Storage::Packaging::Appx::GetApplicationUserModelId,
        System::{Com::*, Threading::*},
    },
    core::{Interface, PWSTR},
};

struct Session {
    control: IAudioSessionControl,
    volume: ISimpleAudioVolume,
}
impl Session {
    fn active(&self) -> bool {
        unsafe { self.control.GetState().ok() == Some(AudioSessionStateActive) }
    }
}

/// Local audio capability is checked on every read/write. Inactive mixer sessions
/// cannot authorize controls for Spotify Connect playback on another device.
pub struct Audio {
    source: String,
    name: String,
    sessions: Vec<Session>,
    scanned: Instant,
    spotify: Spotify,
}
impl Audio {
    /// App-session peaks only; never reads the microphone or the system mix.
    pub fn peak(&mut self, source: &str) -> Option<f32> {
        self.select(source);
        self.sessions
            .iter()
            .filter(|s| s.active())
            .filter_map(|s| unsafe {
                s.control
                    .cast::<windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation>()
                    .ok()?
                    .GetPeakValue()
                    .ok()
                    .filter(|v| v.is_finite())
            })
            .reduce(f32::max)
    }
    pub fn new() -> Self {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        Self {
            source: String::new(),
            name: String::new(),
            sessions: Vec::new(),
            scanned: Instant::now(),
            spotify: Spotify::new(),
        }
    }
    fn select(&mut self, source: &str) {
        if source == self.source && self.scanned.elapsed() < Duration::from_secs(1) {
            return;
        }
        if source != self.source {
            self.spotify.invalidate();
        }
        self.source = source.into();
        self.sessions.clear();
        self.name.clear();
        self.scanned = Instant::now();
        if source.is_empty() {
            return;
        }
        let _ = (|| unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let devices = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            let mut identities = HashMap::new();
            for d in 0..devices.GetCount()?.min(32) {
                let Ok(device) = devices.Item(d) else {
                    continue;
                };
                let Ok(manager) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
                    continue;
                };
                let Ok(sessions) = manager.GetSessionEnumerator() else {
                    continue;
                };
                for n in 0..sessions.GetCount()?.min(512) {
                    let Ok(control) = sessions.GetSession(n) else {
                        continue;
                    };
                    if control.GetState().ok() == Some(AudioSessionStateExpired) {
                        continue;
                    }
                    let Ok(control2) = control.cast::<IAudioSessionControl2>() else {
                        continue;
                    };
                    let Ok(pid) = control2.GetProcessId() else {
                        continue;
                    };
                    if pid == 0 {
                        continue;
                    }
                    let identity = identities
                        .entry(pid)
                        .or_insert_with(|| process_identity(pid));
                    let Some((exe, app_id)) = identity else {
                        continue;
                    };
                    if !audio_match::matches_source(source, exe, app_id) {
                        continue;
                    }
                    if let Ok(volume) = control.cast::<ISimpleAudioVolume>() {
                        if self.name.is_empty() {
                            self.name = audio_match::display_name(exe);
                        }
                        self.sessions.push(Session { control, volume });
                    }
                }
            }
            Ok::<_, windows::core::Error>(())
        })();
    }
    fn unavailable(&self, reason: AudioUnavailable) -> AppAudio {
        AppAudio {
            source_id: self.source.clone(),
            app_name: if spotify_volume::is_spotify(&self.source) {
                "Spotify".into()
            } else if self.name.is_empty() {
                "App volume".into()
            } else {
                self.name.clone()
            },
            volume: 0.0,
            muted: false,
            control: AudioControl::Unavailable(reason),
        }
    }
    fn local(&self) -> bool {
        self.sessions.iter().any(Session::active)
    }
    pub fn read(&mut self, source: &str) -> Option<AppAudio> {
        self.select(source);
        if source.is_empty() {
            return None;
        }
        if !self.local() {
            return Some(self.unavailable(AudioUnavailable::NoLocalAudio));
        }
        if spotify_volume::is_spotify(source) {
            return Some(match self.spotify.read(source) {
                Ok(volume) => AppAudio {
                    source_id: source.into(),
                    app_name: "Spotify".into(),
                    volume,
                    muted: volume <= 0.0001,
                    control: AudioControl::Spotify,
                },
                Err(reason) => self.unavailable(reason),
            });
        }
        let levels: Vec<_> = self
            .sessions
            .iter()
            .filter(|s| s.active())
            .filter_map(|s| unsafe {
                Some((
                    s.volume.GetMasterVolume().ok()?,
                    s.volume.GetMute().ok()?.as_bool(),
                ))
            })
            .collect();
        if levels.is_empty() {
            return Some(self.unavailable(AudioUnavailable::AudioError));
        }
        Some(AppAudio {
            source_id: self.source.clone(),
            app_name: self.name.clone(),
            volume: levels.iter().fold(0.0_f32, |v, s| v.max(s.0)),
            muted: levels.iter().all(|s| s.1),
            control: AudioControl::AppMixer,
        })
    }
    pub fn set(&mut self, source: &str, value: f32) -> Result<(), String> {
        if !value.is_finite() {
            return Err("Invalid volume value.".into());
        }
        self.select(source);
        if !self.local() {
            return Err("No local audio from this app. Check the playback device.".into());
        }
        if spotify_volume::is_spotify(source) {
            let sessions = &self.sessions;
            return self
                .spotify
                .set(source, value, || sessions.iter().any(Session::active));
        }
        let mut count = 0;
        for session in self.sessions.iter().filter(|s| s.active()) {
            unsafe {
                session
                    .volume
                    .SetMasterVolume(value.clamp(0.0, 1.0), std::ptr::null())
                    .map_err(|_| "The app didn't accept its volume change.".to_string())?;
                if value > 0.0 {
                    session
                        .volume
                        .SetMute(false, std::ptr::null())
                        .map_err(|_| "The app couldn't be unmuted.".to_string())?;
                }
                let actual = session
                    .volume
                    .GetMasterVolume()
                    .map_err(|_| "The app didn't confirm its volume.".to_string())?;
                if (actual - value.clamp(0.0, 1.0)).abs() > 0.011 {
                    return Err("The app didn't confirm its volume change.".into());
                }
            }
            count += 1;
        }
        if count == 0 {
            return Err("This app stopped playing audio on this PC.".into());
        }
        Ok(())
    }
    pub fn mute(&mut self, source: &str) -> Result<(), String> {
        let current = self.read(source).ok_or("No playing app is available.")?;
        if !current.controllable() {
            return Err(current.hint().into());
        }
        if current.control == AudioControl::Spotify {
            let sessions = &self.sessions;
            return self
                .spotify
                .toggle_mute(source, || sessions.iter().any(Session::active));
        }
        let mut count = 0;
        for session in self.sessions.iter().filter(|s| s.active()) {
            unsafe {
                session
                    .volume
                    .SetMute(!current.muted, std::ptr::null())
                    .map_err(|_| "The app didn't accept its mute change.".to_string())?;
            }
            count += 1;
        }
        if count == 0 {
            return Err("This app stopped playing audio on this PC.".into());
        }
        Ok(())
    }
}

pub(crate) fn process_identity(pid: u32) -> Option<(String, String)> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let result = (|| {
            let mut path = vec![0u16; 4096];
            let mut length = path.len() as u32;
            QueryFullProcessImageNameW(
                process,
                PROCESS_NAME_WIN32,
                PWSTR(path.as_mut_ptr()),
                &mut length,
            )
            .ok()?;
            let executable = String::from_utf16_lossy(&path[..length as usize]);
            let mut id = vec![0u16; 512];
            let mut id_length = id.len() as u32;
            let app_id =
                if GetApplicationUserModelId(process, &mut id_length, Some(PWSTR(id.as_mut_ptr())))
                    == ERROR_SUCCESS
                {
                    String::from_utf16_lossy(&id[..id_length.saturating_sub(1) as usize])
                } else {
                    String::new()
                };
            Some((executable, app_id))
        })();
        let _ = CloseHandle(process);
        result
    }
}

/// Explicit developer check: creates an inactive, nonpersistent session owned by
/// this process. It never starts an audio stream or writes other apps' volumes.
pub fn self_test() -> Result<serde_json::Value, Box<dyn std::error::Error>> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let endpoint = enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
        let master: Endpoints::IAudioEndpointVolume = endpoint.Activate(CLSCTX_ALL, None)?;
        let master_before = (
            master.GetMasterVolumeLevelScalar()?,
            master.GetMute()?.as_bool(),
        );
        let client: IAudioClient = endpoint.Activate(CLSCTX_ALL, None)?;
        let format = client.GetMixFormat()?;
        let session_id = windows::core::GUID::from_u128(0x536e4485_9f7f_4c36_a705_6e6f74636805);
        let initialized = client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_NOPERSIST,
            1_000_000,
            0,
            format,
            Some(&session_id),
        );
        CoTaskMemFree(Some(format.cast()));
        initialized?;
        let own: ISimpleAudioVolume = client.GetService()?;
        let original = (own.GetMasterVolume()?, own.GetMute()?.as_bool());
        let unrelated_before = unrelated_levels(&endpoint)?;
        let result = (|| -> Result<serde_json::Value, Box<dyn std::error::Error>> {
            let source = std::env::current_exe()?.to_string_lossy().to_string();
            let mut audio = Audio::new();
            let snapshot = audio
                .read(&source)
                .ok_or("Test app session was not discovered")?;
            if snapshot.controllable() {
                return Err("An inactive session incorrectly enabled volume controls".into());
            }
            if audio.sessions.is_empty() {
                return Err("Test app session was not discovered".into());
            }
            if audio.set(&source, 0.37).is_ok()
                || (own.GetMasterVolume()? - original.0).abs() > 0.001
            {
                return Err("Inactive app-volume change wasn't blocked".into());
            }
            if audio.mute(&source).is_ok() || own.GetMute()?.as_bool() != original.1 {
                return Err("Inactive app-mute change wasn't blocked".into());
            }
            let after = unrelated_levels(&endpoint)?;
            for (id, before) in &unrelated_before {
                if let Some(current) = after.get(id) {
                    if (before.0 - current.0).abs() > 0.0001 || before.1 != current.1 {
                        return Err("An unrelated app's level changed during the check".into());
                    }
                }
            }
            let master_after = (
                master.GetMasterVolumeLevelScalar()?,
                master.GetMute()?.as_bool(),
            );
            if (master_before.0 - master_after.0).abs() > 0.0001
                || master_before.1 != master_after.1
            {
                return Err("System-volume isolation check failed".into());
            }
            Ok(serde_json::json!({
                "session_discovered": true, "inactive_volume_disabled": true,
                "inactive_writes_blocked": true, "system_volume_unchanged": true,
                "unrelated_sessions_checked": unrelated_before.len(),
                "audio_stream_started": false
            }))
        })();
        let _ = own.SetMasterVolume(original.0, std::ptr::null());
        let _ = own.SetMute(original.1, std::ptr::null());
        result
    }
}

fn unrelated_levels(endpoint: &IMMDevice) -> windows::core::Result<HashMap<String, (f32, bool)>> {
    unsafe {
        let manager: IAudioSessionManager2 = endpoint.Activate(CLSCTX_ALL, None)?;
        let sessions = manager.GetSessionEnumerator()?;
        let mut levels = HashMap::new();
        for n in 0..sessions.GetCount()? {
            let Ok(control) = sessions.GetSession(n) else {
                continue;
            };
            let Ok(control2) = control.cast::<IAudioSessionControl2>() else {
                continue;
            };
            if control2.GetProcessId().ok() == Some(GetCurrentProcessId()) {
                continue;
            }
            let Ok(volume) = control.cast::<ISimpleAudioVolume>() else {
                continue;
            };
            let Ok(identifier) = control2.GetSessionInstanceIdentifier() else {
                continue;
            };
            let id = identifier.to_string().unwrap_or_default();
            CoTaskMemFree(Some(identifier.0.cast()));
            if let (Ok(value), Ok(mute)) = (volume.GetMasterVolume(), volume.GetMute()) {
                levels.insert(id, (value, mute.as_bool()));
            }
        }
        Ok(levels)
    }
}
