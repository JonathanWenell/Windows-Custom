use std::path::Path;
use windows::{
    Win32::{
        Foundation::*,
        System::{DataExchange::GetClipboardOwner, Threading::*},
        UI::WindowsAndMessaging::*,
    },
    core::PWSTR,
};

pub fn normalize_app(value: &str) -> Option<String> {
    let value = value.trim().trim_matches('"');
    let mut name = Path::new(value)
        .file_name()?
        .to_str()?
        .trim()
        .to_lowercase();
    if name.is_empty()
        || name.len() > 128
        || name
            .chars()
            .any(|c| c.is_control() || "<>|:*?\"".contains(c))
    {
        return None;
    }
    if !name.ends_with(".exe") {
        name.push_str(".exe");
    }
    Some(name)
}
#[derive(Default)]
pub struct Sources {
    pub owner: Option<String>,
    pub foreground: Option<String>,
}
pub fn allowed(excluded: &[String], sources: &Sources) -> bool {
    if excluded.is_empty() {
        return true;
    }
    // Unknown identities are skipped when the user enables app exclusions.
    let (Some(owner), Some(foreground)) = (&sources.owner, &sources.foreground) else {
        return false;
    };
    !excluded
        .iter()
        .any(|app| app.eq_ignore_ascii_case(owner) || app.eq_ignore_ascii_case(foreground))
}
fn executable(window: HWND) -> Option<String> {
    if window.0.is_null() {
        return None;
    }
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(window, Some(&mut pid));
        if pid == 0 {
            return None;
        }
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buffer = vec![0u16; 4096];
        let mut length = buffer.len() as u32;
        let result = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut length,
        )
        .ok()
        .and_then(|_| normalize_app(&String::from_utf16_lossy(&buffer[..length as usize])));
        let _ = CloseHandle(process);
        result
    }
}
pub fn sources() -> Sources {
    unsafe {
        Sources {
            owner: GetClipboardOwner().ok().and_then(executable),
            foreground: executable(GetForegroundWindow()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn app_exclusions_cover_owner_foreground_and_unidentified_sources() {
        let blocked = vec!["keepassxc.exe".into()];
        assert!(!allowed(
            &blocked,
            &Sources {
                owner: Some("KeePassXC.exe".into()),
                foreground: Some("chrome.exe".into())
            }
        ));
        assert!(!allowed(
            &blocked,
            &Sources {
                owner: Some("chrome.exe".into()),
                foreground: Some("KeePassXC.exe".into())
            }
        ));
        assert!(!allowed(
            &blocked,
            &Sources {
                owner: None,
                foreground: Some("chrome.exe".into())
            }
        ));
        assert!(allowed(
            &blocked,
            &Sources {
                owner: Some("notepad.exe".into()),
                foreground: Some("chrome.exe".into())
            }
        ));
        assert!(allowed(&[], &Sources::default()));
    }
    #[test]
    fn executable_rules_are_normalized_without_running_any_program() {
        assert_eq!(
            normalize_app(r#""C:\Program Files\Example\KeePassXC.EXE""#).unwrap(),
            "keepassxc.exe"
        );
        assert_eq!(normalize_app("notepad").unwrap(), "notepad.exe");
        assert!(normalize_app("\n").is_none());
    }
}
