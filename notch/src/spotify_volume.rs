//! Spotify's internal volume, through its local accessibility range provider.
//! No web API, account tokens, synthetic keys, focus changes or mixer fallback.
use crate::{model::AudioUnavailable, volume::Range};
use std::time::{Duration, Instant};
use windows::Win32::{
    Foundation::*,
    System::{Com::*, Variant::VARIANT},
    UI::{Accessibility::*, WindowsAndMessaging::*},
};

pub fn is_spotify(source: &str) -> bool {
    let source = source.trim().to_ascii_lowercase();
    let name = source.rsplit(['\\', '/']).next().unwrap_or(&source);
    name == "spotify.exe"
        || name == "spotify"
        || (source.starts_with("spotifyab.spotifymusic_") && source.contains('!'))
}
fn volume_name(name: &str, id: &str) -> bool {
    let id = id.trim().to_ascii_lowercase();
    if ["volume", "volume-slider", "volume_slider", "volume-bar"].contains(&id.as_str()) {
        return true;
    }
    let name = name.trim().to_lowercase();
    [
        "volume",
        "volym",
        "volumen",
        "volum",
        "lautstärke",
        "lydstyrke",
        "äänenvoimakkuus",
        "głośność",
        "громкость",
        "ses düzeyi",
        "hlasitost",
        "音量",
        "음량",
    ]
    .iter()
    .any(|word| {
        name == *word
            || name.strip_prefix(word).is_some_and(|rest| {
                let number = rest
                    .trim_start_matches([' ', ':', '：'])
                    .trim_end_matches('%')
                    .trim();
                number
                    .parse::<f64>()
                    .is_ok_and(|n| n.is_finite() && (0.0..=100.0).contains(&n))
            })
    })
}
struct Slider {
    element: IUIAutomationElement,
    range: IUIAutomationRangeValuePattern,
}
fn write_slider(slider: &Slider, value: f32, allowed: impl Fn() -> bool) -> Result<f32, String> {
    let range = slider
        .read()
        .map_err(|_| "Spotify disabled its volume control.".to_string())?;
    let target = range.target(value)?;
    if !allowed() {
        return Err("Local playback stopped. Check the playing device.".into());
    }
    unsafe { slider.range.SetValue(target) }
        .map_err(|_| "Spotify didn't accept the volume change.".to_string())?;
    for _ in 0..12 {
        let actual = slider
            .read()
            .map_err(|_| "Spotify's volume control became unavailable.".to_string())?
            .normalized()
            .ok_or("Spotify's volume range is invalid.")?;
        if (actual - value.clamp(0.0, 1.0)).abs() <= 0.011 {
            return Ok(actual);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Err("Spotify didn't confirm the volume change.".into())
}
impl Slider {
    fn read(&self) -> Result<Range, AudioUnavailable> {
        unsafe {
            let enabled = self
                .element
                .CurrentIsEnabled()
                .map_err(|_| AudioUnavailable::SpotifyControlMissing)?
                .as_bool();
            let read_only = self
                .range
                .CurrentIsReadOnly()
                .map_err(|_| AudioUnavailable::SpotifyControlMissing)?
                .as_bool();
            let result = Range {
                min: self
                    .range
                    .CurrentMinimum()
                    .map_err(|_| AudioUnavailable::SpotifyControlMissing)?,
                max: self
                    .range
                    .CurrentMaximum()
                    .map_err(|_| AudioUnavailable::SpotifyControlMissing)?,
                value: self
                    .range
                    .CurrentValue()
                    .map_err(|_| AudioUnavailable::SpotifyControlMissing)?,
                writable: enabled && !read_only,
            };
            if !result.writable {
                return Err(AudioUnavailable::SpotifyDisabled);
            }
            if result.normalized().is_none() {
                return Err(AudioUnavailable::SpotifyControlMissing);
            }
            Ok(result)
        }
    }
}
pub struct Spotify {
    automation: Option<IUIAutomation2>,
    slider: Option<Slider>,
    searched: Option<Instant>,
    last_nonzero: f32,
}
impl Spotify {
    pub fn new() -> Self {
        Self {
            automation: None,
            slider: None,
            searched: None,
            last_nonzero: 0.5,
        }
    }
    pub fn invalidate(&mut self) {
        self.slider = None;
        self.searched = None;
    }
    fn discover(&mut self, source: &str) -> Result<(), AudioUnavailable> {
        if self.slider.is_some() {
            return Ok(());
        }
        if self
            .searched
            .is_some_and(|at| at.elapsed() < Duration::from_secs(2))
        {
            return Err(AudioUnavailable::SpotifyControlMissing);
        }
        self.searched = Some(Instant::now());
        unsafe {
            if self.automation.is_none() {
                let automation: IUIAutomation2 =
                    CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)
                        .map_err(|_| AudioUnavailable::SpotifyControlMissing)?;
                // Provider calls run on the media MTA worker, never the UI thread.
                automation
                    .SetAutoSetFocus(false)
                    .map_err(|_| AudioUnavailable::SpotifyControlMissing)?;
                automation
                    .SetConnectionTimeout(250)
                    .map_err(|_| AudioUnavailable::SpotifyControlMissing)?;
                automation
                    .SetTransactionTimeout(250)
                    .map_err(|_| AudioUnavailable::SpotifyControlMissing)?;
                self.automation = Some(automation);
            }
            let automation = self.automation.as_ref().unwrap();
            let condition = automation
                .CreatePropertyCondition(
                    UIA_ControlTypePropertyId,
                    &VARIANT::from(UIA_SliderControlTypeId.0),
                )
                .map_err(|_| AudioUnavailable::SpotifyControlMissing)?;
            let mut found = None;
            for window in spotify_windows(source).into_iter().take(4) {
                let Ok(root) = automation.ElementFromHandle(window) else {
                    continue;
                };
                let Ok(sliders) = root.FindAll(TreeScope_Descendants, &condition) else {
                    continue;
                };
                let Ok(count) = sliders.Length() else {
                    continue;
                };
                for n in 0..count.min(24) {
                    let Ok(element) = sliders.GetElement(n) else {
                        continue;
                    };
                    let name = element
                        .CurrentName()
                        .map(|s| s.to_string())
                        .unwrap_or_default();
                    let id = element
                        .CurrentAutomationId()
                        .map(|s| s.to_string())
                        .unwrap_or_default();
                    if !volume_name(&name, &id) {
                        continue;
                    }
                    let Ok(range) = element.GetCurrentPatternAs::<IUIAutomationRangeValuePattern>(
                        UIA_RangeValuePatternId,
                    ) else {
                        continue;
                    };
                    // Ambiguous controls are never resolved by selecting the first slider.
                    if found.is_some() {
                        return Err(AudioUnavailable::SpotifyControlMissing);
                    }
                    found = Some(Slider { element, range });
                }
            }
            self.slider = found;
        }
        self.slider
            .as_ref()
            .map(|_| ())
            .ok_or(AudioUnavailable::SpotifyControlMissing)
    }
    pub fn read(&mut self, source: &str) -> Result<f32, AudioUnavailable> {
        self.discover(source)?;
        let result = self.slider.as_ref().unwrap().read();
        match result {
            Ok(range) => {
                let value = range
                    .normalized()
                    .ok_or(AudioUnavailable::SpotifyControlMissing)?;
                if value > 0.0001 {
                    self.last_nonzero = value;
                }
                Ok(value)
            }
            Err(error) => {
                if error != AudioUnavailable::SpotifyDisabled
                    || self
                        .searched
                        .is_some_and(|at| at.elapsed() >= Duration::from_secs(2))
                {
                    self.slider = None;
                }
                Err(error)
            }
        }
    }
    pub fn set(
        &mut self,
        source: &str,
        value: f32,
        allowed: impl Fn() -> bool,
    ) -> Result<(), String> {
        self.read(source)
            .map_err(|_| "Spotify's volume control is unavailable or disabled.".to_string())?;
        let slider = self
            .slider
            .as_ref()
            .ok_or("Spotify's volume control is unavailable.")?;
        let actual = write_slider(slider, value, allowed)?;
        if actual > 0.0001 {
            self.last_nonzero = actual;
        }
        Ok(())
    }
    pub fn toggle_mute(&mut self, source: &str, allowed: impl Fn() -> bool) -> Result<(), String> {
        let current = self
            .read(source)
            .map_err(|_| "Spotify's volume control is unavailable.".to_string())?;
        let target = if current > 0.0001 {
            0.0
        } else {
            self.last_nonzero
        };
        self.set(source, target, allowed)
    }
}
fn spotify_windows(source: &str) -> Vec<HWND> {
    unsafe extern "system" fn collect(hwnd: HWND, data: LPARAM) -> windows::core::BOOL {
        let windows = unsafe { &mut *(data.0 as *mut Vec<HWND>) };
        if windows.len() < 256 && unsafe { IsWindowVisible(hwnd) }.as_bool() {
            windows.push(hwnd);
        }
        windows::core::BOOL(1)
    }
    let mut windows = Vec::new();
    unsafe {
        let _ = EnumWindows(
            Some(collect),
            LPARAM(&mut windows as *mut Vec<HWND> as isize),
        );
    }
    windows
        .into_iter()
        .filter(|hwnd| {
            let mut pid = 0;
            unsafe {
                GetWindowThreadProcessId(*hwnd, Some(&mut pid));
            }
            crate::app_audio::process_identity(pid).is_some_and(|(exe, app)| {
                exe.rsplit(['\\', '/'])
                    .next()
                    .is_some_and(|name| name.eq_ignore_ascii_case("Spotify.exe"))
                    && crate::audio_match::matches_source(source, &exe, &app)
            })
        })
        .collect()
}

/// A hidden, app-owned trackbar exercises the exact native range read/write path.
/// It isn't a media control and cannot change Spotify, audio endpoints or focus.
pub fn self_test() -> Result<serde_json::Value, String> {
    use windows::{
        Win32::{
            System::Threading::GetCurrentThreadId,
            UI::{Controls::*, Input::KeyboardAndMouse::EnableWindow},
        },
        core::w,
    };
    let (ready, rx) = std::sync::mpsc::channel();
    let thread = std::thread::spawn(move || unsafe {
        let result = (|| -> Result<(HWND, HWND), String> {
            let controls = INITCOMMONCONTROLSEX {
                dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: ICC_BAR_CLASSES,
            };
            InitCommonControlsEx(&controls)
                .ok()
                .map_err(|e| e.to_string())?;
            let parent = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!("Notch volume fixture"),
                WS_POPUP,
                -32000,
                -32000,
                220,
                80,
                None,
                None,
                None,
                None,
            )
            .map_err(|e| e.to_string())?;
            let child = match CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("msctls_trackbar32"),
                w!("Volume"),
                WS_CHILD | WS_VISIBLE,
                0,
                0,
                200,
                30,
                Some(parent),
                None,
                None,
                None,
            ) {
                Ok(child) => child,
                Err(error) => {
                    let _ = DestroyWindow(parent);
                    return Err(error.to_string());
                }
            };
            SendMessageW(child, TBM_SETRANGEMIN, Some(WPARAM(0)), Some(LPARAM(0)));
            SendMessageW(child, TBM_SETRANGEMAX, Some(WPARAM(0)), Some(LPARAM(100)));
            SendMessageW(child, TBM_SETPOS, Some(WPARAM(0)), Some(LPARAM(26)));
            Ok((parent, child))
        })();
        match result {
            Ok((parent, child)) => {
                if ready
                    .send(Ok((child.0 as usize, GetCurrentThreadId())))
                    .is_ok()
                {
                    let mut msg = MSG::default();
                    while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
                let _ = DestroyWindow(parent);
            }
            Err(error) => {
                let _ = ready.send(Err(error));
            }
        }
    });
    let (handle, thread_id) = rx
        .recv_timeout(Duration::from_secs(3))
        .map_err(|_| "Native fixture couldn't start.".to_string())??;
    let result = (|| unsafe {
        let initialized = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        let check = (|| -> Result<serde_json::Value, String> {
            let automation: IUIAutomation2 =
                CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)
                    .map_err(|e| e.to_string())?;
            automation
                .SetAutoSetFocus(false)
                .map_err(|e| e.to_string())?;
            automation
                .SetConnectionTimeout(250)
                .map_err(|e| e.to_string())?;
            automation
                .SetTransactionTimeout(250)
                .map_err(|e| e.to_string())?;
            let hwnd = HWND(handle as *mut std::ffi::c_void);
            let element = automation
                .ElementFromHandle(hwnd)
                .map_err(|e| e.to_string())?;
            let range = element
                .GetCurrentPatternAs::<IUIAutomationRangeValuePattern>(UIA_RangeValuePatternId)
                .map_err(|e| e.to_string())?;
            let slider = Slider { element, range };
            let initial = slider
                .read()
                .map_err(|e| format!("Fixture range unavailable: {e:?}"))?
                .normalized()
                .ok_or("Invalid fixture range")?;
            if (initial - 0.26).abs() > 0.001 {
                return Err("Initial native range didn't match 26%.".into());
            }
            let changed = write_slider(&slider, 0.52, || true)?;
            if (changed - 0.52).abs() > 0.001 {
                return Err("Native range didn't confirm 52%.".into());
            }
            if write_slider(&slider, 0.8, || false).is_ok() {
                return Err("A revoked local-playback capability accepted input.".into());
            }
            if (slider.range.CurrentValue().map_err(|e| e.to_string())? - 52.0).abs() > 0.001 {
                return Err("The revoked capability changed volume.".into());
            }
            let _ = EnableWindow(hwnd, false);
            if write_slider(&slider, 0.8, || true).is_ok() {
                return Err("A disabled native control accepted input.".into());
            }
            let raw = slider.range.CurrentValue().map_err(|e| e.to_string())?;
            if (raw - 52.0).abs() > 0.001 {
                return Err("The disabled native control's value changed.".into());
            }
            Ok(
                serde_json::json!({"passed":true,"initial_percent":26,"confirmed_percent":52,"disabled_write_blocked":true,"playback_revocation_blocked":true,"focus_changed":false,"real_audio_changed":false,"provider":"hidden app-owned Win32 trackbar"}),
            )
        })();
        if initialized {
            CoUninitialize();
        }
        check
    })();
    unsafe {
        let _ = PostThreadMessageW(thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
    }
    let _ = thread.join();
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn volume_identification_never_selects_seek_or_unrelated_sources() {
        assert!(volume_name("Volym", ""));
        assert!(volume_name("Volume: 26%", ""));
        assert!(volume_name("", "volume-slider"));
        assert!(!volume_name("Playback position", ""));
        assert!(!volume_name("Episode volume analysis", ""));
        assert!(!volume_name("Volume of chapter", "playback-position"));
        assert!(is_spotify("Spotify.exe"));
        assert!(is_spotify("SpotifyAB.SpotifyMusic_abc!Spotify"));
        assert!(!is_spotify("NotSpotify.exe"));
        assert!(!is_spotify("my.spotify.client"));
    }
}
