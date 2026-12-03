use crate::ai::*;
use egui::{Color32, RichText};
pub fn effort(ui: &mut egui::Ui, panel: &Panel, prefs: &mut Preferences) {
    let session = &panel.conversations[prefs.provider.index()];
    let options: Vec<String> = match prefs.provider {
        Provider::Codex => session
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
        Provider::Claude => ["low", "medium", "high", "xhigh", "max"]
            .iter()
            .map(|s| s.to_string())
            .collect(),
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
        _ => {
            ui.label(
                RichText::new("Effort is controlled by the local server")
                    .small()
                    .weak(),
            );
            return;
        }
    };
    if prefs.provider == Provider::Codex
        && !options.is_empty()
        && !chosen.is_empty()
        && !options.contains(chosen)
    {
        chosen.clear();
    }
    ui.horizontal(|ui| {
        ui.label(RichText::new("Effort").small().weak());
        ui.add_enabled_ui(!panel.busy() && !options.is_empty(), |ui| {
            egui::ComboBox::from_id_salt("ai-effort")
                .width(120.)
                .selected_text(if chosen.is_empty() {
                    "Model default"
                } else {
                    chosen.as_str()
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(chosen, String::new(), "Model default");
                    for value in options {
                        ui.selectable_value(chosen, value.clone(), value);
                    }
                });
        });
    });
}
pub fn archives(ui: &mut egui::Ui, panel: &mut Panel, prefs: &mut Preferences, preview: bool) {
    if !panel.archive_error.is_empty() {
        ui.label(RichText::new(&panel.archive_error).color(Color32::from_rgb(220, 170, 110)));
    }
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
    if let Some(chat) = panel
        .archive_cache
        .clone()
        .filter(|c| Some(c.id) == panel.archive_view)
    {
        if ui.button("Back to saved chats").clicked() {
            panel.archive_view = None;
        }
        ui.label(RichText::new(&chat.title).size(18.).strong());
        ui.label(
            RichText::new(format!(
                "{} · {}",
                chat.provider.label(),
                if chat.model.is_empty() {
                    "Provider default"
                } else {
                    &chat.model
                }
            ))
            .small()
            .weak(),
        );
        egui::ScrollArea::vertical()
            .id_salt("saved-chat-content")
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .max_height(280.)
            .show(ui, |ui| {
                for m in &chat.messages {
                    ui.add_space(8.);
                    ui.label(
                        RichText::new(if m.role == "user" {
                            "You"
                        } else {
                            chat.provider.label()
                        })
                        .small()
                        .weak(),
                    );
                    ui.add(egui::Label::new(&m.content).wrap().selectable(true));
                }
                if !chat.draft.is_empty() {
                    ui.label(RichText::new("Unsent draft").small().weak());
                    ui.add(egui::Label::new(&chat.draft).wrap());
                }
            });
        ui.horizontal_wrapped(|ui| {
            let session = &panel.conversations[chat.provider.index()];
            let empty = session.messages.is_empty() && session.draft.is_empty();
            if ui
                .add_enabled(
                    !panel.busy() && !panel.archive_busy() && empty,
                    egui::Button::new("Continue chat"),
                )
                .on_disabled_hover_text(
                    "Archive or clear the current chat first; its draft will be kept safe.",
                )
                .clicked()
            {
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
                let s = &mut panel.conversations[chat.provider.index()];
                s.messages = chat.messages();
                s.draft = chat.draft.clone();
                s.usage = chat.usage.clone();
                panel.page = Page::Chat;
                panel.focus_draft = true;
            }
            if ui.button("View usage").clicked() {
                prefs.provider = chat.provider;
                panel.overview_notch = true;
                panel.overview_archive = Some(chat.id);
                panel.page = Page::Usage;
            }
            if ui
                .add_enabled(!panel.archive_busy(), egui::Button::new("Delete archive"))
                .clicked()
                && !preview
            {
                panel.delete_archive(chat.id, ui.ctx().clone());
            }
        });
        return;
    }
    ui.label(RichText::new("Saved chats").size(17.).strong());
    ui.label(
        RichText::new("Encrypted on this PC · no account chats are archived automatically")
            .small()
            .weak(),
    );
    ui.add_space(8.);
    if panel.archives.is_empty() {
        ui.add_space(25.);
        ui.label("Archive a Notch conversation to keep it here.");
        return;
    }
    let summaries: Vec<_> = panel
        .archives
        .iter()
        .map(|c| (c.id, c.title.clone(), c.provider, c.created))
        .collect();
    for (chat_id, chat_title, chat_provider, chat_created) in summaries {
        egui::Frame::new()
            .fill(Color32::from_gray(18))
            .corner_radius(12)
            .inner_margin(12)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.add(egui::Label::new(RichText::new(&chat_title).strong()).truncate());
                        let date = chrono::DateTime::from_timestamp(chat_created, 0)
                            .map(|d| {
                                d.with_timezone(&chrono::Local)
                                    .format("%d %b %H:%M")
                                    .to_string()
                            })
                            .unwrap_or_default();
                        ui.label(
                            RichText::new(format!("{} · {date}", chat_provider.label()))
                                .small()
                                .weak(),
                        );
                    });
                    if ui.button("View").clicked() {
                        panel.archive_view = Some(chat_id);
                    }
                });
            });
        ui.add_space(7.);
    }
}
