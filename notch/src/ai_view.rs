use crate::ai::*;
use egui::{self, Color32, RichText, vec2};
const MUTED: Color32 = Color32::from_rgb(170, 170, 176);
const SURFACE: Color32 = Color32::from_rgb(19, 19, 21);
fn note(ui: &mut egui::Ui, text: impl Into<String>) {
    ui.label(RichText::new(text).size(12.0).color(MUTED));
}
fn rule(ui: &mut egui::Ui) {
    ui.add_space(7.0);
    ui.separator();
    ui.add_space(7.0);
}

pub fn show(ui: &mut egui::Ui, panel: &mut Panel, prefs: &mut Preferences, preview: bool) {
    let widgets = &mut ui.visuals_mut().widgets;
    widgets.inactive.corner_radius = egui::CornerRadius::same(8);
    widgets.hovered.corner_radius = egui::CornerRadius::same(8);
    widgets.active.corner_radius = egui::CornerRadius::same(8);
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("AI").size(19.0).strong());
        ui.add_space(8.0);
        ui.add_enabled_ui(!panel.busy(), |ui| {
            egui::ComboBox::from_id_salt("ai-provider")
                .selected_text(prefs.provider.label())
                .width(150.0)
                .show_ui(ui, |ui| {
                    for provider in Provider::ALL {
                        ui.selectable_value(&mut prefs.provider, provider, provider.label());
                    }
                });
        });
        if panel.busy() {
            ui.spinner();
        }
    });
    ui.add_space(9.0);
    ui.horizontal(|ui| {
        for (page, label) in [
            (Page::Chat, "Chat"),
            (Page::Usage, "Usage"),
            (Page::Connections, "Connections"),
        ] {
            ui.selectable_value(&mut panel.page, page, label);
        }
    });
    rule(ui);
    match panel.page {
        Page::Chat => chat(ui, panel, prefs, preview),
        Page::Usage => usage(ui, panel, prefs, preview),
        Page::Connections => connections(ui, panel, prefs, preview),
    }
}
fn chat(ui: &mut egui::Ui, panel: &mut Panel, prefs: &Preferences, preview: bool) {
    let index = prefs.provider.index();
    ui.horizontal(|ui| {
        note(
            ui,
            if prefs.model().is_empty() {
                "Provider's default model"
            } else {
                prefs.model()
            },
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add_enabled(!panel.busy(), egui::Button::new("New chat").small())
                .clicked()
            {
                let account = std::mem::take(&mut panel.conversations[index].account);
                panel.conversations[index] = Conversation {
                    account,
                    ..Default::default()
                };
                panel.focus_draft = true;
            }
        });
    });
    ui.add_space(7.0);
    egui::ScrollArea::vertical()
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .id_salt(("ai-messages", index))
        .max_height(280.0)
        .min_scrolled_height(190.0)
        .auto_shrink([false, false])
        .stick_to_bottom(true)
        .show(ui, |ui| {
            if panel.conversations[index].messages.is_empty() {
                ui.add_space(25.0);
                ui.label(RichText::new("Start a conversation").size(18.0).strong());
                note(
                    ui,
                    format!(
                        "Ask {} a question, draft something or work through an idea.",
                        prefs.provider.label()
                    ),
                );
                ui.add_space(10.0);
                if ui.button("Set up a connection").clicked() {
                    panel.page = Page::Connections;
                }
                ui.add_space(23.0);
            }
            for (i, message) in panel.conversations[index].messages.iter().enumerate() {
                let user = message.role == "user";
                egui::Frame::new()
                    .fill(if user { SURFACE } else { Color32::TRANSPARENT })
                    .corner_radius(10)
                    .inner_margin(10)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(if user { "You" } else { prefs.provider.label() })
                                    .size(11.0)
                                    .color(MUTED),
                            );
                            if !message.content.is_empty()
                                && ui.push_id(i, |ui| ui.small_button("Copy")).inner.clicked()
                                && !preview
                            {
                                ui.ctx().copy_text(message.content.clone());
                            }
                        });
                        if message.content.is_empty() && !user {
                            note(
                                ui,
                                if panel.generating() {
                                    "Waiting for the provider…"
                                } else {
                                    "No reply received."
                                },
                            );
                        } else {
                            ui.add(
                                egui::Label::new(RichText::new(&message.content).size(13.0))
                                    .wrap()
                                    .selectable(true),
                            );
                        }
                    });
                ui.add_space(7.0);
            }
        });
    if !panel.conversations[index].error.is_empty() {
        note(ui, &panel.conversations[index].error);
    }
    ui.add_space(9.0);
    let busy = panel.busy();
    let response = ui.add_enabled(
        !busy,
        egui::TextEdit::multiline(&mut panel.conversations[index].draft)
            .desired_width(f32::INFINITY)
            .desired_rows(2)
            .font(egui::FontId::proportional(13.0))
            .hint_text("Message…")
            .margin(vec2(10.0, 9.0)),
    );
    if panel.focus_draft {
        response.request_focus();
        panel.focus_draft = false;
    }
    let enter = response.has_focus()
        && ui.input(|i| i.key_pressed(egui::Key::Enter) && !i.modifiers.shift && !i.modifiers.ctrl);
    ui.add_space(6.0);
    let mut send = false;
    ui.horizontal(|ui| {
        note(ui, "Enter to send · Shift+Enter for a new line");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if busy {
                if ui
                    .add_enabled(
                        !panel.stopping(),
                        egui::Button::new(if panel.stopping() {
                            "Stopping…"
                        } else {
                            "Stop"
                        }),
                    )
                    .clicked()
                {
                    panel.cancel();
                }
            } else {
                send = ui
                    .add_enabled(
                        !panel.conversations[index].draft.trim().is_empty(),
                        egui::Button::new("Send"),
                    )
                    .clicked();
            }
        });
    });
    if (send || enter) && !busy && !preview {
        panel.send_chat(prefs, ui.ctx().clone());
    }
    ui.add_space(6.0);
    note(
        ui,
        if prefs.provider == Provider::Local {
            "Sent only to your local model. Chats stay in memory until you quit."
        } else {
            "Messages go only to the provider you choose. Chats stay in memory until you quit."
        },
    );
}
fn usage(ui: &mut egui::Ui, panel: &mut Panel, prefs: &Preferences, preview: bool) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Usage & limits").size(16.0).strong());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add_enabled(!panel.busy(), egui::Button::new("Refresh"))
                .clicked()
                && !preview
            {
                panel.refresh(prefs, ui.ctx().clone());
            }
        });
    });
    let session = &panel.conversations[prefs.provider.index()];
    ui.add_space(10.0);
    let account = &session.account;
    if account.status.is_empty() {
        note(ui, "Refresh to check this provider. Limits aren't guessed.");
    } else {
        ui.label(RichText::new(&account.status).size(13.0).strong());
        note(ui, &account.source);
    }
    if let Some(time) = account.observed {
        let age = chrono::Utc::now().timestamp().saturating_sub(time).max(0);
        note(
            ui,
            if age < 60 {
                "Observed just now".into()
            } else {
                format!("Observed {} minutes ago", age / 60)
            },
        );
    }
    for limit in &account.limits {
        ui.add_space(12.0);
        ui.label(RichText::new(&limit.label).size(13.0));
        let expired = limit
            .resets
            .is_some_and(|t| t <= chrono::Utc::now().timestamp());
        if expired {
            note(
                ui,
                "This snapshot's reset time has passed. Refresh after provider activity.",
            );
        } else if let Some(used) = limit.used {
            ui.add(
                egui::ProgressBar::new((used / 100.0).clamp(0.0, 1.0))
                    .text(format!("{used:.0}% used"))
                    .fill(Color32::from_rgb(172, 181, 199)),
            );
        }
        if let Some(remaining) = limit.remaining {
            note(
                ui,
                format!(
                    "${remaining:.2} remaining{}",
                    limit
                        .total
                        .map(|t| format!(" of ${t:.2}"))
                        .unwrap_or_default()
                ),
            );
        } else if limit.total.is_none() && limit.used.is_none() {
            note(
                ui,
                "No key spending cap was returned. This doesn't mean unlimited account credits.",
            );
        }
        if let Some(reset) = limit
            .resets
            .and_then(|t| chrono::DateTime::from_timestamp(t, 0))
        {
            note(
                ui,
                format!(
                    "Resets {}",
                    reset.with_timezone(&chrono::Local).format("%a %H:%M")
                ),
            );
        }
    }
    if account.limits.is_empty() {
        ui.add_space(10.0);
        note(
            ui,
            if prefs.provider == Provider::Local {
                "Local models have no subscription quota. Tokens below are reported by your server."
            } else {
                "No plan-limit data is available from this connection yet."
            },
        );
    }
    rule(ui);
    ui.label(RichText::new("This chat").size(13.0).strong());
    egui::Grid::new("ai-token-counts")
        .num_columns(2)
        .spacing(vec2(35.0, 8.0))
        .show(ui, |ui| {
            note(ui, "Input tokens");
            ui.label(session.usage.input.to_string());
            ui.end_row();
            note(ui, "Output tokens");
            ui.label(session.usage.output.to_string());
            ui.end_row();
            note(ui, "Cached tokens");
            ui.label(session.usage.cached.to_string());
            ui.end_row();
            note(ui, "Reported API value");
            ui.label(
                session
                    .usage
                    .cost
                    .map(|c| format!("${c:.4}"))
                    .unwrap_or_else(|| "Not reported".into()),
            );
            ui.end_row();
        });
    ui.add_space(10.0);
    note(
        ui,
        "Token counts come from provider responses. API value isn't your subscription bill.",
    );
    if !session.error.is_empty() {
        note(ui, &session.error);
    }
}
fn connections(ui: &mut egui::Ui, panel: &mut Panel, prefs: &mut Preferences, preview: bool) {
    ui.label(
        RichText::new(format!("Connect {}", prefs.provider.label()))
            .size(16.0)
            .strong(),
    );
    ui.add_space(8.0);
    match prefs.provider {
        Provider::Codex | Provider::Claude => {
            note(
                ui,
                "Uses the provider's installed command-line app and its own account sign-in. Notch doesn't collect your password.",
            );
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(!panel.busy(), egui::Button::new("Sign in…"))
                    .clicked()
                    && !preview
                {
                    panel.connection_note = match crate::ai_cli::login(prefs) {
                        Ok(()) => {
                            "Finish sign-in in the provider window, then check the connection."
                                .into()
                        }
                        Err(e) => e,
                    };
                }
                if ui
                    .add_enabled(!panel.busy(), egui::Button::new("Check connection"))
                    .clicked()
                    && !preview
                {
                    panel.refresh(prefs, ui.ctx().clone());
                }
                if !preview {
                    ui.hyperlink_to(
                        "Install / help",
                        if prefs.provider == Provider::Codex {
                            "https://developers.openai.com/codex/cli/"
                        } else {
                            "https://code.claude.com/docs/en/setup"
                        },
                    );
                }
            });
            ui.add_space(12.0);
            note(ui, "Model (leave blank for the provider's default)");
            let model = if prefs.provider == Provider::Codex {
                &mut prefs.codex_model
            } else {
                &mut prefs.claude_model
            };
            ui.text_edit_singleline(model);
            ui.add_space(10.0);
            note(
                ui,
                "Executable path (optional, if automatic detection can't find it)",
            );
            let path = if prefs.provider == Provider::Codex {
                &mut prefs.codex_path
            } else {
                &mut prefs.claude_path
            };
            ui.add(
                egui::TextEdit::singleline(path)
                    .desired_width(f32::INFINITY)
                    .hint_text("Automatic"),
            );
            ui.add_space(10.0);
            note(
                ui,
                "Uses a read-only workspace, with command, image and MCP integrations disabled. Provider sign-in stays under your control.",
            );
        }
        Provider::OpenRouter => {
            note(
                ui,
                "Use your own OpenRouter key and model. OpenRouter requests may use your API credits.",
            );
            ui.add_space(9.0);
            note(ui, "API key");
            ui.add(
                egui::TextEdit::singleline(&mut panel.key_input)
                    .password(true)
                    .hint_text("Paste a key to add or replace it")
                    .desired_width(f32::INFINITY),
            );
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        !panel.key_input.trim().is_empty() && !panel.busy(),
                        egui::Button::new("Save key"),
                    )
                    .clicked()
                    && !preview
                {
                    if let Err(e) = panel.save_key() {
                        panel.connection_note = e;
                    }
                }
                if ui
                    .add_enabled(!panel.busy(), egui::Button::new("Remove saved key"))
                    .clicked()
                    && !preview
                {
                    if let Err(e) = panel.remove_key() {
                        panel.connection_note = e;
                    }
                }
                if ui
                    .add_enabled(!panel.busy(), egui::Button::new("Check usage"))
                    .clicked()
                    && !preview
                {
                    panel.refresh(prefs, ui.ctx().clone());
                }
            });
            ui.add_space(12.0);
            note(ui, "Model ID");
            ui.text_edit_singleline(&mut prefs.openrouter_model);
            ui.add_space(10.0);
            note(
                ui,
                "The saved key is encrypted for your Windows user. It isn't included in backups or releases.",
            );
        }
        Provider::Local => {
            note(
                ui,
                "Connect to Ollama, LM Studio or another local OpenAI-compatible server.",
            );
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut prefs.local_api, LocalApi::Ollama, "Ollama");
                ui.selectable_value(&mut prefs.local_api, LocalApi::OpenAi, "OpenAI compatible");
            });
            note(ui, "Server address · loopback only");
            ui.text_edit_singleline(&mut prefs.local_url);
            note(
                ui,
                "Ollama: http://127.0.0.1:11434 · LM Studio: http://127.0.0.1:1234",
            );
            ui.add_space(10.0);
            if ui
                .add_enabled(!panel.busy(), egui::Button::new("Connect & load models"))
                .clicked()
                && !preview
            {
                panel.refresh(prefs, ui.ctx().clone());
            }
            ui.add_space(8.0);
            note(ui, "Model");
            ui.text_edit_singleline(&mut prefs.local_model);
            if !panel.models.is_empty() {
                egui::ComboBox::from_id_salt("local-models")
                    .selected_text("Choose an installed model")
                    .show_ui(ui, |ui| {
                        for model in &panel.models {
                            ui.selectable_value(&mut prefs.local_model, model.clone(), model);
                        }
                    });
            }
        }
    }
    ui.add_space(12.0);
    if !panel.connection_note.is_empty() {
        note(ui, &panel.connection_note);
    }
    let session = &panel.conversations[prefs.provider.index()];
    if !session.account.status.is_empty() {
        note(ui, &session.account.status);
    }
    if !session.error.is_empty() {
        note(ui, &session.error);
    }
}
