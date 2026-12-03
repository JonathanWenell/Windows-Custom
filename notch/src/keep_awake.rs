//! A temporary, thread-owned idle-sleep/display hold. No input simulation,
//! persistent power-policy edits, away mode or startup restoration.
use windows::Win32::{Foundation::*, System::Power::*};

pub trait Backend {
    fn apply(&mut self, mode: Mode) -> Result<(), String>;
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Off,
    System,
    Display,
}
pub struct Windows;
impl Backend for Windows {
    fn apply(&mut self, mode: Mode) -> Result<(), String> {
        let flags = match mode {
            Mode::Display => ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED,
            Mode::System => ES_CONTINUOUS | ES_SYSTEM_REQUIRED,
            Mode::Off => ES_CONTINUOUS,
        };
        unsafe {
            SetLastError(ERROR_SUCCESS);
            let previous = SetThreadExecutionState(flags);
            if previous.0 != 0 {
                return Ok(());
            }
            let code = GetLastError();
            if code == ERROR_SUCCESS {
                return Err("Windows didn't accept the Keep awake change.".into());
            }
            let error = windows::core::Error::from_hresult(code.to_hresult());
            Err(format!("Couldn't change Keep awake: {error}"))
        }
    }
}

/// Must be created, used and dropped on the power worker. The non-Send marker
/// prevents moving a live thread-affine execution requirement to another thread.
pub struct Hold<B: Backend> {
    backend: B,
    mode: Mode,
    _thread: std::marker::PhantomData<std::rc::Rc<()>>,
}
impl<B: Backend> Hold<B> {
    pub fn new(backend: B) -> Self {
        Self {
            backend,
            mode: Mode::Off,
            _thread: Default::default(),
        }
    }
    pub fn active(&self) -> bool {
        self.mode == Mode::Display
    }
    pub fn set(&mut self, enabled: bool) -> Result<bool, String> {
        self.set_mode(if enabled { Mode::Display } else { Mode::Off })?;
        Ok(self.active())
    }
    pub fn set_mode(&mut self, mode: Mode) -> Result<(), String> {
        if self.mode != mode {
            self.backend.apply(mode)?;
            self.mode = mode;
        }
        Ok(())
    }
}
impl<B: Backend> Drop for Hold<B> {
    fn drop(&mut self) {
        if self.mode != Mode::Off {
            let _ = self.backend.apply(Mode::Off);
            self.mode = Mode::Off;
        }
        // Windows also releases the requirement when this owner thread exits.
    }
}

/// Briefly exercises only this diagnostic thread's hold and clears it before
/// returning. It never requests sleep, locks the PC or changes a power plan.
pub fn self_test() -> Result<serde_json::Value, String> {
    std::thread::spawn(|| {
        let mut hold=Hold::new(Windows);
        if hold.active() {return Err("Keep awake didn't start off.".into());}
        if !hold.set(true)? || !hold.set(true)? {return Err("Keep awake wasn't enabled.".into());}
        hold.set_mode(Mode::System)?;
        let system_previous=unsafe {SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED)};
        if system_previous.0 & ES_SYSTEM_REQUIRED.0 == 0 || system_previous.0 & ES_DISPLAY_REQUIRED.0 != 0 {
            return Err("The dark-screen hold didn't release the display requirement.".into());
        }
        if hold.set(false)? || hold.active() {return Err("Keep awake wasn't released.".into());}
        drop(hold);
        let mut dropped=Hold::new(Windows);
        dropped.set(true)?;
        drop(dropped);
        let previous=unsafe {SetThreadExecutionState(ES_CONTINUOUS)};
        if previous.0==0 || previous.0&(ES_SYSTEM_REQUIRED.0|ES_DISPLAY_REQUIRED.0)!=0 {return Err("Drop didn't release the native Keep awake requirement.".into());}
        Ok(serde_json::json!({"passed":true,"native_enable_accepted":true,"native_disable_accepted":true,"system_only_hold_verified":true,"display_requirement_cleared":true,"starts_off":true,"hold_released":true,"drop_release_verified":true,"owner_thread_exited":true,"sleep_invoked":false,"power_plan_changed":false}))
    }).join().map_err(|_|"The Keep awake diagnostic stopped unexpectedly.".to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, rc::Rc};
    struct Mock {
        calls: Rc<RefCell<Vec<Mode>>>,
        fail: Rc<RefCell<Option<Mode>>>,
    }
    impl Backend for Mock {
        fn apply(&mut self, mode: Mode) -> Result<(), String> {
            self.calls.borrow_mut().push(mode);
            if *self.fail.borrow() == Some(mode) {
                Err("Denied".into())
            } else {
                Ok(())
            }
        }
    }
    #[test]
    fn default_off_idempotence_and_drop_release() {
        let calls = Rc::new(RefCell::new(Vec::new()));
        let fail = Rc::new(RefCell::new(None));
        {
            let mut hold = Hold::new(Mock {
                calls: calls.clone(),
                fail: fail.clone(),
            });
            assert!(!hold.active());
            assert!(!hold.set(false).unwrap());
            assert!(calls.borrow().is_empty());
            assert!(hold.set(true).unwrap());
            assert!(hold.set(true).unwrap());
        }
        assert_eq!(*calls.borrow(), [Mode::Display, Mode::Off]);
    }
    #[test]
    fn failed_changes_preserve_the_last_acknowledged_state() {
        let calls = Rc::new(RefCell::new(Vec::new()));
        let fail = Rc::new(RefCell::new(Some(Mode::Display)));
        let mut hold = Hold::new(Mock {
            calls: calls.clone(),
            fail: fail.clone(),
        });
        assert!(hold.set(true).is_err());
        assert!(!hold.active());
        *fail.borrow_mut() = None;
        assert!(hold.set(true).unwrap());
        *fail.borrow_mut() = Some(Mode::Off);
        assert!(hold.set(false).is_err());
        assert!(hold.active());
        *fail.borrow_mut() = None;
        drop(hold);
        assert_eq!(
            *calls.borrow(),
            [Mode::Display, Mode::Display, Mode::Off, Mode::Off]
        );
    }
}
