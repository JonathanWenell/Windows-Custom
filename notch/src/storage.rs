//! Installed data survives replacement of the application directory. Portable data stays local.
use crate::{
    model::{History, Settings},
    platform, store,
};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Portable,
    Installed,
}
pub fn mode() -> Mode {
    use velopack::locator::{LocationContext, auto_locate_app_manifest};
    match auto_locate_app_manifest(LocationContext::FromCurrentExe) {
        Ok(app) if app.get_manifest_id() == crate::releases::APP_ID && !app.get_is_portable() => {
            Mode::Installed
        }
        _ => Mode::Portable,
    }
}
pub fn resolve() -> Result<PathBuf, String> {
    use velopack::locator::{LocationContext, auto_locate_app_manifest};
    if let Ok(app) = auto_locate_app_manifest(LocationContext::FromCurrentExe) {
        if app.get_manifest_id() == crate::releases::APP_ID && app.get_is_portable() {
            // The packaged executable lives in current/. Keep data beside the root launcher.
            return Ok(app.get_root_dir().join("NotchData"));
        }
    }
    let exe = std::env::current_exe().map_err(|_| "Couldn't locate the application folder.")?;
    paths(
        mode(),
        &exe,
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .as_deref(),
    )
}
pub fn launch_import(source: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let exe = std::env::current_exe().map_err(|_| "Couldn't locate Notch for restart.")?;
    std::process::Command::new(exe)
        .arg("--wait-for-parent")
        .arg(std::process::id().to_string())
        .arg("--import-data")
        .arg(source)
        .creation_flags(0x08000000)
        .spawn()
        .map_err(|_| "Couldn't restart Notch. No data was changed.")?;
    Ok(())
}
pub fn wait_for_parent(pid: &str) -> Result<(), String> {
    use windows::Win32::{Foundation::*, System::Threading::*};
    let pid = pid
        .parse::<u32>()
        .ok()
        .filter(|pid| *pid != 0 && *pid != std::process::id())
        .ok_or("The restart process wasn't valid.")?;
    unsafe {
        match OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            Ok(handle) => {
                let result = WaitForSingleObject(handle, 10_000);
                let _ = CloseHandle(handle);
                if result != WAIT_OBJECT_0 {
                    return Err("Notch is still closing. Reopen it and try importing again. Your data is unchanged.".into());
                }
            }
            Err(_) if GetLastError() == ERROR_INVALID_PARAMETER => {} // The parent has already exited.
            Err(_) => {
                return Err(
                    "Couldn't confirm the previous Notch copy has closed. No data was changed."
                        .into(),
                );
            }
        }
    }
    Ok(())
}
fn paths(mode: Mode, exe: &Path, appdata: Option<&Path>) -> Result<PathBuf, String> {
    match mode {
        Mode::Portable => Ok(exe
            .parent()
            .ok_or("Couldn't locate the portable folder.")?
            .join("NotchData")),
        Mode::Installed => Ok(appdata
            .filter(|p| p.is_absolute())
            .ok_or("Windows didn't provide a local data folder. Your data hasn't been changed.")?
            .join("Notch")
            .join("UserData")),
    }
}
pub fn backups(root: &Path) -> PathBuf {
    root.parent().unwrap_or(root).join("NotchBackups")
}
fn unique() -> String {
    format!(
        "{}-{}",
        chrono::Local::now().format("%Y%m%d-%H%M%S"),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .subsec_nanos()
    )
}
fn ordinary(path: &Path, directory: bool) -> Result<(), String> {
    use std::os::windows::fs::MetadataExt;
    let meta =
        fs::symlink_metadata(path).map_err(|_| format!("Couldn't read {}.", path.display()))?;
    // Reject junctions, symbolic links, cloud placeholders and any other reparse point.
    if meta.file_attributes() & 0x400 != 0 || meta.is_dir() != directory {
        return Err(format!(
            "{} must be a regular {}.",
            path.display(),
            if directory { "folder" } else { "file" }
        ));
    }
    Ok(())
}
fn has_data(root: &Path) -> bool {
    root.join("AI/chats.enc").exists()
        || root.join("Notes/notes.enc").exists()
        || root.join("Calendar/calendars.enc").exists()
        || root.join("Transfers/history.enc").exists()
        || root.join("settings.json").exists()
        || root.join("history.enc").exists()
        || root
            .join("Images")
            .read_dir()
            .is_ok_and(|mut entries| entries.next().is_some())
}
fn copy_data(source: &Path, destination: &Path) -> Result<usize, String> {
    ordinary(source, true)?;
    if !has_data(source) {
        return Err("This folder has no Notch settings or history.".into());
    }
    fs::create_dir(destination)
        .map_err(|_| "Couldn't create the new data folder. Nothing was replaced.")?;
    let mut count = 0;
    for name in ["settings.json", "history.enc"] {
        let path = source.join(name);
        if path.exists() {
            ordinary(&path, false)?;
            fs::copy(&path, destination.join(name))
                .map_err(|_| format!("Couldn't copy {name}. Nothing was replaced."))?;
            count += 1;
        }
    }
    let notes = source.join("Notes/notes.enc");
    if notes.exists() {
        ordinary(&source.join("Notes"), true)?;
        ordinary(&notes, false)?;
        if fs::metadata(&notes)
            .map_err(|_| "Couldn't read notes.")?
            .len()
            > 3 * 1024 * 1024
        {
            return Err("Notes exceed the size limit.".into());
        }
        fs::create_dir(destination.join("Notes"))
            .map_err(|_| "Couldn't create the notes backup folder.")?;
        fs::copy(&notes, destination.join("Notes/notes.enc"))
            .map_err(|_| "Couldn't back up notes.")?;
        count += 1;
    }
    let calendar=source.join("Calendar/calendars.enc");
    if calendar.exists(){ordinary(&source.join("Calendar"),true)?;ordinary(&calendar,false)?;if fs::metadata(&calendar).map_err(|_|"Couldn't read calendars.")?.len()>48*1024*1024{return Err("Calendar data exceeds the size limit.".into());}fs::create_dir(destination.join("Calendar")).map_err(|_|"Couldn't create the calendar backup folder.")?;fs::copy(&calendar,destination.join("Calendar/calendars.enc")).map_err(|_|"Couldn't back up calendars.")?;count+=1;}
    let transfers=source.join("Transfers/history.enc");
    if transfers.exists(){ordinary(&source.join("Transfers"),true)?;ordinary(&transfers,false)?;if fs::metadata(&transfers).map_err(|_|"Couldn't read transfers.")?.len()>1024*1024{return Err("Transfer history exceeds its size limit.".into());}fs::create_dir(destination.join("Transfers")).map_err(|_|"Couldn't create the transfer backup folder.")?;fs::copy(&transfers,destination.join("Transfers/history.enc")).map_err(|_|"Couldn't back up transfer history.")?;count+=1;}
    let archive = source.join("AI/chats.enc");
    if archive.exists() {
        ordinary(&source.join("AI"), true)?;
        ordinary(&archive, false)?;
        if fs::metadata(&archive)
            .map_err(|_| "Couldn’t read chat archives.")?
            .len()
            > 32 * 1024 * 1024
        {
            return Err("Chat archive exceeds the size limit.".into());
        }
        fs::create_dir(destination.join("AI"))
            .map_err(|_| "Couldn’t create the archive backup folder.")?;
        fs::copy(&archive, destination.join("AI/chats.enc"))
            .map_err(|_| "Couldn’t back up chat archives.")?;
        count += 1;
    }
    let images = source.join("Images");
    fs::create_dir(destination.join("Images")).map_err(|_| "Couldn't create the images folder.")?;
    if images.exists() {
        ordinary(&images, true)?;
        for item in fs::read_dir(&images).map_err(|_| "Couldn't read saved images.")? {
            let item = item.map_err(|_| "Couldn't read a saved image.")?;
            let path = item.path();
            // Only app-managed PNG files belong to a backup. Never follow shelf references.
            if !store::valid_image_name(Path::new(&item.file_name())) {
                continue;
            }
            ordinary(&path, false)?;
            fs::copy(&path, destination.join("Images").join(item.file_name()))
                .map_err(|_| "Couldn't copy a saved image. Nothing was replaced.")?;
            count += 1;
        }
    }
    Ok(count)
}
pub fn backup(root: &Path) -> Result<PathBuf, String> {
    let parent = backups(root);
    fs::create_dir_all(&parent).map_err(|_| "Couldn't create the backups folder.")?;
    ordinary(&parent, true)?;
    let id = unique();
    let stage = parent.join(format!(".incomplete-{id}"));
    let count = copy_data(root, &stage)?;
    let metadata = serde_json::json!({"format":1,"version":crate::releases::VERSION,
        "created_at":chrono::Local::now().to_rfc3339(),"files":count,
        "history_protection":"Windows DPAPI, original encrypted bytes",
        "shelf":"References only; original files are not copied"});
    fs::write(
        stage.join("backup.json"),
        serde_json::to_vec_pretty(&metadata).unwrap(),
    )
    .map_err(|_| "Couldn't finish the backup.")?;
    let destination = parent.join(format!("Notch-{}-{id}", crate::releases::VERSION));
    fs::rename(&stage, &destination)
        .map_err(|_| "Couldn't finish the backup. Your current data is unchanged.")?;
    Ok(destination)
}
pub fn validate_import(root: &Path) -> Result<(), String> {
    ordinary(root, true)?;
    if !has_data(root) {
        return Err("Choose a NotchData folder or a completed Notch backup.".into());
    }
    let settings = root.join("settings.json");
    if settings.exists() {
        ordinary(&settings, false)?;
        if fs::metadata(&settings)
            .map_err(|_| "Couldn't read settings.")?
            .len()
            > 1024 * 1024
        {
            return Err("The settings file is too large.".into());
        }
        let _: Settings =
            serde_json::from_slice(&fs::read(settings).map_err(|_| "Couldn't read settings.")?)
                .map_err(|_| "This folder's settings file is invalid. Nothing was replaced.")?;
    }
    let vault = root.join("history.enc");
    let mut history = History::default();
    if vault.exists() {
        ordinary(&vault, false)?;
        if fs::metadata(&vault)
            .map_err(|_| "Couldn't read history.")?
            .len()
            > 32 * 1024 * 1024
        {
            return Err("The history file is too large.".into());
        }
        let bytes = fs::read(vault).map_err(|_| "Couldn't read history.")?;
        let plain = platform::unprotect(&bytes).map_err(
            |_| "This history can't be opened by your Windows user. Nothing was replaced.",
        )?;
        history = serde_json::from_slice(&plain)
            .map_err(|_| "The history file is invalid. Nothing was replaced.")?;
    }
    let images = root.join("Images");
    if images.exists() {
        ordinary(&images, true)?;
        for item in fs::read_dir(&images).map_err(|_| "Couldn't read saved images.")? {
            let item = item.map_err(|_| "Couldn't read a saved image.")?;
            if store::valid_image_name(Path::new(&item.file_name())) {
                ordinary(&item.path(), false)?;
            }
        }
    }
    for image in &history.images {
        if !store::valid_image_name(&image.path) {
            return Err("History contains an invalid image path.".into());
        }
        ordinary(&images.join(&image.path), false).map_err(
            |_| "A saved image is missing or isn't a regular file. Nothing was replaced.",
        )?;
    }
    if root.join("Notes/notes.enc").exists() {
        ordinary(&root.join("Notes"), true)?;
        ordinary(&root.join("Notes/notes.enc"), false)?;
        crate::notes::load(root)?;
    }
    if root.join("Calendar/calendars.enc").exists(){ordinary(&root.join("Calendar"),true)?;ordinary(&root.join("Calendar/calendars.enc"),false)?;crate::calendar::load(root)?;}
    if root.join("Transfers/history.enc").exists(){ordinary(&root.join("Transfers"),true)?;ordinary(&root.join("Transfers/history.enc"),false)?;crate::transfers::load(root)?;}
    let archives = root.join("AI/chats.enc");
    if archives.exists() {
        ordinary(&root.join("AI"), true)?;
        ordinary(&archives, false)?;
        crate::ai_archive::load(root)?;
    }
    Ok(())
}
/// Called only before workers start, with the single-instance lock held.
/// Commit is a directory rename; the old directory is retained, even after success.
pub fn import(source: &Path, root: &Path) -> Result<Option<PathBuf>, String> {
    validate_import(source)?;
    let source = source
        .canonicalize()
        .map_err(|_| "Couldn't locate the source folder.")?;
    if root.exists() {
        ordinary(root, true)?;
        let target = root
            .canonicalize()
            .map_err(|_| "Couldn't locate current data.")?;
        if source.starts_with(&target) || target.starts_with(&source) {
            return Err("Choose a separate data folder. Current data was not changed.".into());
        }
    }
    let parent = root.parent().ok_or("Couldn't locate the data folder.")?;
    fs::create_dir_all(parent).map_err(|_| "Couldn't create the data location.")?;
    let id = unique();
    let stage = parent.join(format!(".notch-import-{id}"));
    copy_data(&source, &stage)?;
    validate_import(&stage)?;
    let snapshot = if has_data(root) {
        Some(backup(root)?)
    } else {
        None
    };
    let previous = parent.join(format!("NotchData-before-import-{id}"));
    let moved = root.exists();
    if moved {
        fs::rename(root, &previous)
            .map_err(|_| "Current data is in use. Close the other Notch copy, then try again.")?;
    }
    if fs::rename(&stage, root).is_err() {
        if moved && fs::rename(&previous, root).is_err() {
            return Err(format!(
                "Import couldn't finish. Your original data is safe in {}. Restore this folder before reopening Notch.",
                previous.display()
            ));
        }
        return Err("Import couldn't finish. Your original data was restored.".into());
    }
    Ok(snapshot)
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let root = std::env::temp_dir().join(format!(
                "notch-storage-{}-{}",
                std::process::id(),
                unique()
            ));
            fs::create_dir(&root).unwrap();
            Self(root)
        }
        fn store(&self, name: &str, text: &str) -> PathBuf {
            let root = self.0.join(name);
            let mut data = store::Store::open(root.clone());
            data.text(text.into()).unwrap();
            data.save_settings(data.settings.clone()).unwrap();
            root
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    fn installed_and_portable_paths_are_separate_and_missing_appdata_is_an_error() {
        let exe = Path::new("C:\\Apps\\Notch\\current\\Notch.exe");
        assert_eq!(
            paths(Mode::Portable, exe, None).unwrap(),
            exe.parent().unwrap().join("NotchData")
        );
        assert_eq!(
            paths(Mode::Installed, exe, Some(Path::new("C:\\Local"))).unwrap(),
            Path::new("C:\\Local\\Notch\\UserData")
        );
        assert!(paths(Mode::Installed, exe, None).is_err());
    }
    #[test]
    fn backup_keeps_ciphertext_settings_and_images_without_copying_shelf_files() {
        let f = Fixture::new();
        let root = f.store("NotchData", "private fixture text");
        fs::write(root.join("Images/1.png"), b"fixture image bytes").unwrap();
        fs::write(root.join("unrelated-secret.txt"), b"unrelated").unwrap();
        crate::ai_archive::save(&root, &[]).unwrap();
        fs::write(root.join("AI/reset-pending.txt"), b"not backup data").unwrap();
        let backup = backup(&root).unwrap();
        for name in [
            "settings.json",
            "history.enc",
            "Images/1.png",
            "AI/chats.enc",
        ] {
            assert_eq!(
                fs::read(root.join(name)).unwrap(),
                fs::read(backup.join(name)).unwrap()
            );
        }
        assert!(!backup.join("unrelated-secret.txt").exists());
        assert!(!backup.join("AI/reset-pending.txt").exists());
        validate_import(&backup).unwrap();
        fs::write(backup.join("AI/chats.enc"), b"corrupt archive").unwrap();
        assert!(validate_import(&backup).is_err());
        assert_eq!(
            store::Store::open(backup).history.clipboard[0].text,
            "private fixture text"
        );
    }
    #[test]
    fn import_preserves_both_originals_and_a_recoverable_backup() {
        let f = Fixture::new();
        let old = f.store("UserData", "old entry");
        let source = f.store("PortableData", "new entry");
        let before = fs::read(source.join("history.enc")).unwrap();
        let saved = import(&source, &old).unwrap().unwrap();
        assert_eq!(
            store::Store::open(old).history.clipboard[0].text,
            "new entry"
        );
        assert_eq!(
            store::Store::open(saved).history.clipboard[0].text,
            "old entry"
        );
        assert_eq!(fs::read(source.join("history.enc")).unwrap(), before);
    }
    #[test]
    fn corrupt_or_missing_sources_never_replace_existing_data() {
        let f = Fixture::new();
        let root = f.store("UserData", "preserved");
        let bad = f.store("BadData", "bad");
        fs::write(bad.join("history.enc"), b"not a DPAPI vault").unwrap();
        assert!(import(&bad, &root).is_err());
        assert!(import(&f.0.join("missing"), &root).is_err());
        assert_eq!(
            store::Store::open(root).history.clipboard[0].text,
            "preserved"
        );
    }
    #[test]
    fn refuses_self_import_and_invalid_settings() {
        let f = Fixture::new();
        let root = f.store("NotchData", "preserved");
        assert!(import(&root, &root).is_err());
        fs::write(root.join("settings.json"), b"{invalid").unwrap();
        assert!(validate_import(&root).is_err());
    }
    #[test]
    fn imports_into_a_new_location_and_keeps_layout_preferences() {
        let f = Fixture::new();
        let source = f.store("PortableData", "new");
        let mut data = store::Store::open(source.clone());
        let mut settings = data.settings.clone();
        settings.panel_width = 730;
        data.save_settings(settings).unwrap();
        let dest = f.0.join("installed/UserData");
        assert!(import(&source, &dest).unwrap().is_none());
        assert_eq!(store::Store::open(dest).settings.panel_width, 730);
    }
    #[test]
    fn a_busy_destination_does_not_replace_or_lose_current_data() {
        use std::os::windows::fs::OpenOptionsExt;
        let f = Fixture::new();
        let root = f.store("UserData", "keep current");
        let source = f.store("PortableData", "new data");
        let lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(root.join("settings.json"))
            .unwrap();
        let before = fs::read(root.join("history.enc")).unwrap();
        assert!(import(&source, &root).is_err());
        assert_eq!(fs::read(root.join("history.enc")).unwrap(), before);
        drop(lock);
        assert_eq!(
            store::Store::open(root).history.clipboard[0].text,
            "keep current"
        );
    }
    #[test]
    fn validates_referenced_images_before_replacing_any_data() {
        let f = Fixture::new();
        let root = f.store("NotchData", "fixture");
        let mut data = store::Store::open(root.clone());
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgba8(2, 2)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        data.picture(png.get_ref(), "test image").unwrap();
        validate_import(&root).unwrap();
        fs::remove_file(root.join("Images").join(&data.history.images[0].path)).unwrap();
        assert!(validate_import(&root).is_err());
    }
    #[test]
    fn backup_does_not_copy_or_change_original_file_shelf_contents() {
        let f = Fixture::new();
        let root = f.store("NotchData", "fixture");
        let original = f.0.join("original.txt");
        fs::write(&original, b"leave this file alone").unwrap();
        let mut data = store::Store::open(root.clone());
        data.add_files(vec![original.clone()]).unwrap();
        let saved = backup(&root).unwrap();
        let restored = store::Store::open(saved.clone());
        assert_eq!(restored.history.shelf[0].path, original);
        assert_eq!(fs::read(&original).unwrap(), b"leave this file alone");
        assert!(!saved.join("original.txt").exists());
    }
}
