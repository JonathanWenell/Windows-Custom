//! Read-only release discovery. Installing downloaded code is deliberately separate.
use semver::Version;
use std::{fs::File, io::Read, path::Path, sync::mpsc};
use velopack::{VelopackAsset, VelopackAssetFeed, sources::UpdateSource};

pub const APP_ID: &str = "NotchDesktop";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const CHANNEL: &str = "stable";
pub const NOTES: &str = include_str!("../CHANGELOG.md");
const MAX_FEED: u64 = 2 * 1024 * 1024;

#[derive(Clone, Debug)]
pub enum Check {
    Unconnected,
    Checking,
    Current,
    Available {
        version: String,
        notes: String,
        bytes: u64,
    },
    Empty,
    Failed(String),
}
pub struct Updates {
    pub state: Check,
    pub checked_at: Option<String>,
    pub source: String,
    pub notes_open: bool,
    pub data_busy: bool,
    pub data_message: String,
    pub last_backup: Option<std::path::PathBuf>,
    pub import_candidate: Option<std::path::PathBuf>,
    rx: Option<mpsc::Receiver<Option<Result<Check, String>>>>,
    previous_check: Option<(Check, String)>,
    import_rx: Option<mpsc::Receiver<Result<Option<std::path::PathBuf>, String>>>,
}
impl Default for Updates {
    fn default() -> Self {
        Self {
            state: Check::Unconnected,
            checked_at: None,
            source: String::new(),
            notes_open: false,
            data_busy: false,
            data_message: String::new(),
            last_backup: None,
            import_candidate: None,
            rx: None,
            previous_check: None,
            import_rx: None,
        }
    }
}
impl Updates {
    pub fn busy(&self) -> bool {
        self.rx.is_some()
    }
    pub fn poll(&mut self) {
        if let Some(rx) = &self.rx {
            match rx.try_recv() {
                Ok(result) => {
                    if let Some(result) = result {
                        self.checked_at = Some(chrono::Local::now().format("%H:%M").to_string());
                        self.state = result.unwrap_or_else(Check::Failed);
                    } else if let Some((state, source)) = self.previous_check.take() {
                        self.state = state;
                        self.source = source;
                    }
                    self.previous_check = None;
                    self.rx = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.state = Check::Failed("The update check stopped. Try again.".into());
                    self.rx = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some(rx) = &self.import_rx {
            match rx.try_recv() {
                Ok(result) => {
                    match result {
                        Ok(path) => {
                            self.import_candidate = path;
                        }
                        Err(error) => self.data_message = error,
                    }
                    self.import_rx = None;
                    self.data_busy = false;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.data_message = "The folder selection stopped. Try again.".into();
                    self.import_rx = None;
                    self.data_busy = false;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
    }
    /// There is no polling, telemetry, environment override or remote request on startup.
    pub fn check(&mut self, local: bool, ctx: egui::Context) {
        if self.busy() {
            return;
        }
        self.previous_check = Some((self.state.clone(), self.source.clone()));
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.state = Check::Checking;
        self.source = if local {
            "Local release folder"
        } else {
            "Release server"
        }
        .into();
        std::thread::spawn(move || {
            let result = if local {
                rfd::FileDialog::new()
                    .set_title("Choose the Notch release folder")
                    .pick_folder()
                    .map(|dir| check_folder(&dir))
            } else {
                Some(check_online())
            };
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }
    pub fn choose_import(&mut self, ctx: egui::Context) {
        if self.data_busy {
            return;
        }
        self.data_busy = true;
        self.data_message.clear();
        let (tx, rx) = mpsc::channel();
        self.import_rx = Some(rx);
        std::thread::spawn(move || {
            let result = rfd::FileDialog::new()
                .set_title("Choose NotchData or a Notch backup")
                .pick_folder()
                .map_or(Ok(None), |path| {
                    crate::storage::validate_import(&path).map(|_| Some(path))
                });
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }
}

pub fn feed_url() -> Option<&'static str> {
    Some(
        option_env!("NOTCH_UPDATE_FEED")
            .filter(|url| !url.is_empty())
            .unwrap_or("https://github.com/JonathanWenell/Windows-Custom/releases/latest/download"),
    )
}
fn validate_url(input: &str) -> Result<(), String> {
    let url = url::Url::parse(input).map_err(|_| "The release address is invalid.")?;
    if url.scheme() != "https"
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(
            "The release address must be HTTPS without credentials or query parameters.".into(),
        );
    }
    Ok(())
}
pub fn check_online() -> Result<Check, String> {
    let url = feed_url()
        .ok_or("No release server is connected. You can check a local release folder.")?;
    validate_url(url)?;
    let source = velopack::sources::HttpSource::new_with_options(
        url,
        velopack::HttpOptions {
            TimeoutMilliseconds: 8_000,
            ..Default::default()
        },
    );
    let manifest = velopack::bundle::Manifest {
        id: APP_ID.into(),
        version: Version::parse(VERSION).unwrap(),
        ..Default::default()
    };
    // No persistent staging identifier is sent. The source only reads the release list.
    let feed = source
        .get_release_feed(CHANNEL, &manifest, "")
        .map_err(|_| "Couldn't reach the release server. Check your connection and try again.")?;
    select(&feed, VERSION)
}
pub fn check_folder(folder: &Path) -> Result<Check, String> {
    let file = File::open(folder.join(format!("releases.{CHANNEL}.json")))
        .map_err(|_| "This folder has no releases.stable.json file.")?;
    let mut bytes = Vec::new();
    file.take(MAX_FEED + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Couldn't read the release list.")?;
    parse(&bytes, VERSION)
}
fn parse(bytes: &[u8], current: &str) -> Result<Check, String> {
    if bytes.len() as u64 > MAX_FEED {
        return Err("The release list is too large.".into());
    }
    let value: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|_| "The release list isn't valid JSON.")?;
    if !value
        .get("Assets")
        .or_else(|| value.get("assets"))
        .is_some_and(|v| v.is_array())
    {
        return Err("The release list has no Assets array.".into());
    }
    let feed: VelopackAssetFeed =
        serde_json::from_value(value).map_err(|_| "The release list has an invalid format.")?;
    select(&feed, current)
}
fn select(feed: &VelopackAssetFeed, current: &str) -> Result<Check, String> {
    if feed.Assets.len() > 2_000 {
        return Err("The release list has too many entries.".into());
    }
    let current = Version::parse(current).map_err(|_| "The current version is invalid.")?;
    let mut latest: Option<(Version, &VelopackAsset)> = None;
    for asset in &feed.Assets {
        if asset.PackageId != APP_ID || !asset.Type.eq_ignore_ascii_case("Full") {
            continue;
        }
        let version =
            Version::parse(&asset.Version).map_err(|_| "A release has an invalid version.")?;
        if !version.pre.is_empty() {
            continue;
        }
        let name = &asset.FileName;
        if name.contains(['/', '\\', ':'])
            || name.starts_with('.')
            || !name.ends_with(".nupkg")
            || asset.Size == 0
            || asset.SHA256.len() != 64
            || !asset.SHA256.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err("A release has incomplete or invalid package details.".into());
        }
        if latest
            .as_ref()
            .is_none_or(|(v, _)| version.cmp_precedence(v).is_gt())
        {
            latest = Some((version, asset));
        }
    }
    match latest {
        None => Ok(Check::Empty),
        Some((version, asset)) if version.cmp_precedence(&current).is_gt() => {
            Ok(Check::Available {
                version: version.to_string(),
                notes: asset.NotesMarkdown.chars().take(4_000).collect(),
                bytes: asset.Size,
            })
        }
        Some(_) => Ok(Check::Current),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn asset(version: &str) -> VelopackAsset {
        VelopackAsset {
            PackageId: APP_ID.into(),
            Version: version.into(),
            Type: "Full".into(),
            FileName: format!("NotchDesktop-{version}-full.nupkg"),
            SHA256: "ab".repeat(32),
            Size: 100,
            ..Default::default()
        }
    }
    #[test]
    fn chooses_semantic_latest_and_never_offers_a_downgrade() {
        let feed = VelopackAssetFeed {
            Assets: vec![asset("0.9.0"), asset("0.28.0"), asset("0.27.0")],
        };
        assert!(
            matches!(select(&feed, "0.27.0").unwrap(), Check::Available {version, ..} if version == "0.28.0")
        );
        assert!(matches!(select(&feed, "0.30.0").unwrap(), Check::Current));
        assert!(matches!(
            select(&feed, "0.28.0+build.2").unwrap(),
            Check::Current
        ));
    }
    #[test]
    fn excludes_other_apps_deltas_and_prereleases() {
        let mut other = asset("99.0.0");
        other.PackageId = "OtherApp".into();
        let mut delta = asset("98.0.0");
        delta.Type = "Delta".into();
        let feed = VelopackAssetFeed {
            Assets: vec![other, delta, asset("1.0.0-beta.1")],
        };
        assert!(matches!(select(&feed, VERSION).unwrap(), Check::Empty));
    }
    #[test]
    fn rejects_malformed_oversized_and_unsafe_release_lists() {
        for bytes in [b"{}".as_slice(), b"oops", b"{\"Assets\":null}"] {
            assert!(parse(bytes, VERSION).is_err());
        }
        assert!(parse(&vec![b' '; MAX_FEED as usize + 1], VERSION).is_err());
        for name in ["../evil.nupkg", "C:evil.nupkg", "\\\\host\\evil.nupkg"] {
            let mut item = asset("0.28.0");
            item.FileName = name.into();
            assert!(select(&VelopackAssetFeed { Assets: vec![item] }, VERSION).is_err());
        }
        let mut item = asset("0.28.0");
        item.SHA256.clear();
        assert!(select(&VelopackAssetFeed { Assets: vec![item] }, VERSION).is_err());
    }
    #[test]
    fn accepts_the_velopack_release_format_and_plain_notes() {
        let mut item = asset("0.28.0");
        item.NotesMarkdown = "Next release\nDetails".into();
        let bytes = serde_json::to_vec(&VelopackAssetFeed { Assets: vec![item] }).unwrap();
        assert!(
            matches!(parse(&bytes, "0.27.0").unwrap(), Check::Available{notes,..} if notes.contains("Details"))
        );
        assert!(matches!(
            parse(b"{\"Assets\":[]}", VERSION).unwrap(),
            Check::Empty
        ));
    }
    #[test]
    fn remote_configuration_requires_a_clean_https_address() {
        assert!(validate_url("https://example.com/notch").is_ok());
        for url in [
            "http://example.com",
            "file:///C:/test",
            "https://user:pass@example.com",
            "https://example.com/?token=a",
            "https://example.com/#fragment",
        ] {
            assert!(validate_url(url).is_err());
        }
    }
    #[test]
    fn cancelling_a_folder_picker_keeps_the_last_successful_check() {
        let mut updates = Updates::default();
        updates.state = Check::Checking;
        updates.source = "Local release folder".into();
        updates.checked_at = Some("12:34".into());
        updates.previous_check = Some((Check::Current, "Release server".into()));
        let (tx, rx) = mpsc::channel();
        updates.rx = Some(rx);
        tx.send(None).unwrap();
        updates.poll();
        assert!(matches!(updates.state, Check::Current));
        assert_eq!(updates.source, "Release server");
        assert_eq!(updates.checked_at.as_deref(), Some("12:34"));
        assert!(!updates.busy());
    }
}
