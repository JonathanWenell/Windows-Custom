use crate::ai::*;
use egui::{Color32, RichText};
pub fn effort(ui: &mut egui::Ui, panel: &Panel, prefs: &mut Preferences) {
    let session = &panel.conversations[prefs.provider.index()];
    let options: Vec<String> = match prefs.provider {
        Provider::Codex | Provider::Claude => session
            .capabilities
            .iter()
            .find(|m| {
                if prefs.model().is_empty() {
                    m.default
                } else {
                    m.id == prefs.model()
                }
            })
            .map(|m| m.efforts.clone())
            .unwrap_or_default(),
        Provider::OpenRouter => ["none", "minimal", "low", "medium", "high", "xhigh"]
            .iter()
            .map(|s| s.to_string())
            .collect(),
        _ => Vec::new(),
    };
    let chosen = match prefs.provider {
        Provider::Codex => &mut prefs.codex_effort,
        Provider::Claude => &mut prefs.claude_effort,
        Provider::OpenRouter => &mut prefs.openrouter_effort,
        _ => return,
    };
    if matches!(prefs.provider, Provider::Codex | Provider::Claude)
        && !session.capabilities.is_empty()
        && !chosen.is_empty()
        && !options.contains(chosen)
    {
        chosen.clear();
    }
    if options.is_empty() {
        return;
    }
    ui.horizontal(|ui| {
        ui.add_enabled_ui(!panel.busy() && !options.is_empty(), |ui| {
            ui.visuals_mut().widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
            ui.visuals_mut().widgets.inactive.bg_stroke = egui::Stroke::NONE;
            egui::ComboBox::from_id_salt("ai-effort")
                .width(ui.available_width().clamp(62., 108.))
                .selected_text(if chosen.is_empty() {
                    "Default effort"
                } else {
                    chosen.as_str()
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(chosen, String::new(), "Model default");
                    for value in options {
                        ui.selectable_value(chosen, value.clone(), value);
                    }
                })
                .response
                .on_hover_text("Reasoning effort for the selected model");
        });
    });
}

pub fn reader(ui: &mut egui::Ui, panel: &mut Panel, prefs: &mut Preferences, preview: bool) {
    use crate::ai_chat_ui::{self as chat_ui, Icon};
    if let Some(id) = panel.archive_view {
        if panel.archive_cache.as_ref().is_none_or(|c| c.id != id) {
            panel.archive_cache = panel
                .archives
                .iter()
                .find(|c| c.id == id)
                .cloned()
                .map(std::sync::Arc::new);
        }
    }
    let Some(chat) = panel
        .archive_cache
        .clone()
        .filter(|c| Some(c.id) == panel.archive_view)
    else {
        panel.archive_view = None;
        return;
    };
    if panel.page == Page::Archives {
        ui.horizontal(|ui| {
            if chat_ui::icon_button(ui, Icon::Back, true, false, "Back to saved chats").clicked() {
                panel.archive_view = None;
            }
            ui.add(egui::Label::new(RichText::new(&chat.title).size(14.).strong()).truncate());
        });
        ui.add_space(8.);
        let rect = ui.available_rect_before_wrap();
        let height = crate::ai_tools::find_bar(ui, panel, prefs, rect);
        if height > 0. {
            ui.add_space(height);
        }
    }
    let rect = ui.available_rect_before_wrap();
    let reading = egui::Rect::from_min_max(
        rect.min,
        egui::pos2(rect.right(), (rect.bottom() - 42.).max(rect.top())),
    );
    let draft = format!("Unsent draft\n{}", chat.draft);
    let messages = chat
        .messages
        .iter()
        .map(|m| (m.role.as_str(), m.content.as_str()))
        .chain((!chat.draft.is_empty()).then_some(("user", draft.as_str())));
    let viewport = chat_ui::transcript(
        ui,
        reading,
        ("saved-chat-content", chat.id),
        messages,
        false,
        chat.provider,
    );
    ui.ctx()
        .data_mut(|d| d.insert_temp(egui::Id::new("ai-transcript-rect"), viewport));
    let actions = chat_ui::column(rect);
    let mut footer = chat_ui::child(
        ui,
        egui::Rect::from_min_max(
            egui::pos2(actions.left(), actions.bottom() - 32.),
            actions.max,
        ),
        "saved-chat-actions",
    );
    footer.horizontal(|ui| {
        let session = &panel.conversations[chat.provider.index()];
        let empty = session.messages.is_empty() && session.draft.is_empty();
        if ui
            .add_enabled(
                !panel.busy() && !panel.archive_busy() && empty,
                egui::Button::new("Continue chat"),
            )
            .on_disabled_hover_text("Save the current chat first; its draft will be kept safe.")
            .clicked()
        {
            restore(panel, prefs, &chat);
        }
        ui.menu_button("More…", |ui| {
            if ui.button("Copy conversation").clicked() {
                if !preview {
                    ui.ctx().copy_text(crate::ai_content::conversation(
                        chat.messages
                            .iter()
                            .map(|m| (m.role.as_str(), m.content.as_str())),
                        chat.provider,
                    ));
                }
                ui.close();
            }
            if ui.button("View usage").clicked() {
                prefs.provider = chat.provider;
                panel.overview_notch = true;
                panel.overview_provider = Some(chat.provider);
                panel.overview_archive = Some(chat.id);
                panel.page = Page::Usage;
                ui.close();
            }
            if ui
                .add_enabled(!panel.archive_busy(), egui::Button::new("Delete archive"))
                .clicked()
                && !preview
            {
                panel.delete_archive(chat.id, ui.ctx().clone());
                ui.close();
            }
        });
    });
}
fn restore(panel: &mut Panel, prefs: &mut Preferences, chat: &crate::ai_archive::ArchivedChat) {
    prefs.provider = chat.provider;
    match prefs.provider {
        Provider::Codex => {
            prefs.codex_model = chat.model.clone();
            prefs.codex_effort = chat.effort.clone();
        }
        Provider::Claude => {
            prefs.claude_model = chat.model.clone();
            prefs.claude_effort = chat.effort.clone();
        }
        Provider::OpenRouter => {
            prefs.openrouter_model = chat.model.clone();
            prefs.openrouter_effort = chat.effort.clone();
        }
        Provider::Local => prefs.local_model = chat.model.clone(),
    }
    let session = &mut panel.conversations[chat.provider.index()];
    session.messages = chat.messages();
    session.draft = chat.draft.clone();
    session.usage = chat.usage.clone();
    panel.archive_view = None;
    panel.local_view = None;
    panel.page = Page::Chat;
    panel.focus_draft = true;
}
pub fn archives(ui: &mut egui::Ui, panel: &mut Panel, prefs: &mut Preferences, preview: bool) {
    if panel.archive_view.is_some() {
        reader(ui, panel, prefs, preview);
        return;
    }
    if !panel.archive_error.is_empty() {
        ui.label(RichText::new(&panel.archive_error).color(Color32::from_rgb(220, 170, 110)));
    }
    if panel.archives.is_empty() {
        ui.add_space(20.);
        ui.label("Saved conversations appear here.");
        if ui.button("Start a chat").clicked() {
            panel.page = Page::Chat;
        }
        return;
    }
    let rows: Vec<_> = panel
        .archives
        .iter()
        .map(|c| (c.id, c.title.clone(), c.provider, c.created))
        .collect();
    for (id, title, provider, created) in rows {
        let date = chrono::DateTime::from_timestamp(created, 0)
            .map(|d| {
                d.with_timezone(&chrono::Local)
                    .format("%d %b %H:%M")
                    .to_string()
            })
            .unwrap_or_default();
        if crate::ai_workspace::chat_row(ui, &title, false)
            .on_hover_text(format!("{} · {date}", provider.label()))
            .clicked()
        {
            panel.archive_view = Some(id);
        }
    }
}
