use crate::ai::*;
use crate::ai_dashboard::{card, provider_mark};
use egui::{self, Color32, RichText, vec2};
const MUTED: Color32 = Color32::from_rgb(170, 170, 176);
const SURFACE: Color32 = Color32::from_rgb(19, 19, 21);
fn note(ui: &mut egui::Ui, text: impl Into<String>) {
    ui.label(RichText::new(text).size(12.0).color(MUTED));
}
pub fn show(ui: &mut egui::Ui, panel: &mut Panel, prefs: &mut Preferences, preview: bool) {
    let start = ui.cursor().min.y;
    if !preview
        && !panel.busy()
        && !panel.checked[prefs.provider.index()]
        && (prefs.provider != Provider::OpenRouter || panel.key_saved)
    {
        panel.refresh(prefs, ui.ctx().clone());
    }
    let old_provider = prefs.provider;
    let widgets = &mut ui.visuals_mut().widgets;
    widgets.inactive.corner_radius = egui::CornerRadius::same(8);
    widgets.hovered.corner_radius = egui::CornerRadius::same(8);
    widgets.active.corner_radius = egui::CornerRadius::same(8);
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        provider_mark(ui, prefs.provider, 28.0);
        ui.add_enabled_ui(!panel.busy(), |ui| {
            egui::ComboBox::from_id_salt("ai-provider")
                .selected_text(prefs.provider.label())
                .width(150.0)
                .show_ui(ui, |ui| {
                    for p in Provider::ALL {
                        ui.selectable_value(&mut prefs.provider, p, p.label());
                    }
                });
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if panel.busy() {
                ui.spinner();
            } else {
                let session = &panel.conversations[prefs.provider.index()];
                let (label, color) = if !session.error.is_empty() {
                    ("Needs attention", Color32::from_rgb(207, 163, 105))
                } else {
                    match session.account.ready {
                        Some(true) => (
                            if session.account.data_note.is_empty() {
                                "Connected"
                            } else {
                                "Connected · partial"
                            },
                            Color32::from_rgb(143, 195, 161),
                        ),
                        Some(false) => ("Sign in", MUTED),
                        None => ("Not checked", MUTED),
                    }
                };
                if ui
                    .add(
                        egui::Button::new(RichText::new(label).size(11.0).color(color))
                            .frame(false),
                    )
                    .on_hover_text(&session.account.status)
                    .clicked()
                {
                    panel.page = Page::Connections;
                }
            }
        });
    });
    if old_provider != prefs.provider {
        panel.provider_changed();
    }
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        for (page, label) in [
            (Page::Chat, "Chat"),
            (Page::Usage, "Overview"),
            (Page::Connections, "Connection"),
            (Page::Archives, "Chats"),
        ] {
            ui.selectable_value(&mut panel.page, page, label);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if panel.page != Page::Chat
                && ui
                    .add_enabled(
                        !panel.busy(),
                        egui::Button::new("Refresh").small().frame(false),
                    )
                    .on_hover_text("Read account details; no model request")
                    .clicked()
                && !preview
            {
                panel.refresh(prefs, ui.ctx().clone());
            }
        });
    });
    ui.add_space(12.0);
    match panel.page {
        Page::Chat => chat(ui, panel, prefs, preview),
        Page::Usage => usage(ui, panel, prefs, preview),
        Page::Connections => connections(ui, panel, prefs, preview),
        Page::Archives => crate::ai_saved_view::archives(ui, panel, prefs, preview),
    }
    let height = (ui.cursor().min.y - start + 84.0).clamp(240.0, 700.0);
    let id = egui::Id::new((
        "ai-natural-height",
        prefs.provider.index(),
        panel.page as u8,
    ));
    let previous = ui.ctx().data(|d| d.get_temp::<f32>(id));
    ui.ctx().data_mut(|d| d.insert_temp(id, height));
    if previous.is_none_or(|old| (old - height).abs() > 1.0) {
        ui.ctx().request_repaint();
    }
}
pub fn height(ctx: &egui::Context, prefs: &Preferences, page: Page) -> f32 {
    ctx.data(|d| {
        d.get_temp::<f32>(egui::Id::new((
            "ai-natural-height",
            prefs.provider.index(),
            page as u8,
        )))
    })
    .unwrap_or(600.0)
}
fn chat(ui: &mut egui::Ui, panel: &mut Panel, prefs: &mut Preferences, preview: bool) {
    let index = prefs.provider.index();
    ui.horizontal(|ui| {
        if !panel.conversations[index].models.is_empty() {
            let models = panel.conversations[index].models.clone();
            let selected = if prefs.model().is_empty() {
                "Provider default"
            } else {
                prefs.model()
            }
            .to_owned();
            ui.add_enabled_ui(!panel.busy(), |ui| {
                egui::ComboBox::from_id_salt("chat-model")
                    .selected_text(selected)
                    .width(180.0)
                    .show_ui(ui, |ui| {
                        let model = match prefs.provider {
                            Provider::Codex => &mut prefs.codex_model,
                            Provider::Claude => &mut prefs.claude_model,
                            Provider::OpenRouter => &mut prefs.openrouter_model,
                            Provider::Local => &mut prefs.local_model,
                        };
                        if prefs.provider != Provider::Local {
                            ui.selectable_value(model, String::new(), "Provider default");
                        }
                        for name in models {
                            ui.selectable_value(model, name.clone(), name);
                        }
                    });
            });
        } else {
            note(
                ui,
                if prefs.model().is_empty() {
                    "Provider's default model"
                } else {
                    prefs.model()
                },
            );
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add_enabled(
                    !panel.busy() && !panel.archive_busy(),
                    egui::Button::new("Archive").small(),
                )
                .clicked()
                && !preview
            {
                panel.archive_current(prefs, ui.ctx().clone());
            }
            if ui
                .add_enabled(
                    !panel.busy() && !panel.archive_busy(),
                    egui::Button::new("New chat").small(),
                )
                .clicked()
            {
                panel.conversations[index].messages.clear();
                panel.conversations[index].draft.clear();
                panel.conversations[index].usage = Usage::default();
                panel.conversations[index].error.clear();
                panel.focus_draft = true;
            }
        });
    });
    crate::ai_saved_view::effort(ui, panel, prefs);
    ui.add_space(7.0);
    egui::ScrollArea::vertical()
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .id_salt(("ai-messages", index))
        .max_height(250.0)
        .min_scrolled_height(200.0)
        .auto_shrink([false, false])
        .stick_to_bottom(true)
        .show(ui, |ui| {
            if panel.conversations[index].messages.is_empty() {
                ui.add_space(25.0);
                provider_mark(ui, prefs.provider, 36.0);
                ui.add_space(10.0);
                ui.label(RichText::new("What’s on your mind?").size(21.0).strong());
                note(
                    ui,
                    format!(
                        "Ask {} a question, draft something or work through an idea.",
                        prefs.provider.label()
                    ),
                );
                ui.add_space(10.0);
                if panel.conversations[index].account.ready != Some(true)
                    && ui.button("Connect your account").clicked()
                {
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
    if !panel.archive_error.is_empty() {
        note(ui, &panel.archive_error);
    }
    ui.add_space(9.0);
    let busy = panel.busy();
    let response = ui.add_enabled(
        !busy && !panel.archive_busy(),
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
                        !panel.conversations[index].draft.trim().is_empty()
                            && !panel.archive_busy(),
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
            "Chats stay on this device until sent to the selected provider."
        },
    );
}
fn usage(ui: &mut egui::Ui, panel: &mut Panel, prefs: &mut Preferences, preview: bool) {
    crate::ai_overview::show(ui, panel, prefs, preview);
}
fn connections(ui: &mut egui::Ui, panel: &mut Panel, prefs: &mut Preferences, preview: bool) {
    let account = &panel.conversations[prefs.provider.index()].account;
    card(ui, |ui| {
        ui.horizontal(|ui| {
            provider_mark(ui, prefs.provider, 32.0);
            ui.vertical(|ui| {
                ui.label(RichText::new(prefs.provider.label()).size(16.0).strong());
                note(
                    ui,
                    if account.status.is_empty() {
                        "Choose how to connect"
                    } else {
                        &account.status
                    },
                );
            });
        });
        if !account.engine.is_empty() {
            ui.add_space(8.0);
            ui.add(
                egui::Label::new(RichText::new(&account.engine).size(11.0).color(MUTED)).truncate(),
            )
            .on_hover_text(&account.engine);
        }
    });
    ui.add_space(12.0);
    match prefs.provider {
        Provider::Codex | Provider::Claude => {
            note(
                ui,
                if prefs.provider == Provider::Codex {
                    "Uses the Codex engine bundled with ChatGPT, or your installed Codex CLI. Existing sign-in can be reused."
                } else {
                    "Uses your Claude Code installation and its existing sign-in."
                },
            );
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(
                        !panel.busy(),
                        egui::Button::new(if prefs.provider == Provider::Codex {
                            "Sign in with ChatGPT…"
                        } else {
                            "Sign in with Claude…"
                        }),
                    )
                    .clicked()
                    && !preview
                {
                    panel.sign_in(prefs);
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
            ui.add_space(12.0);
            egui::CollapsingHeader::new("Advanced connection").show(ui,|ui|{
                note(ui,"Engine executable");
                let path=if prefs.provider==Provider::Codex {&mut prefs.codex_path}else{&mut prefs.claude_path};
                ui.add(egui::TextEdit::singleline(path).desired_width(f32::INFINITY).hint_text("Automatic detection"));
                ui.horizontal(|ui|{
                    if ui.button("Browse…").clicked()&&!preview {if let Some(file)=rfd::FileDialog::new().add_filter("Provider engine",&["exe"]).pick_file(){*path=file.display().to_string();}}
                    if ui.button("Use automatic").clicked(){path.clear();}
                });
                note(ui,"Desktop packages, per-user installs and npm engines are checked. Choose codex.exe, not the desktop app launcher.");
            });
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
            if !panel.conversations[prefs.provider.index()]
                .models
                .is_empty()
            {
                egui::ComboBox::from_id_salt("local-models")
                    .selected_text("Choose an installed model")
                    .show_ui(ui, |ui| {
                        for model in &panel.conversations[prefs.provider.index()].models {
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
