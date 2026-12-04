use crate::ai::*;
use crate::ai_dashboard::provider_mark;
use egui::{self, Color32, RichText, vec2};
const MUTED: Color32 = Color32::from_rgb(170, 170, 176);
fn note(ui: &mut egui::Ui, text: impl Into<String>) {
    ui.label(RichText::new(text).size(12.0).color(MUTED));
}
pub fn show(ui: &mut egui::Ui, panel: &mut Panel, prefs: &mut Preferences, preview: bool) {
    let bounds = ui.available_rect_before_wrap();
    ui.ctx().data_mut(|d| {
        d.insert_temp(egui::Id::new("ai-render-preview"), preview);
        d.insert_temp(egui::Id::new("ai-syntax-pending"), false);
        d.insert_temp(egui::Id::new("ai-pane-rect"), bounds);
        d.remove::<egui::Rect>(egui::Id::new("ai-transcript-rect"));
        d.remove::<egui::Rect>(egui::Id::new("ai-composer-rect"));
    });
    if !preview
        && !panel.busy()
        && !panel.checked[prefs.provider.index()]
        && (prefs.provider != Provider::OpenRouter || panel.key_saved)
    {
        panel.refresh(prefs, ui.ctx().clone());
    }
    let old_provider = prefs.provider;
    ui.spacing_mut().item_spacing = vec2(6., 6.);
    let widgets = &mut ui.visuals_mut().widgets;
    widgets.inactive.corner_radius = egui::CornerRadius::same(7);
    widgets.hovered.corner_radius = egui::CornerRadius::same(7);
    widgets.active.corner_radius = egui::CornerRadius::same(7);
    let wide = ui.available_width() >= 640.;
    ui.horizontal(|ui| {
        if panel.page == Page::Usage {
            ui.label(RichText::new("All AI").size(14.).strong());
            for provider in crate::ai_all_usage::providers(panel) {
                let (r, _) = ui.allocate_exact_size(vec2(8., 24.), egui::Sense::hover());
                ui.painter().circle_filled(
                    r.center(),
                    3.,
                    crate::ai_dashboard::provider_color(provider),
                );
            }
            ui.add_space(12.);
        } else {
            provider_mark(ui, prefs.provider, 24.);
            ui.add_enabled_ui(!panel.busy(), |ui| {
                egui::ComboBox::from_id_salt("ai-provider")
                    .selected_text(prefs.provider.label())
                    .width(112.)
                    .show_ui(ui, |ui| {
                        for provider in Provider::ALL {
                            ui.selectable_value(&mut prefs.provider, provider, provider.label());
                        }
                    });
            });
        }
        if wide {
            ui.add_space(10.);
            navigation(ui, panel);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if panel.busy() || panel.refreshes.checking(prefs.provider) {
                ui.spinner();
            } else if panel.page != Page::Chat
                && ui
                    .add(egui::Button::new("Refresh").small().frame(false))
                    .on_hover_text("Read account details; no model request")
                    .clicked()
                && !preview
            {
                if panel.page == Page::Usage {
                    panel.refresh_all(prefs, ui.ctx().clone());
                } else {
                    panel.refresh(prefs, ui.ctx().clone());
                }
            } else if panel.page != Page::Usage {
                let session = &panel.conversations[prefs.provider.index()];
                let ready = session.account.ready == Some(true)
                    && panel.refreshes.errors[prefs.provider.index()].is_empty();
                let label = if ready {
                    "Connected"
                } else if !panel.refreshes.errors[prefs.provider.index()].is_empty() {
                    "Needs attention"
                } else {
                    "Connection"
                };
                let color = if ready {
                    Color32::from_rgb(143, 195, 161)
                } else {
                    MUTED
                };
                let (rect, response) = ui.allocate_exact_size(vec2(22., 24.), egui::Sense::click());
                ui.painter().circle_filled(rect.center(), 3., color);
                if response
                    .on_hover_text(format!("{label}\n{}", session.account.status))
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
    if !wide {
        ui.horizontal(|ui| navigation(ui, panel));
    }
    ui.add_space(6.);
    crate::ai_chat_ui::rule(ui);
    ui.add_space(8.);
    let pane = ui.available_rect_before_wrap();
    if panel.page == Page::Chat {
        chat(ui, panel, prefs, preview);
    } else if panel.page == Page::Archives && panel.archive_view.is_some() {
        crate::ai_saved_view::reader(ui, panel, prefs, preview);
    } else {
        egui::ScrollArea::vertical()
            .id_salt(("ai-page", panel.page as u8, prefs.provider.index()))
            .max_height(pane.height())
            .min_scrolled_height(0.)
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| match panel.page {
                Page::Usage => usage(ui, panel, prefs, preview),
                Page::Connections => connections(ui, panel, prefs, preview),
                Page::Archives => crate::ai_saved_view::archives(ui, panel, prefs, preview),
                Page::Chat => {}
            });
    }
}
fn navigation(ui: &mut egui::Ui, panel: &mut Panel) {
    for (page, label) in [
        (Page::Chat, "Chat"),
        (Page::Usage, "Overview"),
        (Page::Connections, "Connection"),
        (Page::Archives, "Saved"),
    ] {
        ui.selectable_value(&mut panel.page, page, label);
    }
}
pub fn height(_ctx: &egui::Context, _prefs: &Preferences, _page: Page) -> f32 {
    640.
}
fn chat(ui: &mut egui::Ui, panel: &mut Panel, prefs: &mut Preferences, preview: bool) {
    crate::ai_workspace::show(ui, panel, prefs, preview, chat_contents);
}
fn chat_contents(ui: &mut egui::Ui, panel: &mut Panel, prefs: &mut Preferences, preview: bool) {
    use crate::ai_chat_ui::{self as chat_ui, Icon};
    let index = prefs.provider.index();
    let rect = ui.available_rect_before_wrap();
    let session = &panel.conversations[index];
    let error = if !session.error.is_empty() {
        session.error.clone()
    } else {
        panel.archive_error.clone()
    };
    let composer_height = chat_ui::composer_height(&session.draft, rect.width()).min(rect.height());
    let transcript = chat_ui::reading_rect(rect, composer_height, !error.is_empty());
    let viewport = chat_ui::transcript(
        ui,
        transcript,
        ("ai-messages", index),
        session
            .messages
            .iter()
            .map(|m| (m.role, m.content.as_str())),
        true,
        prefs.provider,
    );
    ui.ctx()
        .data_mut(|d| d.insert_temp(egui::Id::new("ai-transcript-rect"), viewport));
    if session.messages.is_empty() {
        chat_ui::empty(ui, transcript, prefs.provider.label());
    }
    let busy = panel.busy();
    let stopping = panel.stopping();
    if panel.generating()
        && session
            .messages
            .last()
            .is_some_and(|m| m.role != "user" && m.content.is_empty())
    {
        ui.painter().text(
            transcript.left_bottom() - vec2(0., 12.),
            egui::Align2::LEFT_BOTTOM,
            "Responding…",
            egui::FontId::proportional(13.),
            MUTED,
        );
    }
    if !error.is_empty() {
        let error_rect = egui::Rect::from_min_size(
            egui::pos2(rect.left(), transcript.bottom() + 4.),
            vec2(rect.width(), 20.),
        );
        ui.put(
            error_rect,
            egui::Label::new(
                RichText::new(&error)
                    .size(12.)
                    .color(Color32::from_rgb(211, 166, 111)),
            )
            .truncate(),
        )
        .on_hover_text(&error);
    }
    let composer = egui::Rect::from_min_max(
        egui::pos2(rect.left(), rect.bottom() - composer_height),
        rect.max,
    );
    ui.ctx()
        .data_mut(|d| d.insert_temp(egui::Id::new("ai-composer-rect"), composer));
    let focused = ui.ctx().data(|d| {
        d.get_temp::<bool>(egui::Id::new("ai-composer-focused"))
            .unwrap_or(false)
    });
    ui.painter()
        .rect_filled(composer, 12, Color32::from_gray(19));
    ui.painter().rect_stroke(
        composer,
        12,
        egui::Stroke::new(1_f32, Color32::from_gray(if focused { 66 } else { 39 })),
        egui::StrokeKind::Inside,
    );
    let text = egui::Rect::from_min_max(
        composer.min + vec2(12., 9.),
        egui::pos2(composer.right() - 48., composer.bottom() - 9.),
    );
    let mut input = chat_ui::child(ui, text, "chat-composer-input");
    let archive_busy = panel.archive_busy();
    let response = egui::ScrollArea::vertical()
        .id_salt(("draft-scroll", index))
        .max_height(text.height())
        .min_scrolled_height(0.)
        .auto_shrink([false, false])
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .show(&mut input, |ui| {
            ui.add_enabled(
                !busy && !archive_busy,
                egui::TextEdit::multiline(&mut panel.conversations[index].draft)
                    .id_salt(("chat-draft", index))
                    .desired_width(text.width())
                    .desired_rows(1)
                    .font(egui::FontId::proportional(14.))
                    .hint_text(format!("Message {}…", prefs.provider.label()))
                    .frame(false)
                    .margin(vec2(0., 0.))
                    .return_key(egui::KeyboardShortcut::new(
                        egui::Modifiers::SHIFT,
                        egui::Key::Enter,
                    )),
            )
        })
        .inner;
    if panel.focus_draft {
        response.request_focus();
        panel.focus_draft = false;
    }
    let has_focus = response.has_focus();
    ui.ctx()
        .data_mut(|d| d.insert_temp(egui::Id::new("ai-composer-focused"), has_focus));
    let enter = response.has_focus()
        && ui.input(|i| i.key_pressed(egui::Key::Enter) && !i.modifiers.shift && !i.modifiers.ctrl);
    let button = egui::Rect::from_center_size(
        egui::pos2(composer.right() - 24., composer.bottom() - 24.),
        vec2(28., 28.),
    );
    let mut action = chat_ui::child(ui, button, "chat-composer-action");
    let ready = !panel.conversations[index].draft.trim().is_empty() && !archive_busy;
    let response = chat_ui::icon_button(
        &mut action,
        if busy { Icon::Stop } else { Icon::Send },
        if busy { !stopping } else { ready },
        false,
        if busy {
            "Stop response"
        } else {
            "Send · Enter\nNew line · Shift+Enter"
        },
    );
    if busy && response.clicked() {
        panel.cancel();
    }
    if !busy && (response.clicked() || enter) && ready && !preview {
        panel.send_chat(prefs, ui.ctx().clone());
    }
}
fn usage(ui: &mut egui::Ui, panel: &mut Panel, prefs: &mut Preferences, preview: bool) {
    crate::ai_overview::show(ui, panel, prefs, preview);
}
fn connections(ui: &mut egui::Ui, panel: &mut Panel, prefs: &mut Preferences, preview: bool) {
    let account = &panel.conversations[prefs.provider.index()].account;
    egui::Frame::new().show(ui, |ui| {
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
            note(ui, "Model");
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
    if !panel.refreshes.errors[prefs.provider.index()].is_empty() {
        note(ui, &panel.refreshes.errors[prefs.provider.index()]);
    }
    if !session.error.is_empty() {
        note(ui, &session.error);
    }
}
