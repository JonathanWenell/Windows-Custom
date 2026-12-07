//! Small, encrypted local notes. A single background writer preserves save order.
use egui::{Color32, RichText, vec2};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::mpsc,
    time::{Duration, Instant},
};
#[derive(Clone, Serialize, Deserialize)]
pub struct Item {
    pub text: String,
    pub done: bool,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Note {
    pub id: u64,
    pub title: String,
    pub text: String,
    pub pinned: bool,
    pub updated: i64,
    #[serde(default)]
    pub items: Vec<Item>,
    #[serde(default)]
    pub deleted: bool,
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Book {
    pub notes: Vec<Note>,
}
pub(crate) fn load(root: &Path) -> Result<Book, String> {
    let path = root.join("Notes/notes.enc");
    if !path.exists() {
        return Ok(Book::default());
    }
    if std::fs::metadata(&path)
        .map_err(|_| "Couldn't read notes.")?
        .len()
        > 3 * 1024 * 1024
    {
        return Err("Notes exceed the size limit; the original file was kept.".into());
    }
    let bytes = std::fs::read(path).map_err(|_| "Couldn't read notes.")?;
    let plain = zeroize::Zeroizing::new(
        crate::platform::unprotect(&bytes)
            .map_err(|_| "This Windows user can't unlock the notes.")?,
    );
    let book: Book = serde_json::from_slice(&plain)
        .map_err(|_| "Notes couldn't be opened; the original file was kept.")?;
    if book.notes.len() > 128
        || book.notes.iter().any(|n| {
            n.text.chars().count() > 65536
                || n.title.len() > 1024
                || n.items.len() > 1000
                || n.items.iter().any(|i| i.text.chars().count() > 2048)
        })
    {
        return Err("Notes exceed the size limit; the original file was kept.".into());
    }
    Ok(book)
}
fn save(root: &Path, book: &Book) -> Result<(), String> {
    let bytes =
        zeroize::Zeroizing::new(serde_json::to_vec(book).map_err(|_| "Couldn't encode notes.")?);
    if book.notes.len() > 128 || bytes.len() > 2 * 1024 * 1024 {
        return Err("Notes are full. Remove old notes before saving more.".into());
    }
    let protected =
        crate::platform::protect(&bytes).map_err(|_| "Windows couldn't protect these notes.")?;
    std::fs::create_dir_all(root.join("Notes")).map_err(|_| "Couldn't create the notes folder.")?;
    crate::store::atomic_write(&root.join("Notes/notes.enc"), &protected)
}
pub struct Notes {
    pub book: Book,
    pub selected: Option<u64>,
    pub error: String,
    pub trash: bool,
    pub browse: bool,
    readonly: bool,
    revision: u64,
    saved: u64,
    pending: bool,
    changed: Instant,
    tx: mpsc::Sender<(u64, Book)>,
    rx: mpsc::Receiver<(u64, Result<(), String>)>,
    new_items: std::collections::HashMap<u64, String>,
    confirm_empty: bool,
    pub search: String,
    search_cache: Option<(u64, String, bool, Vec<u64>)>,
    focus_search: bool,
    focus_title: bool,
}
impl Notes {
    pub fn new(root: PathBuf, ctx: egui::Context) -> Self {
        let (book, error, readonly) = match load(&root) {
            Ok(b) => (b, String::new(), false),
            Err(e) => (Book::default(), e, true),
        };
        let selected = book.notes.iter().find(|n| !n.deleted).map(|n| n.id);
        let (tx, rx_work) = mpsc::channel::<(u64, Book)>();
        let (tx_done, rx) = mpsc::channel();
        std::thread::spawn(move || {
            while let Ok((revision, book)) = rx_work.recv() {
                let result = save(&root, &book);
                let _ = tx_done.send((revision, result));
                ctx.request_repaint();
            }
        });
        Self {
            book,
            selected,
            error,
            readonly,
            trash: false,
            browse: true,
            revision: 0,
            saved: 0,
            pending: false,
            changed: Instant::now(),
            tx,
            rx,
            new_items: Default::default(),
            confirm_empty: false,
            search: String::new(),
            search_cache: None,
            focus_search: false,
            focus_title: false,
        }
    }
    fn touch(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        self.changed = Instant::now();
        self.error.clear();
    }
    pub fn add(&mut self) {
        if self.readonly {
            return;
        }
        if self.book.notes.len() >= 128 {
            self.error = "Keep at most 128 notes, including deleted notes.".into();
            return;
        }
        let id = self
            .book
            .notes
            .iter()
            .map(|n| n.id)
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        self.book.notes.push(Note {
            id,
            title: String::new(),
            text: String::new(),
            pinned: false,
            updated: chrono::Utc::now().timestamp(),
            items: vec![],
            deleted: false,
        });
        self.selected = Some(id);
        self.trash = false;
        self.browse = false;
        self.search.clear();
        self.focus_title = true;
        self.touch();
    }
    pub fn tick(&mut self, ctx: &egui::Context) {
        while let Ok((revision, result)) = self.rx.try_recv() {
            self.pending = false;
            match result {
                Ok(()) => {
                    self.saved = self.saved.max(revision);
                    self.error.clear();
                }
                Err(e) => self.error = e,
            }
        }
        if !self.readonly && !self.pending && self.revision > self.saved && self.error.is_empty() {
            if self.changed.elapsed() >= Duration::from_millis(500) {
                self.pending = self.tx.send((self.revision, self.book.clone())).is_ok();
                if !self.pending {
                    self.error = "The notes writer is unavailable.".into();
                }
            } else {
                ctx.request_repaint_after(Duration::from_millis(500));
            }
        }
    }
    pub fn flush(&mut self) {
        if self.readonly || self.revision == self.saved {
            return;
        }
        let revision = self.revision;
        if self.tx.send((revision, self.book.clone())).is_err() {
            return;
        }
        let until = Instant::now() + Duration::from_secs(3);
        while Instant::now() < until {
            match self.rx.recv_timeout(Duration::from_millis(100)) {
                Ok((rev, Ok(()))) => {
                    self.saved = self.saved.max(rev);
                    if rev >= revision {
                        break;
                    }
                }
                Ok((_, Err(e))) => {
                    self.error = e;
                    break;
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(_) => {}
            }
        }
    }
    pub fn glance(&self) -> Option<&Note> {
        self.book
            .notes
            .iter()
            .filter(|n| !n.deleted)
            .max_by_key(|n| (n.pinned, n.updated))
    }
    pub fn open_glance(&mut self) {
        self.selected = self.glance().map(|n| n.id);
        self.trash = false;
        self.browse = false;
        self.search.clear();
    }
    fn matching(&mut self) -> Vec<u64> {
        if let Some((revision, query, trash, ids)) = &self.search_cache {
            if *revision == self.revision && query == &self.search && *trash == self.trash {
                return ids.clone();
            }
        }
        let query = self.search.trim().to_lowercase();
        let ids: Vec<_> = self
            .book
            .notes
            .iter()
            .filter(|n| n.deleted == self.trash)
            .filter(|n| {
                query.is_empty()
                    || n.title.to_lowercase().contains(&query)
                    || n.text.to_lowercase().contains(&query)
                    || n.items
                        .iter()
                        .any(|i| i.text.to_lowercase().contains(&query))
            })
            .map(|n| n.id)
            .collect();
        self.search_cache = Some((self.revision, self.search.clone(), self.trash, ids.clone()));
        ids
    }
}
include!("notes_view.rs");
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn narrow_browser_opens_a_note_and_back_keeps_its_contents() {
        let ctx = egui::Context::default();
        let root = std::env::temp_dir().join(format!("notch-note-nav-{}", std::process::id()));
        let mut notes = Notes::new(root.clone(), ctx.clone());
        notes.add();
        notes.book.notes[0].text = "Keep this draft".into();
        let id = notes.selected.unwrap();
        notes.browse = true;
        fn frame(ctx: &egui::Context, notes: &mut Notes, time: f64, events: Vec<egui::Event>) {
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        vec2(480., 600.),
                    )),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| notes.show(ui, true));
                },
            );
        }
        fn press(at: egui::Pos2, pressed: bool) -> Vec<egui::Event> {
            vec![
                egui::Event::PointerMoved(at),
                egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]
        }
        frame(&ctx, &mut notes, 0., vec![]);
        let row = ctx
            .data(|d| d.get_temp::<egui::Rect>(egui::Id::new(("note-row-test", id))))
            .unwrap();
        frame(&ctx, &mut notes, 0.1, press(row.center(), true));
        frame(&ctx, &mut notes, 0.2, press(row.center(), false));
        assert!(!notes.browse);
        frame(&ctx, &mut notes, 0.3, vec![]);
        let back = ctx
            .data(|d| d.get_temp::<egui::Rect>(egui::Id::new("note-back-test")))
            .unwrap();
        frame(&ctx, &mut notes, 0.4, press(back.center(), true));
        frame(&ctx, &mut notes, 0.5, press(back.center(), false));
        assert!(notes.browse);
        assert_eq!(notes.book.notes[0].text, "Keep this draft");
        notes.flush();
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn notes_render_search_and_focus_inside_a_real_egui_frame() {
        let ctx = egui::Context::default();
        let root = std::env::temp_dir().join(format!("notch-notes-frame-{}", std::process::id()));
        let mut notes = Notes::new(root.clone(), ctx.clone());
        notes.add();
        notes.book.notes[0].title = "First note".into();
        notes.touch();
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    vec2(480., 600.),
                )),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| notes.show(ui, true));
            },
        );
        assert_eq!(notes.selected, Some(notes.book.notes[0].id));
        assert!(!notes.focus_title);
        notes.flush();
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn searching_checks_body_and_checklists_and_home_opens_the_pinned_note() {
        let root = std::env::temp_dir().join(format!("notch-notes-find-{}", std::process::id()));
        let mut notes = Notes::new(root.clone(), egui::Context::default());
        notes.add();
        let pinned = notes.selected.unwrap();
        notes.book.notes[0].title = "Pinned".into();
        notes.book.notes[0].pinned = true;
        notes.book.notes[0].items.push(Item {
            text: "Ångström review".into(),
            done: false,
        });
        notes.add();
        notes.book.notes[1].text = "Draft for the release".into();
        notes.touch();
        notes.search = "ÅNGSTRÖM".into();
        assert_eq!(notes.matching(), vec![pinned]);
        notes.search = "draft".into();
        assert_eq!(notes.matching(), vec![notes.book.notes[1].id]);
        notes.book.notes[1].deleted = true;
        notes.touch();
        assert!(notes.matching().is_empty());
        notes.trash = true;
        assert_eq!(notes.matching(), vec![notes.book.notes[1].id]);
        notes.open_glance();
        assert!(!notes.trash && notes.search.is_empty());
        assert_eq!(notes.selected, Some(pinned));
        notes.flush();
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn notes_roundtrip_protects_text_and_preserves_checklists_and_pins() {
        let root = std::env::temp_dir().join(format!("notch-notes-{}", std::process::id()));
        let b = Book {
            notes: vec![Note {
                id: 1,
                title: "Private note".into(),
                text: "private-note-content-778899".into(),
                pinned: true,
                updated: 1,
                items: vec![Item {
                    text: "Check this".into(),
                    done: true,
                }],
                deleted: false,
            }],
        };
        save(&root, &b).unwrap();
        let bytes = std::fs::read(root.join("Notes/notes.enc")).unwrap();
        assert!(!bytes.windows(12).any(|s| s == b"private-note"));
        let loaded = load(&root).unwrap();
        assert!(loaded.notes[0].pinned && loaded.notes[0].items[0].done);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn failed_load_is_readonly_and_keeps_the_original_file() {
        let root = std::env::temp_dir().join(format!("notch-notes-bad-{}", std::process::id()));
        std::fs::create_dir_all(root.join("Notes")).unwrap();
        std::fs::write(root.join("Notes/notes.enc"), "broken original").unwrap();
        let mut n = Notes::new(root.clone(), egui::Context::default());
        n.add();
        n.flush();
        assert!(n.book.notes.is_empty());
        assert_eq!(
            std::fs::read(root.join("Notes/notes.enc")).unwrap(),
            b"broken original"
        );
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn closing_flushes_the_latest_revision_after_an_older_save() {
        let root = std::env::temp_dir().join(format!("notch-notes-flush-{}", std::process::id()));
        let mut n = Notes::new(root.clone(), egui::Context::default());
        n.add();
        n.book.notes[0].text = "First".into();
        n.tx.send((n.revision, n.book.clone())).unwrap();
        n.book.notes[0].text = "Latest".into();
        n.touch();
        n.flush();
        assert_eq!(load(&root).unwrap().notes[0].text, "Latest");
        std::fs::remove_dir_all(root).unwrap();
    }
}
