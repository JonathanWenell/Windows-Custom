use crate::keep_awake::{Hold, Mode, Windows};
use windows::Win32::{Foundation::*, System::RemoteDesktop::*, UI::WindowsAndMessaging::*};

/// Shared guard for explicit user actions. Previews never dispatch native power commands.
#[derive(Default)]
pub struct SleepControl {
    pending: bool,
    last_request: Option<f64>,
}
impl SleepControl {
    pub fn available(&self, now: f64) -> bool {
        !self.pending && self.last_request.is_none_or(|last| now - last >= 2.0)
    }
    pub fn pending(&self) -> bool {
        self.pending
    }
    pub fn request(&mut self, now: f64, preview: bool) -> bool {
        if preview || !self.available(now) {
            return false;
        }
        self.pending = true;
        self.last_request = Some(now);
        true
    }
    pub fn finish(&mut self) {
        self.pending = false;
    }
    pub fn dispatch(
        &mut self,
        now: f64,
        preview: bool,
        send: impl FnOnce() -> Result<(), String>,
    ) -> Result<bool, String> {
        if !self.request(now, preview) {
            return Ok(false);
        }
        if let Err(error) = send() {
            self.finish();
            return Err(error);
        }
        Ok(true)
    }
}

pub trait Backend {
    fn mode(&mut self, mode: Mode) -> Result<(), String>;
    fn lock(&mut self) -> Result<(), String>;
    fn locked(&mut self) -> Result<bool, String>;
    fn display_off(&mut self) -> Result<(), String>;
    fn pause(&mut self, millis: u64);
}
pub struct Native {
    hold: Hold<Windows>,
}
impl Native {
    pub fn new() -> Self {
        Self {
            hold: Hold::new(Windows),
        }
    }
}
impl Backend for Native {
    fn mode(&mut self, mode: Mode) -> Result<(), String> {
        self.hold.set_mode(mode)
    }
    fn lock(&mut self) -> Result<(), String> {
        lock_pc()
    }
    fn locked(&mut self) -> Result<bool, String> {
        session_locked()
    }
    fn pause(&mut self, millis: u64) {
        std::thread::sleep(std::time::Duration::from_millis(millis));
    }
    fn display_off(&mut self) -> Result<(), String> {
        // Target the Windows desktop rather than broadcasting to every app, which
        // would multiply the timeout by the number of unresponsive windows.
        unsafe {
            SetLastError(ERROR_SUCCESS);
            let result = SendMessageTimeoutW(
                GetDesktopWindow(),
                WM_SYSCOMMAND,
                WPARAM(SC_MONITORPOWER as usize),
                LPARAM(2),
                SMTO_ABORTIFHUNG | SMTO_BLOCK,
                1500,
                None,
            );
            if result.0 != 0 {
                Ok(())
            } else {
                let error = GetLastError();
                Err(format!(
                    "Windows didn't accept the screen-off request (error {}). Your session remains locked.",
                    error.0
                ))
            }
        }
    }
}

/// Owns both kinds of temporary hold on the power worker. Dark mode requires only
/// the system: it must never leave ES_DISPLAY_REQUIRED set. Unlock restores the
/// user's previous Keep awake choice. No policy edits or simulated input.
pub struct Controller<B: Backend> {
    backend: B,
    preferred_awake: bool,
    dark: bool,
    acknowledged_mode: Mode,
}
impl<B: Backend> Controller<B> {
    pub fn new(backend: B) -> Self {
        Self {
            backend,
            preferred_awake: false,
            dark: false,
            acknowledged_mode: Mode::Off,
        }
    }
    pub fn awake(&self) -> bool {
        self.acknowledged_mode == Mode::Display
    }
    fn apply_mode(&mut self, mode: Mode) -> Result<(), String> {
        self.backend.mode(mode)?;
        self.acknowledged_mode = mode;
        Ok(())
    }
    fn preferred_mode(&self) -> Mode {
        if self.preferred_awake {
            Mode::Display
        } else {
            Mode::Off
        }
    }
    pub fn set_awake(&mut self, enabled: bool) -> Result<bool, String> {
        self.apply_mode(if enabled { Mode::Display } else { Mode::Off })?;
        self.preferred_awake = enabled;
        self.dark = false;
        Ok(enabled)
    }
    pub fn lock_and_dark(&mut self) -> Result<(), String> {
        if self.dark {
            return Ok(());
        }
        self.apply_mode(Mode::System)?;
        let result = (|| {
            self.backend.lock()?;
            let mut confirmed = false;
            for _ in 0..30 {
                if self.backend.locked()? {
                    confirmed = true;
                    break;
                }
                self.backend.pause(100);
            }
            if !confirmed {
                return Err(
                    "Windows hasn't confirmed the lock screen. The display was left on.".into(),
                );
            }
            // Let the lock-screen transition settle before the display request.
            self.backend.pause(250);
            self.backend.display_off()
        })();
        match result {
            Ok(()) => {
                self.dark = true;
                Ok(())
            }
            Err(error) => {
                if let Err(restore) = self.apply_mode(self.preferred_mode()) {
                    return Err(format!("{error} Couldn't restore Keep awake: {restore}"));
                }
                Err(error)
            }
        }
    }
    pub fn poll_unlock(&mut self) -> Option<Result<bool, String>> {
        if !self.dark || self.backend.locked().ok() != Some(false) {
            return None;
        }
        if let Err(error) = self.apply_mode(self.preferred_mode()) {
            return Some(Err(error));
        }
        self.dark = false;
        Some(Ok(self.awake()))
    }
}
impl<B: Backend> Drop for Controller<B> {
    fn drop(&mut self) {
        let _ = self.backend.mode(Mode::Off);
    }
}

pub fn lock_pc() -> Result<(), String> {
    unsafe {
        windows::Win32::System::Shutdown::LockWorkStation()
            .map_err(|error| format!("Windows couldn't request the lock screen: {error}"))
    }
}
fn session_locked() -> Result<bool, String> {
    unsafe {
        let mut buffer = windows::core::PWSTR::null();
        let mut bytes = 0;
        WTSQuerySessionInformationW(
            None,
            WTS_CURRENT_SESSION,
            WTSSessionInfoEx,
            &mut buffer,
            &mut bytes,
        )
        .map_err(|error| format!("Couldn't confirm the Windows lock state: {error}"))?;
        let result = if buffer.is_null() || (bytes as usize) < std::mem::size_of::<WTSINFOEXW>() {
            Err("Windows returned an incomplete lock state.".into())
        } else {
            let info = &*buffer.0.cast::<WTSINFOEXW>();
            if info.Level != 1 {
                Err("Windows returned an unknown lock-state format.".into())
            } else {
                match info.Data.WTSInfoExLevel1.SessionFlags {
                    0 => Ok(true),
                    1 => Ok(false),
                    _ => Err("The Windows lock state isn't available.".into()),
                }
            }
        };
        if !buffer.is_null() {
            WTSFreeMemory(buffer.0.cast());
        }
        result
    }
}
/// Read-only native diagnostic. Does not lock, blank, suspend or log off the PC.
pub fn self_test() -> Result<serde_json::Value, String> {
    let state = session_locked();
    Ok(
        serde_json::json!({"passed":state.is_ok(),"session_query_accepted":state.is_ok(),"locked":state.as_ref().ok(),"query_error":state.err(),"lock_invoked":false,"display_off_invoked":false,"suspend_api_present":false,"pc_suspended":false}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        collections::VecDeque,
        sync::{Arc, Mutex},
    };
    pub struct Mock {
        pub trace: Arc<Mutex<Vec<String>>>,
        pub states: VecDeque<Result<bool, String>>,
        pub fail: Option<&'static str>,
    }
    impl Mock {
        pub fn new() -> Self {
            Self {
                trace: Default::default(),
                states: VecDeque::from([Ok(true)]),
                fail: None,
            }
        }
        fn call(&self, name: &str) -> Result<(), String> {
            self.trace.lock().unwrap().push(name.into());
            if self.fail == Some(name)
                || (self.fail == Some("lock-and-restore") && matches!(name, "lock" | "Display"))
            {
                Err(format!("Denied: {name}"))
            } else {
                Ok(())
            }
        }
    }
    impl Backend for Mock {
        fn mode(&mut self, mode: Mode) -> Result<(), String> {
            self.call(&format!("{mode:?}"))
        }
        fn lock(&mut self) -> Result<(), String> {
            self.call("lock")
        }
        fn locked(&mut self) -> Result<bool, String> {
            self.call("query")?;
            self.states.pop_front().unwrap_or(Ok(false))
        }
        fn display_off(&mut self) -> Result<(), String> {
            self.call("display-off")
        }
        fn pause(&mut self, _: u64) {}
    }
    #[test]
    fn locks_before_display_off_and_restores_previous_hold_only_after_unlock() {
        for previous in [false, true] {
            let mut mock = Mock::new();
            mock.states = VecDeque::from([Ok(false), Ok(true), Ok(true), Ok(false)]);
            let trace = mock.trace.clone();
            let mut control = Controller::new(mock);
            control.set_awake(previous).unwrap();
            control.lock_and_dark().unwrap();
            assert!(!control.awake());
            assert!(control.poll_unlock().is_none());
            assert_eq!(control.poll_unlock().unwrap().unwrap(), previous);
            drop(control);
            let original = if previous { "Display" } else { "Off" };
            assert_eq!(
                *trace.lock().unwrap(),
                [
                    original,
                    "System",
                    "lock",
                    "query",
                    "query",
                    "display-off",
                    "query",
                    "query",
                    original,
                    "Off"
                ]
            );
        }
    }
    #[test]
    fn failures_never_blank_an_unconfirmed_session_and_restore_the_hold() {
        for failure in ["System", "lock", "query", "display-off", "timeout"] {
            let mut mock = Mock::new();
            mock.fail = if failure == "timeout" {
                None
            } else {
                Some(failure)
            };
            if failure == "timeout" {
                mock.states.clear();
            }
            let trace = mock.trace.clone();
            let mut control = Controller::new(mock);
            control.set_awake(true).unwrap();
            assert!(control.lock_and_dark().is_err());
            assert!(control.awake());
            let calls = trace.lock().unwrap();
            if failure != "display-off" {
                assert!(!calls.iter().any(|call| call == "display-off"));
            }
            if failure != "System" {
                assert_eq!(calls.last().unwrap(), "Display");
            }
        }
    }
    #[test]
    fn unknown_unlock_state_keeps_system_hold_until_confirmation_or_exit() {
        let mut mock = Mock::new();
        mock.states = VecDeque::from([Ok(true), Err("Unknown".into()), Ok(true)]);
        let trace = mock.trace.clone();
        let mut control = Controller::new(mock);
        control.lock_and_dark().unwrap();
        assert!(control.poll_unlock().is_none());
        assert!(control.poll_unlock().is_none());
        drop(control);
        assert_eq!(trace.lock().unwrap().last().unwrap(), "Off");
    }
    #[test]
    fn a_failed_restore_does_not_claim_the_display_hold_is_still_on() {
        let mut control = Controller::new(Mock::new());
        control.set_awake(true).unwrap();
        control.backend.fail = Some("lock-and-restore");
        let error = control.lock_and_dark().unwrap_err();
        assert!(error.contains("Couldn't restore"));
        assert!(!control.awake());
        assert_eq!(control.acknowledged_mode, Mode::System);
    }
    #[test]
    fn previews_duplicates_and_broken_channels_cannot_send_or_stick_actions() {
        let mut control = SleepControl::default();
        assert!(
            !control
                .dispatch(0.0, true, || panic!("Preview sent a native command"))
                .unwrap()
        );
        assert!(
            control
                .dispatch(1.0, false, || Err("Stopped".into()))
                .is_err()
        );
        assert!(!control.pending());
        assert!(control.dispatch(4.0, false, || Ok(())).unwrap());
        assert!(
            !control
                .dispatch(20.0, false, || panic!("Duplicate"))
                .unwrap()
        );
        control.finish();
        assert!(control.available(20.0));
    }
}
