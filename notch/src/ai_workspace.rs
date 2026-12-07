use crate::{
    ai::*,
    ai_chat_ui::{self as chat_ui, Icon},
};
use egui::{Color32, Rect, RichText, pos2, vec2};
const MUTED: Color32 = Color32::from_rgb(151, 151, 158);
fn provider_tabs(ui: &mut egui::Ui, panel: &mut Panel, prefs: &mut Preferences) {
    let old = prefs.provider;
    ui.add_enabled_ui(!panel.busy(), |ui| {
        ui.horizontal(|ui| {
            for provider in Provider::ALL {
                let label = if provider == Provider::Local {
                    "Local"
                } else {
                    provider.label()
                };
                ui.selectable_value(
                    &mut prefs.provider,
                    provider,
                    RichText::new(label).size(12.),
                );
            }
        });
    });
    if old != prefs.provider {
        panel.provider_changed();
    }
}
pub fn conversation_text(panel: &Panel, prefs: &Preferences) -> String {
    if let Some(view) = &panel.local_view {
        return crate::ai_content::conversation(
            view.messages.iter().enumerate().map(|(i, m)| {
                (
                    if view.progress.get(i) == Some(&true) {
                        "progress"
                    } else {
                        m.role
                    },
                    m.content.as_str(),
                )
            }),
            view.chat.provider,
        );
    }
    if let Some(chat) = panel
        .archives
        .iter()
        .find(|c| Some(c.id) == panel.archive_view)
    {
        return crate::ai_content::conversation(
            chat.messages
                .iter()
                .map(|m| (m.role.as_str(), m.content.as_str())),
            chat.provider,
        );
    }
    crate::ai_content::conversation(
        panel.conversations[prefs.provider.index()]
            .messages
            .iter()
            .map(|m| (m.role, m.content.as_str())),
        prefs.provider,
    )
}
pub fn model_picker(ui: &mut egui::Ui, panel: &Panel, prefs: &mut Preferences) {
    let session = &panel.conversations[prefs.provider.index()];
    let mut models = session.models.clone();
    if models.is_empty() && prefs.provider == Provider::Claude {
        models = vec!["opus".into(), "sonnet".into(), "haiku".into()];
    }
    let model = match prefs.provider {
        Provider::Codex => &mut prefs.codex_model,
        Provider::Claude => &mut prefs.claude_model,
        Provider::OpenRouter => &mut prefs.openrouter_model,
        Provider::Local => &mut prefs.local_model,
    };
    ui.add_enabled_ui(!panel.busy(), |ui| {
        ui.visuals_mut().widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
        ui.visuals_mut().widgets.inactive.bg_stroke = egui::Stroke::NONE;
        egui::ComboBox::from_id_salt("chat-model")
            .width((ui.available_width() * 0.55).clamp(72., 152.))
            .selected_text(if model.is_empty() {
                "Default model"
            } else {
                model.as_str()
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(model, String::new(), "Default model");
                for name in models.into_iter().filter(|s| s != "default") {
                    ui.selectable_value(model, name.clone(), name);
                }
                ui.separator();
                ui.label(RichText::new("Custom model ID").small().color(MUTED));
                ui.add(
                    egui::TextEdit::singleline(model)
                        .hint_text("Model ID")
                        .desired_width(220.),
                );
            })
            .response
            .on_hover_text("Choose the model for this conversation");
    });
}
pub fn show(
    ui: &mut egui::Ui,
    panel: &mut Panel,
    prefs: &mut Preferences,
    preview: bool,
    chat: fn(&mut egui::Ui, &mut Panel, &mut Preferences, bool),
) {
    let rect = ui.available_rect_before_wrap();
    let narrow = rect.width() < chat_ui::DOCK_AT;
    let inline_providers = rect.width() >= 420.;
    let provider_height = if inline_providers { 0. } else { 32. };
    if !inline_providers {
        let mut providers = chat_ui::child(
            ui,
            Rect::from_min_size(rect.min, vec2(rect.width(), 28.)),
            "chat-providers",
        );
        provider_tabs(&mut providers, panel, prefs);
    }
    let toolbar = Rect::from_min_size(
        rect.min + vec2(0., provider_height),
        vec2(rect.width(), 32.),
    );
    let mut tools = chat_ui::child(ui, toolbar, "workspace-tools");
    let action_width = 94.;
    let mut controls = chat_ui::child(
        &mut tools,
        Rect::from_min_max(
            pos2(toolbar.right() - action_width, toolbar.top()),
            toolbar.max,
        ),
        "chat-actions",
    );
    controls.horizontal(|ui| {
        if chat_ui::icon_button(
            ui,
            Icon::Plus,
            !panel.busy() && !panel.archive_busy(),
            false,
            "New chat · keep the current conversation",
        )
        .clicked()
        {
            panel.cancel_local();
            panel.local_view = None;
            panel.archive_view = None;
            if !preview {
                panel.archive_current(prefs, ui.ctx().clone());
            }
        }
        let open = if narrow {
            panel.sidebar_narrow_open
        } else {
            panel.sidebar_open
        };
        if chat_ui::icon_button(
            ui,
            Icon::Chats,
            true,
            open,
            if open { "Hide chats" } else { "Show chats" },
        )
        .clicked()
        {
            if narrow {
                panel.sidebar_narrow_open = !panel.sidebar_narrow_open;
            } else {
                panel.sidebar_open = !panel.sidebar_open;
            }
        }
        let more = chat_ui::icon_button(ui, Icon::More, true, false, "Conversation options");
        egui::Popup::menu(&more).show(|ui| {
            if ui.button("Find in conversation · Ctrl+F").clicked() {
                panel.tools.find.open = true;
                panel.tools.find.focus = true;
                ui.close();
            }
            let live = panel.local_view.is_none() && panel.archive_view.is_none();
            let last = panel.conversations[prefs.provider.index()]
                .messages
                .len()
                .saturating_sub(1);
            let ready = live
                && !panel.busy()
                && !panel.archive_busy()
                && panel.conversations[prefs.provider.index()]
                    .messages
                    .iter()
                    .any(|m| m.role == "user");
            for (label, action) in [
                ("Edit last message", crate::ai_tools::Action::Edit(last)),
                ("Retry last reply", crate::ai_tools::Action::Retry(last)),
                ("Compare models…", crate::ai_tools::Action::Compare(last)),
            ] {
                if ui.add_enabled(ready, egui::Button::new(label)).clicked() {
                    crate::ai_tools::dispatch(panel, prefs, action, ui.ctx(), preview);
                    ui.close();
                }
            }
            ui.separator();
            ui.label(RichText::new("Reading").size(12.).color(MUTED));
            ui.add(egui::Slider::new(&mut prefs.chat_text_size, 13..=18).text("Text size"));
            ui.separator();
            if ui
                .button("Copy conversation")
                .on_hover_text("Ctrl+Shift+C while pointing at the transcript")
                .clicked()
            {
                if !preview {
                    ui.ctx().copy_text(conversation_text(panel, prefs));
                }
                ui.close();
            }
            if ui
                .add_enabled(
                    !panel.busy() && !panel.archive_busy(),
                    egui::Button::new("Archive current chat"),
                )
                .clicked()
            {
                if !preview {
                    panel.archive_current(prefs, ui.ctx().clone());
                }
                ui.close();
            }
            if ui.button("Saved chats").clicked() {
                panel.page = Page::Archives;
                ui.close();
            }
        });
    });
    let mut model_ui = chat_ui::child(
        &mut tools,
        Rect::from_min_max(
            toolbar.min,
            pos2(toolbar.right() - action_width - 8., toolbar.bottom()),
        ),
        "chat-model-tools",
    );
    model_ui.horizontal(|ui| {
        if inline_providers {
            provider_tabs(ui, panel, prefs);
            ui.add_space(8.);
        }
        let reading = panel.local_view.is_some() || panel.archive_view.is_some();
        if reading {
            let title = panel
                .local_view
                .as_ref()
                .map(|v| v.chat.title.as_str())
                .or_else(|| {
                    panel
                        .archives
                        .iter()
                        .find(|c| Some(c.id) == panel.archive_view)
                        .map(|c| c.title.as_str())
                })
                .unwrap_or("Saved chat");
            ui.add(egui::Label::new(RichText::new(title).size(14.).strong()).truncate());
        }
    });
    let below = Rect::from_min_max(pos2(rect.left(), toolbar.bottom() + 10.), rect.max);
    let search = if !panel.tools.compare.open {
        crate::ai_tools::find_bar(ui, panel, prefs, below)
    } else {
        0.
    };
    let content = Rect::from_min_max(pos2(rect.left(), below.top() + search), rect.max);
    if panel.tools.compare.open {
        ui.ctx().data_mut(|d| {
            d.insert_temp(egui::Id::new("ai-find-query"), String::new());
            d.insert_temp(egui::Id::new("ai-message-editable"), false);
        });
        let mut pane = chat_ui::child(ui, content, "comparison-workspace");
        crate::ai_compare::show(&mut pane, panel, preview);
        ui.advance_cursor_after_rect(rect);
        return;
    }
    if narrow && panel.sidebar_narrow_open {
        let mut pane = chat_ui::child(ui, content, "narrow-chat-list");
        sidebar(&mut pane, panel, prefs, preview, true);
    } else {
        let split = chat_ui::split(content, panel.sidebar_open);
        let mut pane = chat_ui::child(ui, split.main, "chat-main");
        if let Some(view) = panel.local_view.clone() {
            local_view(&mut pane, panel, prefs, &view, preview);
        } else if panel.archive_view.is_some() {
            crate::ai_saved_view::reader(&mut pane, panel, prefs, preview);
        } else {
            chat(&mut pane, panel, prefs, preview);
        }
        if let Some(side) = split.sidebar {
            ui.painter().line_segment(
                [
                    pos2(side.left() - 10., side.top()),
                    pos2(side.left() - 10., side.bottom()),
                ],
                egui::Stroke::new(1_f32, Color32::from_gray(29)),
            );
            let mut pane = chat_ui::child(ui, side, "chat-sidebar");
            sidebar(&mut pane, panel, prefs, preview, false);
        }
    }
    ui.advance_cursor_after_rect(rect);
}
fn sidebar(
    ui: &mut egui::Ui,
    panel: &mut Panel,
    prefs: &mut Preferences,
    preview: bool,
    narrow: bool,
) {
    let rect = ui.available_rect_before_wrap();
    ui.horizontal(|ui| {
        ui.selectable_value(&mut panel.sidebar_pc, false, "Notch");
        ui.selectable_value(&mut panel.sidebar_pc, true, "This PC");
    });
    ui.add_space(8.);
    ui.horizontal(|ui| {
        let width = (ui.available_width() - if panel.sidebar_pc { 68. } else { 0. }).max(60.);
        ui.add(
            egui::TextEdit::singleline(&mut panel.sidebar_query)
                .hint_text("Find a chat")
                .desired_width(width)
                .margin(vec2(8., 6.)),
        );
        if panel.sidebar_pc {
            if chat_ui::icon_button(ui, Icon::Refresh, !panel.local_busy(), false, "Refresh PC chats").clicked() && !preview {
                panel.scan_local(prefs.provider, ui.ctx().clone());
            }
            let more = chat_ui::icon_button(ui, Icon::More, true, false, "Import conversations");
            egui::Popup::menu(&more).show(|ui| {
                if ui.add_enabled(panel.archive_writable(), egui::Button::new("Import conversation export…"))
                    .on_hover_text("Extract the provider export ZIP, then choose its conversations JSON. Imported text is encrypted locally.")
                    .clicked() && !preview {
                    if let Some(path) = rfd::FileDialog::new().add_filter("Conversation export", &["json"]).pick_file() {
                        panel.import_export(path, ui.ctx().clone());
                        panel.sidebar_pc = false;
                    }
                    ui.close();
                }
                if prefs.provider == Provider::Claude {
                    ui.hyperlink_to("Export help", "https://support.claude.com/en/articles/9450526-export-your-claude-data");
                }
            });
        }
    });
    let provider = prefs.provider;
    if panel.sidebar_pc
        && !preview
        && !panel.library_checked[provider.index()]
        && !panel.local_busy()
    {
        panel.scan_local(provider, ui.ctx().clone());
    }
    ui.add_space(12.);
    let query = panel.sidebar_query.to_lowercase();
    let error = if !panel.archive_error.is_empty() {
        &panel.archive_error
    } else {
        &panel.library_error
    };
    let error_height = if error.is_empty() { 0. } else { 26. };
    let list = Rect::from_min_max(
        ui.cursor().min,
        pos2(
            rect.right(),
            (rect.bottom() - error_height).max(ui.cursor().min.y),
        ),
    );
    let mut pane = chat_ui::child(ui, list, "chat-sidebar-list");
    egui::ScrollArea::vertical().id_salt(("ai-chat-sidebar",panel.sidebar_pc,provider.index()))
        .max_height(list.height()).min_scrolled_height(0.).auto_shrink([false,false])
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(&mut pane,|ui|{
        if panel.sidebar_pc {
            let rows=panel.library[provider.index()].clone();
            if rows.is_empty(){ui.add(egui::Label::new(RichText::new(if panel.local_busy(){"Reading chats…"}else{"No chats here yet. Import an export to add web or desktop conversations."}).size(13.).color(MUTED)).wrap());}
            for row in rows.iter().filter(|c|c.title.to_lowercase().contains(&query)||c.project.to_lowercase().contains(&query)) {
                let selected=panel.local_view.as_ref().is_some_and(|v|v.chat.id==row.id&&v.chat.provider==row.provider);
                if chat_row(ui,&row.title,selected).on_hover_text(format!("{} · {}",provider.label(),row.project)).clicked() {
                    if !preview{panel.open_local(row.clone(),ui.ctx().clone());}if narrow{panel.sidebar_narrow_open=false;}
                }
            }
        }else{
            if chat_row(ui,&crate::ai_titles::current(&panel.conversations[provider.index()].messages),panel.local_view.is_none()&&panel.archive_view.is_none()).clicked(){panel.cancel_local();panel.local_view=None;panel.archive_view=None;if narrow{panel.sidebar_narrow_open=false;}}
            let rows:Vec<_>=panel.archives.iter().map(|a|(a.id,a.title.clone(),a.provider)).collect();
            for (id,title,provider) in rows.iter().filter(|(_,t,_)|t.to_lowercase().contains(&query)){
                if chat_row(ui,title,panel.archive_view==Some(*id)).on_hover_text(provider.label()).clicked(){panel.cancel_local();panel.archive_view=Some(*id);panel.local_view=None;if narrow{panel.sidebar_narrow_open=false;}}
            }
        }
    });
    let error = if !panel.archive_error.is_empty() {
        &panel.archive_error
    } else {
        &panel.library_error
    };
    if !error.is_empty() {
        ui.put(
            Rect::from_min_max(pos2(rect.left(), rect.bottom() - 24.), rect.max),
            egui::Label::new(RichText::new(error).size(12.).color(MUTED)).truncate(),
        )
        .on_hover_text(error);
    }
}
pub fn chat_row(ui: &mut egui::Ui, title: &str, selected: bool) -> egui::Response {
    let (r, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), 42.), egui::Sense::click());
    if selected || response.hovered() {
        ui.painter().rect_filled(
            r.shrink(1.),
            6,
            Color32::from_gray(if response.is_pointer_button_down_on() {
                37
            } else if selected {
                24
            } else {
                20
            }),
        );
    }
    if selected {
        ui.painter().rect_filled(
            Rect::from_min_size(pos2(r.left() + 1., r.center().y - 7.), vec2(2., 14.)),
            1,
            Color32::from_gray(174),
        );
    }
    let mut job = egui::text::LayoutJob::simple(
        title.to_owned(),
        egui::FontId::proportional(13.),
        Color32::from_gray(224),
        (r.width() - 22.).max(1.),
    );
    job.wrap.max_width = (r.width() - 22.).max(1.);
    job.wrap.max_rows = 2;
    let galley = ui.painter().layout_job(job);
    ui.painter()
        .with_clip_rect(r.intersect(ui.clip_rect()))
        .galley(
            pos2(r.left() + 12., r.center().y - galley.size().y * 0.5),
            galley,
            Color32::from_gray(224),
        );
    crate::polish::focus(ui, &response, 6.);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}
fn local_view(
    ui: &mut egui::Ui,
    panel: &mut Panel,
    prefs: &mut Preferences,
    view: &crate::ai_local::Loaded,
    preview: bool,
) {
    if !preview && ui.is_rect_visible(ui.available_rect_before_wrap()) {
        panel.sync_local(ui.ctx().clone());
    }
    if panel.local_jump_latest {
        ui.ctx()
            .data_mut(|d| d.insert_temp(egui::Id::new("ai-jump-latest"), true));
        panel.local_jump_latest = false;
    }
    let rect = ui.available_rect_before_wrap();
    let transcript = Rect::from_min_max(
        rect.min,
        pos2(rect.right(), (rect.bottom() - 42.).max(rect.top())),
    );
    let viewport = chat_ui::transcript(
        ui,
        transcript,
        ("pc-chat", view.chat.id.clone()),
        view.messages.iter().enumerate().map(|(i, m)| {
            (
                if view.progress.get(i) == Some(&true) {
                    "progress"
                } else {
                    m.role
                },
                m.content.as_str(),
            )
        }),
        true,
        view.chat.provider,
    );
    ui.ctx()
        .data_mut(|d| d.insert_temp(egui::Id::new("ai-transcript-rect"), viewport));
    let actions = chat_ui::column(rect);
    let mut footer = chat_ui::child(
        ui,
        Rect::from_min_max(pos2(actions.left(), actions.bottom() - 32.), actions.max),
        "pc-chat-actions",
    );
    let mut refresh = chat_ui::child(
        &mut footer,
        Rect::from_min_size(
            pos2(actions.right() - 28., actions.bottom() - 32.),
            vec2(28., 28.),
        ),
        "local-refresh",
    );
    let response = chat_ui::icon_button(
        &mut refresh,
        Icon::Refresh,
        true,
        false,
        &format!(
            "Refresh this conversation from the PC\n{}\n{}",
            panel.library_error, view.note
        ),
    );
    if !panel.library_error.is_empty() {
        refresh.painter().circle_filled(
            response.rect.right_top() - vec2(4., -4.),
            2.,
            Color32::from_rgb(209, 161, 96),
        );
    }
    if response.clicked() && !preview {
        panel.open_local(view.chat.clone(), ui.ctx().clone());
    }
    if panel.local_pending.is_some() {
        let mut latest = chat_ui::child(
            &mut footer,
            Rect::from_min_size(
                pos2(actions.right() - 170., actions.bottom() - 32.),
                vec2(132., 28.),
            ),
            "local-new-messages",
        );
        if latest
            .button("Show latest")
            .on_hover_text(
                "New messages are ready. Keep your reading position until you open them.",
            )
            .clicked()
        {
            panel.show_latest_local(ui.ctx());
        }
    }
    let s = &panel.conversations[view.chat.provider.index()];
    let empty = s.messages.is_empty() && s.draft.is_empty();
    if footer
        .add_enabled(
            empty && !panel.busy() && !panel.archive_busy(),
            egui::Button::new("Continue in Notch"),
        )
        .on_hover_text(&view.note)
        .on_disabled_hover_text("Save the current chat first to keep its draft.")
        .clicked()
    {
        prefs.provider = view.chat.provider;
        let s = &mut panel.conversations[prefs.provider.index()];
        s.messages = view.conversation();
        s.usage = Usage::default();
        panel.cancel_local();
        panel.local_view = None;
        panel.archive_view = None;
        panel.focus_draft = true;
    }
}
