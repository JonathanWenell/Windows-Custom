use std::path::Path;
use windows::{
    Win32::{Foundation::*, System::Registry::*},
    core::w,
};

const RUN: windows::core::PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const NAME: windows::core::PCWSTR = w!("NotchRustLocal");
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct State {
    pub enabled: bool,
    pub other_copy: bool,
}

fn command(path: &Path) -> Result<String, String> {
    let path = path
        .to_str()
        .ok_or("The startup path isn't valid Unicode.")?;
    if path.chars().any(|c| c == '"' || c.is_control()) {
        return Err("The startup path contains unsupported characters.".into());
    }
    let command = format!("\"{path}\"");
    if command.encode_utf16().count() > 260 {
        return Err("Move Notch to a shorter folder path to enable startup.".into());
    }
    Ok(command)
}
fn location() -> Result<(std::path::PathBuf, std::path::PathBuf, String), String> {
    let current = std::env::current_exe().map_err(|e| format!("Couldn't locate Notch: {e}"))?;
    let alias = current
        .parent()
        .ok_or("Couldn't locate the Notch folder.")?
        .join("Notch.exe");
    let expected = command(&alias)?;
    Ok((current, alias, expected))
}
trait Backend {
    fn read(&mut self) -> Result<Option<String>, String>;
    fn write(&mut self, value: Option<&str>) -> Result<(), String>;
}
fn state(backend: &mut impl Backend, expected: &str) -> Result<State, String> {
    let value = backend.read()?;
    Ok(State {
        enabled: value.as_deref() == Some(expected),
        other_copy: value.is_some() && value.as_deref() != Some(expected),
    })
}
fn apply(backend: &mut impl Backend, expected: &str, enabled: bool) -> Result<State, String> {
    if enabled {
        backend.write(Some(expected))?;
    } else if backend.read()?.as_deref() == Some(expected) {
        backend.write(None)?;
    }
    let actual = state(backend, expected)?;
    if actual.enabled != enabled {
        return Err("Windows didn't keep the startup change. Try again.".into());
    }
    Ok(actual)
}
struct Key(HKEY);
impl Drop for Key {
    fn drop(&mut self) {
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}
struct Native;
impl Native {
    fn open(access: REG_SAM_FLAGS, create: bool) -> Result<Option<Key>, String> {
        let mut key = HKEY::default();
        let result = unsafe {
            if create {
                RegCreateKeyExW(
                    HKEY_CURRENT_USER,
                    RUN,
                    None,
                    None,
                    REG_OPTION_NON_VOLATILE,
                    access,
                    None,
                    &mut key,
                    None,
                )
            } else {
                RegOpenKeyExW(HKEY_CURRENT_USER, RUN, None, access, &mut key)
            }
        };
        if result == ERROR_FILE_NOT_FOUND {
            return Ok(None);
        }
        result
            .ok()
            .map_err(|e| format!("Couldn't open your startup settings: {e}"))?;
        Ok(Some(Key(key)))
    }
}
impl Backend for Native {
    fn read(&mut self) -> Result<Option<String>, String> {
        let Some(key) = Self::open(KEY_QUERY_VALUE, false)? else {
            return Ok(None);
        };
        let mut kind = REG_VALUE_TYPE::default();
        let mut bytes = [0u8; 4096];
        let mut len = bytes.len() as u32;
        let result = unsafe {
            RegQueryValueExW(
                key.0,
                NAME,
                None,
                Some(&mut kind),
                Some(bytes.as_mut_ptr()),
                Some(&mut len),
            )
        };
        if result == ERROR_FILE_NOT_FOUND {
            return Ok(None);
        };
        result
            .ok()
            .map_err(|e| format!("Couldn't read the Notch startup entry: {e}"))?;
        if kind != REG_SZ || len % 2 != 0 || len as usize > bytes.len() {
            return Err("The Notch startup entry has an unexpected format.".into());
        }
        let mut utf16: Vec<_> = bytes[..len as usize]
            .chunks_exact(2)
            .map(|p| u16::from_le_bytes([p[0], p[1]]))
            .collect();
        while utf16.last() == Some(&0) {
            utf16.pop();
        }
        String::from_utf16(&utf16)
            .map(Some)
            .map_err(|_| "The Notch startup path couldn't be read.".into())
    }
    fn write(&mut self, value: Option<&str>) -> Result<(), String> {
        let Some(key) = Self::open(KEY_SET_VALUE, value.is_some())? else {
            return Ok(());
        };
        let result = unsafe {
            match value {
                Some(command) => {
                    let bytes: Vec<_> = command
                        .encode_utf16()
                        .chain(Some(0))
                        .flat_map(u16::to_le_bytes)
                        .collect();
                    RegSetValueExW(key.0, NAME, None, REG_SZ, Some(&bytes))
                }
                None => RegDeleteValueW(key.0, NAME),
            }
        };
        if result == ERROR_FILE_NOT_FOUND && value.is_none() {
            return Ok(());
        }
        result
            .ok()
            .map_err(|e| format!("Couldn't change startup for your Windows user: {e}"))
    }
}
pub fn read() -> Result<State, String> {
    let (_, _, expected) = location()?;
    state(&mut Native, &expected)
}
pub fn set_enabled(enabled: bool) -> Result<State, String> {
    let (current, alias, expected) = location()?;
    if enabled {
        if current != alias {
            let running = std::fs::read(&current)
                .map_err(|e| format!("Couldn't read this Notch build: {e}"))?;
            let stable = std::fs::read(&alias).map_err(|_| {
                "Open Run.cmd once to prepare the current Notch.exe for startup.".to_string()
            })?;
            if running != stable {
                return Err("Open Run.cmd once to update Notch.exe, then enable startup.".into());
            }
        } else if !alias.is_file() {
            return Err("The Notch executable couldn't be found.".into());
        }
    }
    apply(&mut Native, &expected, enabled)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Default)]
    struct Mock {
        value: Option<String>,
        deny: bool,
        writes: usize,
    }
    impl Backend for Mock {
        fn read(&mut self) -> Result<Option<String>, String> {
            Ok(self.value.clone())
        }
        fn write(&mut self, value: Option<&str>) -> Result<(), String> {
            if self.deny {
                return Err("Denied".into());
            }
            self.value = value.map(str::to_string);
            self.writes += 1;
            Ok(())
        }
    }
    #[test]
    fn startup_is_optional_and_never_removes_another_copy() {
        let expected = "\"C:\\Notch\\Notch.exe\"";
        let mut backend = Mock::default();
        assert_eq!(state(&mut backend, expected).unwrap(), State::default());
        assert_eq!(backend.writes, 0);
        assert!(apply(&mut backend, expected, true).unwrap().enabled);
        assert!(!apply(&mut backend, expected, false).unwrap().enabled);
        assert!(backend.value.is_none());
        backend.value = Some("\"D:\\Other\\Notch.exe\"".into());
        let before = backend.value.clone();
        let writes = backend.writes;
        assert!(apply(&mut backend, expected, false).unwrap().other_copy);
        assert_eq!(backend.value, before);
        assert_eq!(backend.writes, writes);
        backend.deny = true;
        assert!(apply(&mut backend, expected, true).is_err());
        assert_eq!(backend.value, before);
    }
    #[test]
    fn startup_paths_are_quoted_and_bounded_in_utf16() {
        assert_eq!(
            command(Path::new("C:\\Local Apps\\Notch.exe")).unwrap(),
            "\"C:\\Local Apps\\Notch.exe\""
        );
        assert!(command(Path::new("C:\\bad\"path.exe")).is_err());
        assert!(command(Path::new(&format!("C:\\{}.exe", "a".repeat(260)))).is_err());
        assert!(command(Path::new(&format!("C:\\{}.exe", "😀".repeat(130)))).is_err());
    }
}
