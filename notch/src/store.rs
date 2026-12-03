use crate::{model::*, platform};
use image::{DynamicImage, ImageFormat, ImageReader};
use std::{
    collections::hash_map::DefaultHasher,
    fs,
    hash::{Hash, Hasher},
    io::Cursor,
    path::{Component, Path, PathBuf},
};

pub const MAX_IMAGE: u64 = 32 * 1024 * 1024;
pub const MAX_PINNED: usize = 20;
pub fn sort_entries(entries: &mut [Entry]) {
    entries.sort_by_key(|e| {
        (
            !e.pinned,
            std::cmp::Reverse(e.time),
            std::cmp::Reverse(e.id),
        )
    });
}
fn retain_recent(entries: &mut Vec<Entry>, limit: usize) {
    sort_entries(entries);
    let mut unpinned = 0;
    entries.retain(|entry| {
        if entry.pinned {
            true
        } else {
            unpinned += 1;
            unpinned <= limit
        }
    });
}
pub struct Store {
    pub root: PathBuf,
    pub history: History,
    pub settings: Settings,
    pub read_only: bool,
}
impl Store {
    pub fn open(root: PathBuf) -> Self {
        let mut settings: Settings = fs::read(root.join("settings.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        settings.normalize();
        let mut read_only = fs::create_dir_all(root.join("Images")).is_err();
        let history_path = root.join("history.enc");
        let history = if history_path.exists() {
            match fs::read(&history_path)
                .ok()
                .and_then(|b| platform::unprotect(&b).ok())
                .and_then(|b| serde_json::from_slice(&b).ok())
            {
                Some(history) => history,
                None => {
                    read_only = true;
                    History::default()
                } // Preserve an unreadable vault, never overwrite it.
            }
        } else {
            History::default()
        };
        Self {
            root,
            history,
            settings,
            read_only,
        }
    }
    pub fn save(&self) -> Result<(), String> {
        if self.read_only {
            return Err("History storage is unavailable; existing data was preserved.".into());
        }
        let data = serde_json::to_vec(&self.history).map_err(|_| "Couldn't encode history.")?;
        let encrypted = platform::protect(&data).map_err(|_| "Couldn't protect local history.")?;
        atomic_write(&self.root.join("history.enc"), &encrypted)?;
        Ok(())
    }
    pub fn save_settings(&mut self, mut settings: Settings) -> Result<(), String> {
        settings.normalize();
        let data = serde_json::to_vec_pretty(&settings).map_err(|_| "Couldn't encode settings.")?;
        atomic_write(&self.root.join("settings.json"), &data)?;
        self.settings = settings;
        self.prune_images();
        if self.expire(chrono::Utc::now().timestamp())? {
            Ok(())
        } else {
            self.save()
        }
    }
    pub fn expire(&mut self, now: i64) -> Result<bool, String> {
        if self.read_only || self.settings.history_expiry_hours == 0 {
            return Ok(false);
        }
        let cutoff = now.saturating_sub(i64::from(self.settings.history_expiry_hours) * 3600);
        let expired = |entry: &Entry| !entry.pinned && entry.time < cutoff;
        if !self.history.clipboard.iter().any(expired) && !self.history.images.iter().any(expired) {
            return Ok(false);
        }
        let previous = self.history.clone();
        let images: Vec<_> = self
            .history
            .images
            .iter()
            .filter(|e| expired(e))
            .cloned()
            .collect();
        self.history.clipboard.retain(|e| !expired(e));
        self.history.images.retain(|e| !expired(e));
        if let Err(error) = self.save() {
            self.history = previous;
            return Err(error);
        }
        let mut delete_failed = false;
        for entry in images {
            if let Some(path) = self.image_path(&entry) {
                if let Err(error) = fs::remove_file(path) {
                    delete_failed |= error.kind() != std::io::ErrorKind::NotFound;
                }
            }
        }
        if delete_failed {
            Err("Some expired image copies couldn't be removed from disk.".into())
        } else {
            Ok(true)
        }
    }
    pub fn text(&mut self, text: String) -> Result<(), String> {
        if self.read_only || text.trim().is_empty() || text.len() > 65536 {
            return Ok(());
        }
        let previous = self
            .history
            .clipboard
            .iter()
            .position(|e| e.text == text)
            .map(|i| self.history.clipboard.remove(i));
        let label: String = text
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(100)
            .collect();
        self.history.clipboard.insert(
            0,
            Entry {
                id: previous.as_ref().map_or_else(id, |e| e.id),
                kind: Kind::Text,
                label,
                text,
                path: PathBuf::new(),
                hash: 0,
                time: chrono::Utc::now().timestamp(),
                pinned: previous.is_some_and(|e| e.pinned),
            },
        );
        retain_recent(&mut self.history.clipboard, 40);
        self.save()
    }
    pub fn picture(&mut self, data: &[u8], name: &str) -> Result<(), String> {
        if self.read_only || data.len() as u64 > MAX_IMAGE {
            return Err("Image is too large or storage is unavailable.".into());
        }
        let picture = decode_image(data)?;
        let mut hash = DefaultHasher::new();
        data.hash(&mut hash);
        let hash = hash.finish();
        if self.history.images.iter().any(|e| e.hash == hash) {
            return Ok(());
        }
        let item_id = id();
        let filename = format!("{item_id}.png");
        let path = self.root.join("Images").join(&filename);
        let mut png = Cursor::new(Vec::new());
        picture
            .write_to(&mut png, ImageFormat::Png)
            .map_err(|_| "Couldn't encode image.")?;
        atomic_write(&path, png.get_ref())?;
        self.history.images.insert(
            0,
            Entry {
                id: item_id,
                kind: Kind::Image,
                label: name.chars().take(90).collect(),
                text: String::new(),
                path: PathBuf::from(filename),
                hash,
                time: chrono::Utc::now().timestamp(),
                pinned: false,
            },
        );
        self.prune_images();
        self.save()
    }
    pub fn import_picture(&mut self, path: &Path) -> Result<(), String> {
        if fs::metadata(path)
            .map_err(|_| "Picture is unavailable.")?
            .len()
            > MAX_IMAGE
        {
            return Err("Image exceeds 32 MiB.".into());
        }
        let bytes = fs::read(path).map_err(|_| "Couldn't read picture.")?;
        self.picture(
            &bytes,
            &path.file_name().unwrap_or_default().to_string_lossy(),
        )
    }
    pub fn add_files(&mut self, files: Vec<PathBuf>) -> Result<(), String> {
        for path in files.into_iter().take(40) {
            if !path.is_absolute() || !path.exists() || path.to_string_lossy().starts_with("\\\\") {
                continue;
            }
            let previous = self
                .history
                .shelf
                .iter()
                .position(|e| e.path == path)
                .map(|i| self.history.shelf.remove(i));
            let label = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            self.history.shelf.insert(
                0,
                Entry {
                    id: previous.as_ref().map_or_else(id, |e| e.id),
                    kind: Kind::File,
                    label,
                    text: String::new(),
                    path,
                    hash: 0,
                    time: chrono::Utc::now().timestamp(),
                    pinned: previous.is_some_and(|e| e.pinned),
                },
            );
        }
        retain_recent(&mut self.history.shelf, 40);
        self.save()
    }
    pub fn image_path(&self, entry: &Entry) -> Option<PathBuf> {
        valid_image_name(&entry.path).then(|| self.root.join("Images").join(&entry.path))
    }
    fn delete_managed_image(&self, entry: &Entry) {
        if let Some(path) = self.image_path(entry) {
            let _ = fs::remove_file(path);
        }
    }
    fn prune_images(&mut self) {
        sort_entries(&mut self.history.images);
        while self.history.images.iter().filter(|e| !e.pinned).count() > self.settings.image_limit {
            if let Some(entry) = self.history.images.pop() {
                self.delete_managed_image(&entry);
            }
        }
    }
    pub fn remove(&mut self, kind: Kind, item_id: u64) -> Result<(), String> {
        if self.read_only {
            return Err("History storage is unavailable; existing data was preserved.".into());
        }
        match kind {
            Kind::Image => {
                if let Some(i) = self.history.images.iter().position(|e| e.id == item_id) {
                    let e = self.history.images.remove(i);
                    self.delete_managed_image(&e);
                }
            }
            Kind::Text => self.history.clipboard.retain(|e| e.id != item_id),
            Kind::File => self.history.shelf.retain(|e| e.id != item_id), // Never delete source files.
        }
        self.save()
    }
    pub fn pin(&mut self, kind: Kind, item_id: u64) -> Result<(), String> {
        if self.read_only {
            return Err("History storage is unavailable; existing data was preserved.".into());
        }
        let entries = match kind {
            Kind::Text => &mut self.history.clipboard,
            Kind::Image => &mut self.history.images,
            Kind::File => &mut self.history.shelf,
        };
        let count = entries.iter().filter(|e| e.pinned).count();
        if let Some(entry) = entries.iter_mut().find(|e| e.id == item_id) {
            if !entry.pinned && count >= MAX_PINNED {
                return Err("You can keep up to 20 pinned items in each collection.".into());
            }
            entry.pinned = !entry.pinned;
        }
        retain_recent(&mut self.history.clipboard, 40);
        retain_recent(&mut self.history.shelf, 40);
        self.prune_images();
        self.save()
    }
    pub fn clear(&mut self, kind: Kind, include_pinned: bool) -> Result<(), String> {
        if self.read_only {
            return Err("History storage is unavailable; existing data was preserved.".into());
        }
        match kind {
            Kind::Text => self
                .history
                .clipboard
                .retain(|e| e.pinned && !include_pinned),
            Kind::File => self.history.shelf.retain(|e| e.pinned && !include_pinned),
            Kind::Image => {
                for entry in &self.history.images {
                    if !entry.pinned || include_pinned {
                        self.delete_managed_image(entry);
                    }
                }
                self.history.images.retain(|e| e.pinned && !include_pinned);
            }
        }
        self.save()
    }
}
fn id() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64
}
pub fn valid_image_name(path: &Path) -> bool {
    let mut parts = path.components();
    matches!(parts.next(), Some(Component::Normal(_)))
        && parts.next().is_none()
        && path.extension().is_some_and(|x| x == "png")
}
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let temp = path.with_extension("tmp");
    fs::write(&temp, bytes).map_err(|_| "Couldn't write local data.")?;
    fs::rename(&temp, path).map_err(|_| "Couldn't commit local data.".to_string())
}
pub fn decode_image(bytes: &[u8]) -> Result<DynamicImage, String> {
    if bytes.len() as u64 > MAX_IMAGE {
        return Err("Image exceeds 32 MiB.".into());
    }
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| "Unsupported image.")?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(12000);
    limits.max_image_height = Some(12000);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    reader
        .decode()
        .map_err(|_| "Unsupported or oversized image.".into())
}
pub fn thumbnail(bytes: &[u8]) -> Option<Pixels> {
    let img = decode_image(bytes).ok()?.thumbnail(240, 160).to_rgba8();
    Some(Pixels {
        size: [img.width() as usize, img.height() as usize],
        rgba: img.into_raw(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn expiry_preserves_pins_and_original_files_and_survives_reopen() {
        let root = std::env::temp_dir().join(format!("notch-test-expiry-{}", id()));
        let mut store = Store::open(root.clone());
        store.text("Old".into()).unwrap();
        store.history.clipboard[0].time = 1;
        store.text("Pinned old".into()).unwrap();
        let pin = store.history.clipboard[0].id;
        store.pin(Kind::Text, pin).unwrap();
        store.history.clipboard[0].time = 1;
        let original = root.join("original.txt");
        fs::write(&original, "Keep original").unwrap();
        store.add_files(vec![original.clone()]).unwrap();
        store.history.shelf[0].time = 1;
        let mut png = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            2,
            2,
            image::Rgba([1, 2, 3, 255]),
        ))
        .write_to(&mut png, ImageFormat::Png)
        .unwrap();
        store.picture(png.get_ref(), "Expired copy").unwrap();
        store.history.images[0].time = 1;
        let path = store.image_path(&store.history.images[0]).unwrap();
        store.settings.history_expiry_hours = 1;
        assert!(store.expire(10000).unwrap());
        assert_eq!(store.history.clipboard.len(), 1);
        assert!(store.history.clipboard[0].pinned);
        assert!(!path.exists());
        assert!(original.exists());
        assert_eq!(store.history.shelf.len(), 1);
        let reopened = Store::open(root.clone());
        assert_eq!(reopened.history.clipboard.len(), 1);
        assert!(reopened.history.images.is_empty());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn expiry_save_failure_keeps_the_existing_vault_and_image_files() {
        let root = std::env::temp_dir().join(format!("notch-test-expiry-failure-{}", id()));
        let mut store = Store::open(root.clone());
        store.text("Old but preserved".into()).unwrap();
        let mut png = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            2,
            2,
            image::Rgba([4, 5, 6, 255]),
        ))
        .write_to(&mut png, ImageFormat::Png)
        .unwrap();
        store
            .picture(png.get_ref(), "Preserve on save failure")
            .unwrap();
        store.history.images[0].time = 1;
        let image_path = store.image_path(&store.history.images[0]).unwrap();
        store.history.clipboard[0].time = 1;
        store.save().unwrap();
        let before = fs::read(root.join("history.enc")).unwrap();
        fs::create_dir(root.join("history.tmp")).unwrap();
        store.settings.history_expiry_hours = 1;
        assert!(store.expire(10000).is_err());
        assert_eq!(store.history.clipboard[0].text, "Old but preserved");
        assert!(image_path.exists());
        assert_eq!(fs::read(root.join("history.enc")).unwrap(), before);
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn pinned_text_survives_retention_deduplication_reopen_and_normal_clear() {
        let root = std::env::temp_dir().join(format!("notch-test-pins-{}", id()));
        let mut store = Store::open(root.clone());
        store.text("Keep this".into()).unwrap();
        let pinned_id = store.history.clipboard[0].id;
        store.pin(Kind::Text, pinned_id).unwrap();
        for i in 0..45 {
            store.text(format!("Recent {i}")).unwrap();
        }
        assert_eq!(store.history.clipboard.len(), 41);
        assert_eq!(store.history.clipboard[0].id, pinned_id);
        store.text("Keep this".into()).unwrap();
        assert_eq!(store.history.clipboard[0].id, pinned_id);
        let mut reopened = Store::open(root.clone());
        assert!(reopened.history.clipboard[0].pinned);
        reopened.clear(Kind::Text, false).unwrap();
        assert_eq!(reopened.history.clipboard.len(), 1);
        reopened.clear(Kind::Text, true).unwrap();
        assert!(reopened.history.clipboard.is_empty());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn pinned_images_and_file_references_survive_clear_without_touching_originals() {
        let root = std::env::temp_dir().join(format!("notch-test-pinned-files-{}", id()));
        let mut store = Store::open(root.clone());
        store.settings.image_limit = 5;
        let original = root.join("original.txt");
        fs::write(&original, "Preserve me").unwrap();
        store.add_files(vec![original.clone()]).unwrap();
        let file_id = store.history.shelf[0].id;
        store.pin(Kind::File, file_id).unwrap();
        store.add_files(vec![original.clone()]).unwrap();
        assert_eq!(store.history.shelf[0].id, file_id);
        assert!(store.history.shelf[0].pinned);
        for i in 0..8u8 {
            let image = image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
                2,
                2,
                image::Rgba([i * 25, 40, 70, 255]),
            ));
            let mut png = Cursor::new(Vec::new());
            image.write_to(&mut png, ImageFormat::Png).unwrap();
            store.picture(png.get_ref(), "Demo").unwrap();
            if i == 0 {
                store.pin(Kind::Image, store.history.images[0].id).unwrap();
            }
        }
        assert_eq!(store.history.images.len(), 6);
        let kept = store.image_path(&store.history.images[0]).unwrap();
        store.clear(Kind::Image, false).unwrap();
        assert_eq!(store.history.images.len(), 1);
        assert!(kept.exists());
        store.clear(Kind::File, false).unwrap();
        assert_eq!(store.history.shelf.len(), 1);
        store.clear(Kind::Image, true).unwrap();
        store.clear(Kind::File, true).unwrap();
        assert!(!kept.exists());
        assert!(original.exists());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn managed_images_cannot_escape_directory() {
        assert!(valid_image_name(Path::new("42.png")));
        assert!(!valid_image_name(Path::new("../a.png")));
        assert!(!valid_image_name(Path::new("C:\\a.png")));
        assert!(!valid_image_name(Path::new("a.jpg")));
    }
    #[test]
    fn invalid_and_large_images_are_rejected() {
        assert!(decode_image(b"not an image").is_err());
    }
    #[test]
    fn images_keep_only_latest_and_clear_managed_copies() {
        let root = std::env::temp_dir().join(format!("notch-test-images-{}", id()));
        let mut store = Store::open(root.clone());
        store.settings.image_limit = 5;
        for i in 0..6u8 {
            let img = image::RgbaImage::from_pixel(2, 2, image::Rgba([i * 20, 50, 90, 255]));
            let mut bytes = Cursor::new(Vec::new());
            image::DynamicImage::ImageRgba8(img)
                .write_to(&mut bytes, ImageFormat::Png)
                .unwrap();
            store
                .picture(bytes.get_ref(), &format!("image-{i}"))
                .unwrap();
        }
        assert_eq!(store.history.images.len(), 5);
        assert_eq!(fs::read_dir(root.join("Images")).unwrap().count(), 5);
        assert_eq!(store.history.images[0].label, "image-5");
        store.clear(Kind::Image, false).unwrap();
        assert_eq!(fs::read_dir(root.join("Images")).unwrap().count(), 0);
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn encrypted_roundtrip_and_file_shelf_safety() {
        let root = std::env::temp_dir().join(format!("notch-test-{}", id()));
        let mut store = Store::open(root.clone());
        store.text("sensitive local text".into()).unwrap();
        let encrypted = fs::read(root.join("history.enc")).unwrap();
        assert!(!encrypted.windows(20).any(|w| w == b"sensitive local text"));
        let source = root.join("original.txt");
        fs::write(&source, "keep me").unwrap();
        store.add_files(vec![source.clone()]).unwrap();
        store.clear(Kind::File, false).unwrap();
        assert!(source.exists());
        let mut settings = store.settings.clone();
        settings.floating = true;
        settings.compact_width = 320;
        settings.compact_height = 48;
        settings.panel_width = 740;
        settings.panel_height = 460;
        settings.auto_panel_height = false;
        settings.auto_hide = false;
        settings.hide_delay = 15;
        settings.reveal_width = 400;
        settings.reveal_height = 80;
        settings.clock_compact = false;
        settings.clock_expanded = false;
        settings.clock_24h = false;
        settings.clock_seconds = true;
        settings.clock_date = false;
        settings.compact_battery = false;
        store.save_settings(settings).unwrap();
        let restored = Store::open(root.clone());
        assert_eq!(restored.history.clipboard[0].text, "sensitive local text");
        assert!(restored.settings.floating);
        assert_eq!(
            (
                restored.settings.compact_width,
                restored.settings.compact_height
            ),
            (320, 48)
        );
        assert_eq!(
            (
                restored.settings.panel_width,
                restored.settings.panel_height
            ),
            (740, 460)
        );
        assert!(!restored.settings.auto_panel_height && !restored.settings.auto_hide);
        assert_eq!(restored.settings.hide_delay, 15);
        assert!(!restored.settings.clock_compact && !restored.settings.clock_expanded);
        assert!(!restored.settings.clock_24h && restored.settings.clock_seconds);
        assert!(!restored.settings.clock_date && !restored.settings.compact_battery);
        assert_eq!(
            (
                restored.settings.reveal_width,
                restored.settings.reveal_height
            ),
            (400, 80)
        );
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn unreadable_history_is_never_overwritten() {
        let root = std::env::temp_dir().join(format!("notch-test-corrupt-{}", id()));
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("history.enc"), b"unreadable preserved bytes").unwrap();
        let mut store = Store::open(root.clone());
        assert!(store.read_only);
        store.text("new copy".into()).unwrap();
        assert_eq!(
            fs::read(root.join("history.enc")).unwrap(),
            b"unreadable preserved bytes"
        );
        fs::remove_dir_all(root).unwrap();
    }
}
