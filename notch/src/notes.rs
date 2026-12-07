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
    pub fn show(&mut self, ui: &mut egui::Ui, preview: bool) {
        if ui.available_height() < 350. {
            egui::ScrollArea::vertical()
                .id_salt("notes-short-pane")
                .max_height(ui.available_height().max(0.))
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    let (r, _) = ui.allocate_exact_size(
                        vec2(ui.available_width(), 480.),
                        egui::Sense::hover(),
                    );
                    let mut body = crate::ai_chat_ui::child(ui, r, "notes-short-body");
                    self.show(&mut body, preview);
                });
            return;
        }
        ui.visuals_mut().widgets.inactive.corner_radius = egui::CornerRadius::same(7);
        ui.visuals_mut().widgets.hovered.corner_radius = egui::CornerRadius::same(7);
        ui.visuals_mut().widgets.active.corner_radius = egui::CornerRadius::same(7);
        self.tick(ui.ctx());
        let bounds = ui.available_rect_before_wrap();
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::N)) {
            self.add();
        }
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::F)) {
            self.focus_search = true;
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new("Quick Notes").size(18.).strong());
            if ui
                .add_enabled(!self.readonly, egui::Button::new("+ New"))
                .clicked()
            {
                self.add();
            }
            ui.menu_button("More", |ui| {
                ui.checkbox(&mut self.trash, "Recently deleted");
                if !self.readonly
                    && self.book.notes.iter().any(|n| n.deleted)
                    && ui.button("Empty recently deleted…").clicked()
                {
                    self.confirm_empty = true;
                    ui.close();
                }
                if !self.readonly && !self.error.is_empty() && ui.button("Retry saving").clicked() {
                    self.error.clear();
                    ui.close();
                }
            });
            let status = if !self.error.is_empty() {
                "Couldn't save"
            } else if self.revision > self.saved {
                "Saving…"
            } else {
                "Saved on this PC"
            };
            ui.label(
                RichText::new("•")
                    .size(14.)
                    .color(if self.error.is_empty() {
                        Color32::from_gray(110)
                    } else {
                        Color32::from_rgb(220, 172, 111)
                    }),
            )
            .on_hover_text(status);
        });
        ui.add_space(10.);
        let search = ui.add(
            egui::TextEdit::singleline(&mut self.search)
                .id_salt("notes-find")
                .hint_text("Find a note…")
                .char_limit(128)
                .desired_width((ui.available_width() - 12.).max(60.))
                .margin(vec2(6., 5.)),
        );
        if self.focus_search {
            search.request_focus();
            self.focus_search = false;
        }
        let search_focused = search.has_focus();
        ui.ctx()
            .data_mut(|d| d.insert_temp(egui::Id::new("notes-search-focused"), search_focused));
        if search.has_focus()
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.search.clear();
            search.surrender_focus();
        }
        let search_changed = search.changed();
        ui.add_space(8.);
        if self.confirm_empty {
            ui.horizontal_wrapped(|ui| {
                ui.label("Permanently remove deleted notes?");
                if ui.button("Remove").clicked() {
                    self.book.notes.retain(|n| !n.deleted);
                    self.confirm_empty = false;
                    self.touch();
                }
                if ui.button("Cancel").clicked() {
                    self.confirm_empty = false;
                }
            });
        }
        if !self.error.is_empty() {
            ui.add(
                egui::Label::new(
                    RichText::new(&self.error)
                        .size(12.)
                        .color(Color32::from_rgb(220, 172, 111)),
                )
                .wrap(),
            );
        }
        let content = ui.available_rect_before_wrap();
        let matches = self.matching();
        let mut rows: Vec<_> = self
            .book
            .notes
            .iter()
            .filter(|n| matches.contains(&n.id))
            .map(|n| {
                (
                    n.id,
                    n.pinned,
                    n.updated,
                    if n.title.is_empty() {
                        "Untitled note".into()
                    } else {
                        n.title.clone()
                    },
                )
            })
            .collect();
        rows.sort_by_key(|n| (std::cmp::Reverse(n.1), std::cmp::Reverse(n.2)));
        let side = content.width() >= 620.;
        let editor = if side {
            let r = egui::Rect::from_min_size(content.min, vec2(180., content.height()));
            let mut list = crate::ai_chat_ui::child(ui, r, "notes-list");
            egui::ScrollArea::vertical()
                .id_salt("notes-scroll")
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(&mut list, |ui| {
                    for (id, pinned, _, title) in &rows {
                        if crate::ai_workspace::chat_row(
                            ui,
                            &format!("{}{}", if *pinned { "• " } else { "" }, title),
                            self.selected == Some(*id),
                        )
                        .clicked()
                        {
                            self.selected = Some(*id);
                        }
                    }
                });
            egui::Rect::from_min_max(content.min + vec2(196., 0.), content.max)
        } else {
            egui::ComboBox::from_id_salt("note-selection")
                .selected_text(
                    rows.iter()
                        .find(|n| Some(n.0) == self.selected)
                        .map(|n| n.3.as_str())
                        .unwrap_or("Choose a note"),
                )
                .width((content.width() - 12.).max(60.))
                .show_ui(ui, |ui| {
                    for (id, _, _, title) in &rows {
                        ui.selectable_value(&mut self.selected, Some(*id), title);
                    }
                });
            ui.available_rect_before_wrap()
        };
        if search_changed
            || !self
                .book
                .notes
                .iter()
                .any(|n| Some(n.id) == self.selected && n.deleted == self.trash)
        {
            self.selected = rows.first().map(|n| n.0);
        }
        let Some(index) = self
            .book
            .notes
            .iter()
            .position(|n| Some(n.id) == self.selected)
        else {
            ui.painter().text(
                editor.center(),
                egui::Align2::CENTER_CENTER,
                if !self.search.trim().is_empty() {
                    "No matching notes"
                } else if self.trash {
                    "No deleted notes"
                } else {
                    "A little space for your next thought."
                },
                egui::FontId::proportional(17.),
                Color32::from_gray(160),
            );
            ui.advance_cursor_after_rect(bounds);
            return;
        };
        let mut pane = crate::ai_chat_ui::child(ui, editor, "note-editor");
        let note = &mut self.book.notes[index];
        let mut changed = false;
        pane.add_enabled_ui(!self.readonly, |ui| {
            ui.horizontal(|ui| {
                let title = ui.add(
                    egui::TextEdit::singleline(&mut note.title)
                        .id_salt(("note-title", note.id))
                        .hint_text("Untitled note")
                        .char_limit(180)
                        .font(egui::FontId::proportional(19.))
                        .frame(false)
                        .margin(vec2(0., 0.))
                        .desired_width((ui.available_width() - 112.).max(70.)),
                );
                changed |= title.changed();
                if self.focus_title {
                    title.request_focus();
                    self.focus_title = false;
                }
                if ui.selectable_label(note.pinned, "Pin").clicked() {
                    note.pinned = !note.pinned;
                    changed = true;
                }
                if ui
                    .button(if note.deleted { "Restore" } else { "Delete" })
                    .clicked()
                {
                    note.deleted = !note.deleted;
                    if !note.deleted {
                        self.trash = false;
                    }
                    changed = true;
                }
            });
            ui.add_space(8.);
            if note.deleted {
                ui.label(
                    RichText::new("Restore this note to edit it.").color(Color32::from_gray(155)),
                );
                return;
            }
            let remaining = ui.available_height();
            let input_height = (remaining - 100. - (note.items.len().min(4) as f32) * 28.)
                .max(90.)
                .min(remaining.max(1.));
            egui::ScrollArea::vertical()
                .id_salt(("note-text", note.id))
                .max_height(input_height)
                .auto_shrink([false, true])
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    changed |= ui
                        .add(
                            egui::TextEdit::multiline(&mut note.text)
                                .id_salt(("note-body", note.id))
                                .hint_text("Write something…")
                                .char_limit(65536)
                                .desired_width(ui.available_width())
                                .desired_rows(3)
                                .font(egui::FontId::proportional(15.))
                                .frame(false)
                                .margin(vec2(0., 0.)),
                        )
                        .changed();
                });
            ui.add_space(8.);
            egui::ScrollArea::vertical()
                .id_salt(("note-checklist", note.id))
                .max_height((ui.available_height() - 34.).max(0.))
                .min_scrolled_height(0.)
                .auto_shrink([false, true])
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    let mut remove = None;
                    for (i, item) in note.items.iter_mut().enumerate() {
                        ui.push_id(i, |ui| {
                            ui.horizontal(|ui| {
                                changed |= ui.checkbox(&mut item.done, "").changed();
                                changed |= ui
                                    .add(
                                        egui::TextEdit::singleline(&mut item.text)
                                            .text_color(if item.done {
                                                Color32::from_gray(135)
                                            } else {
                                                Color32::from_gray(232)
                                            })
                                            .char_limit(2048)
                                            .desired_width((ui.available_width() - 40.).max(20.))
                                            .frame(false)
                                            .margin(vec2(0., 0.)),
                                    )
                                    .changed();
                                if ui.small_button("×").clicked() {
                                    remove = Some(i);
                                }
                            });
                        });
                    }
                    if let Some(i) = remove {
                        note.items.remove(i);
                        changed = true;
                    }
                });
            ui.horizontal(|ui| {
                let draft = self.new_items.entry(note.id).or_default();
                let field = ui.add(
                    egui::TextEdit::singleline(draft)
                        .hint_text("Add a checklist item")
                        .char_limit(2048)
                        .desired_width((ui.available_width() - 58.).max(30.))
                        .margin(vec2(6., 4.)),
                );
                if (ui.button("+").clicked()
                    || (field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))))
                    && !draft.trim().is_empty()
                    && note.items.len() < 1000
                {
                    note.items.push(Item {
                        text: draft.trim().to_owned(),
                        done: false,
                    });
                    draft.clear();
                    changed = true;
                    field.request_focus();
                }
            });
        });
        if changed {
            note.updated = chrono::Utc::now().timestamp();
            if !preview {
                self.touch();
            }
        }
        ui.advance_cursor_after_rect(bounds);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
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
