impl Notes {
    fn search_ui(&mut self, ui: &mut egui::Ui) -> bool {
        let field = ui.add(
            egui::TextEdit::singleline(&mut self.search)
                .id_salt("notes-find")
                .hint_text("Search notes")
                .char_limit(128)
                .desired_width((ui.available_width() - 16.).max(40.))
                .margin(vec2(8., 6.))
                .font(egui::FontId::proportional(14.)),
        );
        if self.focus_search {
            field.request_focus();
            self.focus_search = false;
        }
        let focused = field.has_focus();
        ui.ctx()
            .data_mut(|d| d.insert_temp(egui::Id::new("notes-search-focused"), focused));
        let mut changed = field.changed();
        if focused && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.search.clear();
            field.surrender_focus();
            changed = true;
        }
        ui.add_space(10.);
        changed
    }
    fn note_row(ui: &mut egui::Ui, note: &Note, selected: bool) -> egui::Response {
        use crate::utility_ui as look;
        let (r, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), 68.), egui::Sense::click());
        if selected || response.hovered() {
            ui.painter().rect_filled(
                r,
                9,
                Color32::from_gray(if response.is_pointer_button_down_on() {
                    30
                } else if selected {
                    22
                } else {
                    14
                }),
            );
        }
        if selected {
            ui.painter().rect_filled(
                egui::Rect::from_min_size(r.min + vec2(0., 13.), vec2(2., 42.)),
                1,
                look::ACCENT,
            );
        }
        let title = if note.title.trim().is_empty() {
            "Untitled note"
        } else {
            note.title.as_str()
        };
        let title_rect = egui::Rect::from_min_size(
            r.min + vec2(12., 9.),
            vec2(
                (r.width() - if note.pinned { 42. } else { 24. }).max(1.),
                23.,
            ),
        );
        look::label(ui, title_rect, title, 15., look::TEXT);
        if note.pinned {
            look::draw(
                ui,
                egui::Rect::from_min_size(r.right_top() + vec2(-29., 9.), vec2(20., 20.)),
                look::Icon::Pin,
                look::MUTED,
            );
        }
        let preview = note
            .text
            .lines()
            .find(|l| !l.trim().is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| {
                if note.items.is_empty() {
                    "Empty note".into()
                } else {
                    format!(
                        "{} of {} completed",
                        note.items.iter().filter(|i| i.done).count(),
                        note.items.len()
                    )
                }
            });
        look::label(
            ui,
            egui::Rect::from_min_size(r.min + vec2(12., 34.), vec2((r.width() - 24.).max(1.), 22.)),
            &preview,
            13.,
            look::MUTED,
        );
        crate::polish::focus(ui, &response, 9.);
        #[cfg(test)]
        ui.ctx()
            .data_mut(|d| d.insert_temp(egui::Id::new(("note-row-test", note.id)), r));
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, title));
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    }
    fn list_ui(&mut self, ui: &mut egui::Ui, rows: &[u64]) {
        use crate::utility_ui as look;
        egui::ScrollArea::vertical()
            .id_salt("notes-browser")
            .max_height(ui.available_height())
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                let mut last = None;
                for id in rows {
                    let Some(note) = self.book.notes.iter().find(|n| n.id == *id) else {
                        continue;
                    };
                    if last != Some(note.pinned) {
                        if last.is_some() {
                            ui.add_space(12.);
                        }
                        look::section(
                            ui,
                            if self.trash {
                                "Recently deleted"
                            } else if note.pinned {
                                "Pinned"
                            } else {
                                "Notes"
                            },
                            0,
                        );
                        last = Some(note.pinned);
                    }
                    if ui
                        .push_id(*id, |ui| {
                            Self::note_row(ui, note, self.selected == Some(*id))
                        })
                        .inner
                        .clicked()
                    {
                        self.selected = Some(*id);
                        self.browse = false;
                        ui.ctx().request_repaint();
                    }
                    ui.add_space(3.);
                }
            });
    }
    pub fn show(&mut self, ui: &mut egui::Ui, preview: bool) {
        use crate::utility_ui as look;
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
        self.tick(ui.ctx());
        let bounds = ui.available_rect_before_wrap();
        let wide = bounds.width() >= 640.;
        ui.ctx()
            .data_mut(|d| d.insert_temp(egui::Id::new("notes-search-focused"), false));
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::N)) {
            self.add();
        }
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::F)) {
            self.browse = true;
            self.focus_search = true;
        }
        ui.horizontal(|ui| {
            if !wide && !self.browse {
                let back = look::icon_button(ui, look::Icon::Back, true, false, "All notes");
                #[cfg(test)]
                ui.ctx()
                    .data_mut(|d| d.insert_temp(egui::Id::new("note-back-test"), back.rect));
                if back.clicked() {
                    self.browse = true;
                }
            }
            ui.label(
                RichText::new(if self.trash {
                    "Recently deleted"
                } else {
                    "Notes"
                })
                .size(18.)
                .strong(),
            );
            let status = if !self.error.is_empty() {
                "Couldn't save"
            } else if self.revision > self.saved {
                "Saving…"
            } else {
                "Saved on this PC"
            };
            let (r, response) = ui.allocate_exact_size(vec2(12., 20.), egui::Sense::hover());
            ui.painter().circle_filled(
                r.center(),
                2.5,
                if !self.error.is_empty() {
                    Color32::from_rgb(220, 172, 111)
                } else {
                    Color32::from_gray(if self.pending { 170 } else { 90 })
                },
            );
            response.on_hover_text(status);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let more = look::icon_button(ui, look::Icon::More, true, false, "Notes options");
                egui::Popup::menu(&more).show(|ui| {
                    if ui.checkbox(&mut self.trash, "Recently deleted").changed() {
                        self.browse = true;
                    }
                    if !self.readonly
                        && self.book.notes.iter().any(|n| n.deleted)
                        && ui.button("Empty recently deleted…").clicked()
                    {
                        self.confirm_empty = true;
                        ui.close();
                    }
                    if !self.readonly
                        && !self.error.is_empty()
                        && ui.button("Retry saving").clicked()
                    {
                        self.error.clear();
                        ui.close();
                    }
                });
                if look::icon_button(
                    ui,
                    look::Icon::Plus,
                    !self.readonly,
                    false,
                    "New note · Ctrl+N",
                )
                .clicked()
                {
                    self.add();
                }
            });
        });
        ui.add_space(12.);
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
        let editor = if wide {
            let list_rect = egui::Rect::from_min_size(content.min, vec2(210., content.height()));
            let mut list = crate::ai_chat_ui::child(ui, list_rect, "notes-left");
            let search_changed = self.search_ui(&mut list);
            let mut rows = self.matching();
            rows.sort_by_key(|id| {
                self.book
                    .notes
                    .iter()
                    .find(|n| n.id == *id)
                    .map(|n| (std::cmp::Reverse(n.pinned), std::cmp::Reverse(n.updated)))
            });
            self.list_ui(&mut list, &rows);
            let x = content.left() + 225.;
            ui.painter().line_segment(
                [
                    egui::pos2(x, content.top()),
                    egui::pos2(x, content.bottom()),
                ],
                egui::Stroke::new(1_f32, Color32::from_gray(25)),
            );
            if search_changed
                || !self
                    .book
                    .notes
                    .iter()
                    .any(|n| Some(n.id) == self.selected && n.deleted == self.trash)
            {
                self.selected = rows.first().copied();
            }
            egui::Rect::from_min_max(content.min + vec2(244., 0.), content.max)
        } else if self.browse {
            let mut browser = crate::ai_chat_ui::child(ui, content, "notes-full-list");
            self.search_ui(&mut browser);
            let mut rows = self.matching();
            rows.sort_by_key(|id| {
                self.book
                    .notes
                    .iter()
                    .find(|n| n.id == *id)
                    .map(|n| (std::cmp::Reverse(n.pinned), std::cmp::Reverse(n.updated)))
            });
            if rows.is_empty() {
                look::empty(
                    &mut browser,
                    content,
                    look::Icon::Note,
                    if self.search.is_empty() {
                        if self.trash {
                            "No deleted notes"
                        } else {
                            "No notes yet"
                        }
                    } else {
                        "No matching notes"
                    },
                    if self.search.is_empty() {
                        "Create a note with + or Ctrl+N"
                    } else {
                        "Try another word"
                    },
                );
            } else {
                self.list_ui(&mut browser, &rows);
            }
            ui.advance_cursor_after_rect(bounds);
            return;
        } else {
            content
        };
        let Some(index) = self
            .book
            .notes
            .iter()
            .position(|n| Some(n.id) == self.selected && n.deleted == self.trash)
        else {
            look::empty(
                ui,
                editor,
                look::Icon::Note,
                "No note selected",
                "Create a note with + or Ctrl+N",
            );
            if !wide {
                self.browse = true;
                ui.ctx().request_repaint();
            }
            ui.advance_cursor_after_rect(bounds);
            return;
        };
        let editor = crate::ai_chat_ui::column(editor);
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
                        .font(egui::FontId::proportional(22.))
                        .frame(false)
                        .margin(vec2(0., 3.))
                        .desired_width((ui.available_width() - 76.).max(40.)),
                );
                changed |= title.changed();
                if self.focus_title {
                    title.request_focus();
                    self.focus_title = false;
                }
                if look::icon_button(
                    ui,
                    look::Icon::Pin,
                    !note.deleted,
                    note.pinned,
                    if note.pinned {
                        "Unpin note"
                    } else {
                        "Pin note"
                    },
                )
                .clicked()
                {
                    note.pinned = !note.pinned;
                    changed = true;
                }
                let more = look::icon_button(ui, look::Icon::More, true, false, "Note actions");
                egui::Popup::menu(&more).show(|ui| {
                    if ui
                        .button(if note.deleted {
                            "Restore note"
                        } else {
                            "Move to recently deleted"
                        })
                        .clicked()
                    {
                        note.deleted = !note.deleted;
                        if note.deleted {
                            self.browse = true;
                        }
                        if !note.deleted {
                            self.trash = false;
                        }
                        changed = true;
                        ui.close();
                    }
                });
            });
            ui.add_space(10.);
            if note.deleted {
                ui.label(
                    RichText::new("Restore this note to edit it.")
                        .size(14.)
                        .color(look::MUTED),
                );
                return;
            }
            let area = ui.available_rect_before_wrap();
            let scroll = egui::Rect::from_min_max(
                area.min,
                egui::pos2(area.right(), (area.bottom() - 44.).max(area.top())),
            );
            let mut body = crate::ai_chat_ui::child(ui, scroll, ("note-content", note.id));
            egui::ScrollArea::vertical()
                .id_salt(("note-content-scroll", note.id))
                .max_height(scroll.height())
                .min_scrolled_height(0.)
                .auto_shrink([false, false])
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(&mut body, |ui| {
                    changed |= ui
                        .add(
                            egui::TextEdit::multiline(&mut note.text)
                                .id_salt(("note-body", note.id))
                                .hint_text("Write something…")
                                .char_limit(65536)
                                .desired_width(ui.available_width())
                                .desired_rows(3)
                                .font(egui::FontId::proportional(16.))
                                .frame(false)
                                .margin(vec2(0., 0.)),
                        )
                        .changed();
                    ui.add_space(16.);
                    let mut remove = None;
                    for (i, item) in note.items.iter_mut().enumerate() {
                        ui.push_id(i, |ui| {
                            ui.horizontal(|ui| {
                                changed |= ui.checkbox(&mut item.done, "").changed();
                                changed |= ui
                                    .add(
                                        egui::TextEdit::singleline(&mut item.text)
                                            .font(egui::FontId::proportional(15.))
                                            .text_color(if item.done {
                                                Color32::from_gray(132)
                                            } else {
                                                look::TEXT
                                            })
                                            .char_limit(2048)
                                            .desired_width((ui.available_width() - 40.).max(20.))
                                            .frame(false)
                                            .margin(vec2(0., 4.)),
                                    )
                                    .changed();
                                if look::icon_button(
                                    ui,
                                    look::Icon::Close,
                                    true,
                                    false,
                                    "Remove checklist item",
                                )
                                .clicked()
                                {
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
            let footer =
                egui::Rect::from_min_max(egui::pos2(area.left(), scroll.bottom() + 8.), area.max);
            let mut footer = crate::ai_chat_ui::child(ui, footer, "note-new-item");
            look::rule(&mut footer);
            footer.add_space(4.);
            footer.horizontal(|ui| {
                let draft = self.new_items.entry(note.id).or_default();
                let field = ui.add(
                    egui::TextEdit::singleline(draft)
                        .hint_text("New checklist item")
                        .font(egui::FontId::proportional(14.))
                        .char_limit(2048)
                        .desired_width((ui.available_width() - 46.).max(20.))
                        .frame(false)
                        .margin(vec2(0., 5.)),
                );
                let ready = !draft.trim().is_empty() && note.items.len() < 1000;
                if (look::icon_button(
                    ui,
                    look::Icon::Plus,
                    ready,
                    false,
                    "Add checklist item · Enter",
                )
                .clicked()
                    || ((field.has_focus() || field.lost_focus())
                        && ui.input(|i| i.key_pressed(egui::Key::Enter))))
                    && ready
                {
                    note.items.push(Item {
                        text: draft.trim().into(),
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
