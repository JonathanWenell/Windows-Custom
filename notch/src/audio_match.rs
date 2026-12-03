pub fn matches_source(source: &str, executable: &str, app_id: &str) -> bool {
    let source = source.trim().to_ascii_lowercase();
    if source.is_empty() {
        return false;
    }
    if !app_id.is_empty() && source == app_id.to_ascii_lowercase() {
        return true;
    }
    // Packaged IDs must match their full identity, not a generic suffix such as "App".
    if source.contains('!') {
        return false;
    }
    let executable = executable
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(executable)
        .to_ascii_lowercase();
    let stem = executable.strip_suffix(".exe").unwrap_or(&executable);
    let source_name = source.rsplit(['\\', '/']).next().unwrap_or(&source);
    source_name == executable
        || source_name == stem
        || ((source.starts_with("org.") || source.starts_with("com."))
            && source.rsplit('.').next() == Some(stem))
        || (["chrome", "msedge", "firefox"].contains(&stem)
            && source.starts_with(&format!("{stem}.")))
}

pub fn display_name(executable: &str) -> String {
    let name = executable.rsplit(['\\', '/']).next().unwrap_or(executable);
    name.strip_suffix(".exe").unwrap_or(name).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn matches_desktop_packaged_and_browser_sources() {
        assert!(matches_source("Spotify.exe", r"C:\Apps\Spotify.exe", ""));
        assert!(matches_source(
            "Chrome.Profile-1",
            r"C:\Chrome\chrome.exe",
            ""
        ));
        assert!(matches_source("org.mozilla.firefox", "firefox.exe", ""));
        assert!(matches_source(
            "Music_abc!Player",
            "player.exe",
            "Music_abc!Player"
        ));
    }
    #[test]
    fn rejects_other_apps_and_ambiguous_packaged_ids() {
        assert!(!matches_source("", "spotify.exe", ""));
        assert!(!matches_source("Spotify.exe", "vlc.exe", ""));
        assert!(!matches_source("NotChrome", "chrome.exe", ""));
        assert!(!matches_source(
            "OtherPackage!App",
            "App.exe",
            "Package!App"
        ));
    }
}
