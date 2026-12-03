//! Locate provider engines independently of the shell that launched Notch.
use crate::ai::{Preferences, Provider};
use std::path::{Path, PathBuf};
pub fn package_roots() -> Vec<PathBuf> {
    use windows::{
        Win32::{
            Foundation::ERROR_INSUFFICIENT_BUFFER,
            Storage::Packaging::Appx::{GetPackagePathByFullName, GetPackagesByPackageFamily},
        },
        core::{HSTRING, PCWSTR, PWSTR},
    };
    let mut result = Vec::new();
    for family in ["OpenAI.Codex_2p2nqsd0c76g0", "OpenAI.ChatGPT_2p2nqsd0c76g0"] {
        unsafe {
            let family = HSTRING::from(family);
            let mut count = 0;
            let mut len = 0;
            if GetPackagesByPackageFamily(&family, &mut count, None, &mut len, None)
                != ERROR_INSUFFICIENT_BUFFER
                || count > 32
                || len > 65536
            {
                continue;
            }
            let mut names = vec![PWSTR::null(); count as usize];
            let mut buffer = vec![0u16; len as usize];
            if GetPackagesByPackageFamily(
                &family,
                &mut count,
                Some(names.as_mut_ptr()),
                &mut len,
                Some(PWSTR(buffer.as_mut_ptr())),
            )
            .is_err()
            {
                continue;
            }
            for name in names.into_iter().take(count as usize) {
                let mut size = 0;
                if GetPackagePathByFullName(PCWSTR(name.0), &mut size, None)
                    != ERROR_INSUFFICIENT_BUFFER
                    || size > 32768
                {
                    continue;
                }
                let mut path = vec![0u16; size as usize];
                if GetPackagePathByFullName(
                    PCWSTR(name.0),
                    &mut size,
                    Some(PWSTR(path.as_mut_ptr())),
                )
                .is_ok()
                {
                    result.push(PathBuf::from(String::from_utf16_lossy(
                        &path[..size.saturating_sub(1) as usize],
                    )));
                }
            }
        }
    }
    result.sort_by_key(|p| std::cmp::Reverse(package_version(p)));
    result
}
fn package_version(p: &Path) -> Vec<u32> {
    p.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .split('_')
        .nth(1)
        .unwrap_or("")
        .split('.')
        .filter_map(|s| s.parse().ok())
        .collect()
}
pub fn candidates(
    provider: Provider,
    path: Vec<PathBuf>,
    profile: Option<PathBuf>,
    local: Option<PathBuf>,
    roaming: Option<PathBuf>,
    packages: Vec<PathBuf>,
) -> Vec<PathBuf> {
    let name = if provider == Provider::Codex {
        "codex.exe"
    } else {
        "claude.exe"
    };
    let mut result: Vec<_> = path.into_iter().map(|p| p.join(name)).collect();
    if let Some(p) = profile {
        result.push(p.join(".local/bin").join(name));
    }
    if provider == Provider::Codex {
        for root in packages {
            for suffix in [
                "app/resources/codex.exe",
                "resources/codex.exe",
                "app/resources/bin/codex.exe",
            ] {
                result.push(root.join(suffix));
            }
        }
        if let Some(p) = local {
            for suffix in [
                "OpenAI/Codex/bin/codex.exe",
                "OpenAI/ChatGPT/bin/codex.exe",
                "Programs/Codex/resources/codex.exe",
                "Programs/ChatGPT/resources/codex.exe",
            ] {
                result.push(p.join(suffix));
            }
        }
        if let Some(p) = roaming {
            for suffix in [
                "npm/node_modules/@openai/codex/vendor/x86_64-pc-windows-msvc/codex/codex.exe",
                "npm/node_modules/@openai/codex/node_modules/@openai/codex-win32-x64/vendor/x86_64-pc-windows-msvc/codex/codex.exe",
                "npm/node_modules/@openai/codex-win32-x64/vendor/x86_64-pc-windows-msvc/codex/codex.exe",
            ] {
                result.push(p.join(suffix));
            }
        }
    }
    result
}
pub fn find(prefs: &Preferences) -> Result<PathBuf, String> {
    let custom = match prefs.provider {
        Provider::Codex => &prefs.codex_path,
        Provider::Claude => &prefs.claude_path,
        _ => return Err("This connection doesn't use an executable.".into()),
    };
    if !custom.trim().is_empty() {
        let p = PathBuf::from(custom.trim().trim_matches('"'));
        return if p.is_absolute()
            && p.is_file()
            && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"))
        {
            Ok(p)
        } else {
            Err("Choose the provider engine’s .exe file, or clear the path to detect it automatically.".into())
        };
    }
    let paths = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    let env = |name| std::env::var_os(name).map(PathBuf::from);
    candidates(prefs.provider,paths,env("USERPROFILE"),env("LOCALAPPDATA"),env("APPDATA"),if prefs.provider==Provider::Codex {package_roots()}else{Vec::new()}).into_iter().find(|p|p.is_file()).ok_or_else(||if prefs.provider==Provider::Codex{"Couldn’t find the Codex engine. Install ChatGPT with its Codex tools, install the Codex CLI, or browse to codex.exe.".into()}else{"Couldn’t find Claude Code. Install it or browse to claude.exe.".into()})
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn desktop_packages_and_new_npm_layouts_are_found_without_a_terminal_path() {
        let c = candidates(
            Provider::Codex,
            vec![],
            None,
            None,
            Some(PathBuf::from("C:/Roaming")),
            vec![PathBuf::from(
                "C:/Packages/OpenAI.Codex_26.1.0.0_x64__publisher",
            )],
        );
        assert!(c.iter().any(|p| p.ends_with("app/resources/codex.exe")));
        assert!(
            c.iter()
                .any(|p| p.to_string_lossy().contains("codex-win32-x64"))
        );
        assert!(c.iter().all(|p| p.file_name().unwrap() == "codex.exe"));
        let claude = candidates(
            Provider::Claude,
            vec![],
            None,
            None,
            None,
            vec![PathBuf::from("C:/Packages/ChatGPT")],
        );
        assert!(claude.is_empty());
    }
    #[test]
    fn newer_package_versions_sort_numerically() {
        assert!(
            package_version(Path::new("OpenAI.Codex_26.10.0.0_x64__p"))
                > package_version(Path::new("OpenAI.Codex_26.9.9.0_x64__p"))
        );
    }
}
