use serde::{Deserialize, Serialize};
use std::sync::mpsc::{self, Receiver, Sender};
use windows::Win32::{
    Foundation::{LPARAM, WPARAM},
    System::Threading::GetCurrentThreadId,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Binding {
    pub modifiers: u32,
    pub key: u32,
}
pub const RECOVERY: Binding = Binding {
    modifiers: 3,
    key: 0x4e,
};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Show,
    Search,
    Clipboard,
    Timer,
    Capture,
}
impl Action {
    pub const ALL: [Self; 5] = [
        Self::Show,
        Self::Search,
        Self::Clipboard,
        Self::Timer,
        Self::Capture,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Show => "Reveal notch",
            Self::Search => "Search apps & files",
            Self::Clipboard => "Open clipboard",
            Self::Timer => "Open focus timer",
            Self::Capture => "Save screenshot",
        }
    }
    pub fn command(self) -> u8 {
        match self {
            Self::Show => 1,
            Self::Search => 2,
            Self::Clipboard => 6,
            Self::Timer => 7,
            Self::Capture => 4,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shortcuts(pub [Option<Binding>; 5]);
impl Default for Shortcuts {
    fn default() -> Self {
        Self([
            Some(RECOVERY),
            Some(Binding {
                modifiers: 3,
                key: 0x20,
            }),
            None,
            None,
            None,
        ])
    }
}
impl Shortcuts {
    pub fn validate(self) -> Result<(), String> {
        for (i, binding) in self.0.iter().enumerate() {
            let Some(b) = binding else { continue };
            if b.modifiers & !7 != 0 || b.modifiers & 3 == 0 {
                return Err("Include Ctrl or Alt. Windows key combinations are reserved.".into());
            }
            if !(b.key == 0x20
                || (0x30..=0x39).contains(&b.key)
                || (0x41..=0x5a).contains(&b.key)
                || (0x70..=0x7a).contains(&b.key))
            {
                return Err("Use a letter, number, Space or F1–F11.".into());
            }
            if b.modifiers == 1 && b.key == 0x73 {
                return Err("Alt+F4 is reserved for closing windows.".into());
            }
            if *b == RECOVERY && i != 0 {
                return Err("Ctrl+Alt+N is reserved for recovery.".into());
            }
            if self.0[..i].contains(&Some(*b)) {
                return Err("That shortcut is already assigned here.".into());
            }
        }
        Ok(())
    }
}
impl Binding {
    pub fn label(self) -> String {
        let mut parts = Vec::new();
        if self.modifiers & 2 != 0 {
            parts.push("Ctrl".into());
        }
        if self.modifiers & 1 != 0 {
            parts.push("Alt".into());
        }
        if self.modifiers & 4 != 0 {
            parts.push("Shift".into());
        }
        parts.push(match self.key {
            0x20 => "Space".into(),
            0x70..=0x7a => format!("F{}", self.key - 0x6f),
            k => char::from_u32(k).unwrap_or('?').to_string(),
        });
        parts.join(" + ")
    }
    pub fn from_key(key: egui::Key, m: egui::Modifiers) -> Option<Self> {
        if m.mac_cmd {
            return None;
        }
        let name = format!("{key:?}");
        let key = if name.len() == 1 && name.as_bytes()[0].is_ascii_uppercase() {
            name.as_bytes()[0] as u32
        } else if let Some(n) = name.strip_prefix("Num").filter(|s| s.len() == 1) {
            n.parse::<u32>().ok()? + 0x30
        } else if let Some(n) = name.strip_prefix('F') {
            let n = n.parse::<u32>().ok()?;
            if !(1..=11).contains(&n) {
                return None;
            }
            n + 0x6f
        } else if key == egui::Key::Space {
            0x20
        } else {
            return None;
        };
        Some(Self {
            modifiers: u32::from(m.alt) | (u32::from(m.ctrl) << 1) | (u32::from(m.shift) << 2),
            key,
        })
    }
    pub fn held(self) -> bool {
        unsafe {
            [self.key as i32, 0x10, 0x11, 0x12, 0x5b, 0x5c]
                .iter()
                .any(|key| GetAsyncKeyState(*key) < 0)
        }
    }
}

trait Backend {
    fn register(&mut self, id: i32, binding: Binding) -> Result<(), String>;
    fn unregister(&mut self, id: i32);
}
struct Native;
impl Backend for Native {
    fn register(&mut self, id: i32, b: Binding) -> Result<(), String> {
        unsafe {
            RegisterHotKey(
                None,
                id,
                HOT_KEY_MODIFIERS(b.modifiers | MOD_NOREPEAT.0),
                b.key,
            )
        }
        .map_err(|_| format!("{} is unavailable or used by another app.", b.label()))
    }
    fn unregister(&mut self, id: i32) {
        unsafe {
            let _ = UnregisterHotKey(None, id);
        }
    }
}
// ID 100 remains registered throughout every transaction, including rollbacks.
fn install(backend: &mut impl Backend, config: Shortcuts) -> Result<(), String> {
    for (i, b) in config.0.iter().enumerate() {
        if let Some(b) = b.filter(|b| *b != RECOVERY) {
            backend.register(101 + i as i32, b)?;
        }
    }
    Ok(())
}
fn clear(backend: &mut impl Backend) {
    for id in 101..=105 {
        backend.unregister(id);
    }
}
fn apply(backend: &mut impl Backend, old: Shortcuts, new: Shortcuts) -> Result<(), String> {
    new.validate()?;
    clear(backend);
    if let Err(error) = install(backend, new) {
        clear(backend);
        return match install(backend, old) {
            Ok(()) => Err(error),
            Err(restore) => Err(format!(
                "{error} Previous shortcuts couldn't be restored: {restore} Use the tray or Ctrl+Alt+N."
            )),
        };
    }
    Ok(())
}
pub enum Event {
    Triggered(Action, Binding),
    Applied(Shortcuts, Result<(), String>),
    Error(String),
}
pub struct Controller {
    updates: Sender<Shortcuts>,
    pub events: Receiver<Event>,
    thread: u32,
}
const UPDATE: u32 = WM_APP + 91;
impl Controller {
    pub fn spawn(ctx: egui::Context, initial: Shortcuts) -> Option<Self> {
        let (updates, rx) = mpsc::channel();
        let (tx, events) = mpsc::channel();
        let (ready, started) = mpsc::channel();
        std::thread::Builder::new()
            .name("notch-shortcuts".into())
            .spawn(move || unsafe {
                let mut message = MSG::default();
                let _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);
                let thread = GetCurrentThreadId();
                let mut native = Native;
                let emit = |event| {
                    let _ = tx.send(event);
                    ctx.request_repaint();
                };
                if let Err(error) = native.register(100, RECOVERY) {
                    emit(Event::Error(format!(
                        "Recovery: {error} Use the tray menu."
                    )));
                }
                let mut current = Shortcuts([None; 5]);
                let result = apply(&mut native, current, initial);
                if result.is_ok() {
                    current = initial;
                }
                emit(Event::Applied(initial, result));
                let _ = ready.send(thread);
                while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                    if message.message == UPDATE {
                        let mut latest = None;
                        while let Ok(config) = rx.try_recv() {
                            latest = Some(config);
                        }
                        if let Some(config) = latest {
                            let result = apply(&mut native, current, config);
                            if result.is_ok() {
                                current = config;
                            }
                            emit(Event::Applied(config, result));
                        }
                    } else if message.message == WM_HOTKEY {
                        let id = message.wParam.0 as i32;
                        let binding = Binding {
                            modifiers: (message.lParam.0 as u32) & 15,
                            key: ((message.lParam.0 as u32) >> 16) & 0xffff,
                        };
                        if id == 100 && binding == RECOVERY {
                            emit(Event::Triggered(Action::Show, binding));
                        } else if (101..=105).contains(&id)
                            && current.0[(id - 101) as usize] == Some(binding)
                        {
                            emit(Event::Triggered(Action::ALL[(id - 101) as usize], binding));
                        }
                    }
                }
                clear(&mut native);
                native.unregister(100);
            })
            .ok()?;
        Some(Self {
            updates,
            events,
            thread: started.recv().ok()?,
        })
    }
    pub fn update(&self, config: Shortcuts) -> Result<(), String> {
        self.updates
            .send(config)
            .map_err(|_| "Shortcut helper stopped. Restart Notch.".to_string())?;
        unsafe { PostThreadMessageW(self.thread, UPDATE, WPARAM(0), LPARAM(0)) }
            .map_err(|_| "Couldn't update shortcuts. Try restarting Notch.".into())
    }
}
impl Drop for Controller {
    fn drop(&mut self) {
        unsafe {
            let _ = PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    #[derive(Default)]
    struct Mock {
        keys: BTreeMap<i32, Binding>,
        fail: Option<Binding>,
        removed: Vec<i32>,
    }
    impl Backend for Mock {
        fn register(&mut self, id: i32, b: Binding) -> Result<(), String> {
            if self.fail == Some(b) {
                return Err("Conflict".into());
            }
            self.keys.insert(id, b);
            Ok(())
        }
        fn unregister(&mut self, id: i32) {
            self.keys.remove(&id);
            self.removed.push(id);
        }
    }
    #[test]
    fn conflicts_roll_back_and_never_remove_recovery() {
        let old = Shortcuts::default();
        let mut new = old;
        let conflict = Binding {
            modifiers: 3,
            key: 0x43,
        };
        new.0[2] = Some(conflict);
        let mut backend = Mock::default();
        backend.register(100, RECOVERY).unwrap();
        install(&mut backend, old).unwrap();
        let before = backend.keys.clone();
        backend.fail = Some(conflict);
        assert!(apply(&mut backend, old, new).is_err());
        assert_eq!(backend.keys, before);
        assert!(!backend.removed.contains(&100));
        backend.fail = None;
        apply(&mut backend, old, new).unwrap();
        assert_eq!(backend.keys.get(&103), Some(&conflict));
    }
    #[test]
    fn invalid_shortcuts_do_not_touch_registrations() {
        let mut backend = Mock::default();
        let old = Shortcuts::default();
        let mut new = old;
        new.0[2] = Some(RECOVERY);
        assert!(apply(&mut backend, old, new).is_err());
        assert!(backend.removed.is_empty());
        new.0[2] = new.0[1];
        assert!(new.validate().is_err());
        for binding in [
            Binding {
                modifiers: 4,
                key: 0x41,
            },
            Binding {
                modifiers: 8,
                key: 0x41,
            },
            Binding {
                modifiers: 1,
                key: 0x73,
            },
            Binding {
                modifiers: 3,
                key: 0x7b,
            },
        ] {
            new = Shortcuts([None; 5]);
            new.0[0] = Some(binding);
            assert!(new.validate().is_err());
        }
    }
    #[test]
    fn key_recording_roundtrips_with_settings() {
        let b = Binding::from_key(
            egui::Key::Num3,
            egui::Modifiers {
                ctrl: true,
                alt: true,
                shift: true,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            b,
            Binding {
                modifiers: 7,
                key: 0x33
            }
        );
        assert_eq!(b.label(), "Ctrl + Alt + Shift + 3");
        assert!(Binding::from_key(egui::Key::F12, egui::Modifiers::CTRL).is_none());
        let config = Shortcuts([Some(b), None, None, None, None]);
        assert_eq!(
            serde_json::from_str::<Shortcuts>(&serde_json::to_string(&config).unwrap()).unwrap(),
            config
        );
    }
}
