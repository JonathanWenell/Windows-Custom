//! All optional AI connections, independent of the provider selected for Chat.
use crate::ai::*;
use crate::ai_dashboard::{card, provider_color, provider_mark};
use egui::{Color32, RichText};
const MUTED: Color32 = Color32::from_rgb(151, 151, 158);
fn note(ui: &mut egui::Ui, text: impl Into<String>) {
    ui.add(egui::Label::new(RichText::new(text).size(12.).color(MUTED)).wrap());
}
pub fn show(ui: &mut egui::Ui, panel: &mut Panel, prefs: &mut Preferences, preview: bool) {
    if !panel.overview_checked && !preview {
        panel.refresh_all(prefs, ui.ctx().clone());
    }
    let columns = if ui.available_width() >= 780. { 2 } else { 1 };
    for group in Provider::ALL.chunks(columns) {
        ui.columns(group.len(), |cols| {
            for (ui, provider) in cols.iter_mut().zip(group) {
                // Editing a card must never switch Chat or move its draft.
                let selected = prefs.provider;
                let mut connection = prefs.clone();
                connection.provider = *provider;
                ui.push_id(("connection", provider.index()), |ui| {
                    card(ui, |ui| {
                        connection_card(ui, panel, &mut connection, preview)
                    })
                });
                connection.provider = selected;
                *prefs = connection;
            }
        });
        ui.add_space(10.);
    }
    if !panel.connection_note.is_empty() {
        note(ui, &panel.connection_note);
    }
}
fn connection_card(ui: &mut egui::Ui, panel: &mut Panel, prefs: &mut Preferences, preview: bool) {
    let provider = prefs.provider;
    let account = &panel.conversations[provider.index()].account;
    let checking = panel.refreshes.checking(provider);
    let ready = account.ready == Some(true) && panel.refreshes.errors[provider.index()].is_empty();
    ui.horizontal(|ui| {
        provider_mark(ui, provider, 28.);
        ui.label(RichText::new(provider.label()).size(15.).strong());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if checking {
                ui.spinner();
            } else {
                ui.label(
                    RichText::new(if ready {
                        "Connected"
                    } else if !panel.refreshes.errors[provider.index()].is_empty() {
                        "Needs attention"
                    } else {
                        "Not connected"
                    })
                    .size(11.)
                    .color(if ready {
                        provider_color(provider)
                    } else {
                        MUTED
                    }),
                )
                .on_hover_text(&account.status);
            }
        });
    });
    ui.add_space(8.);
    ui.horizontal_wrapped(|ui| {
        if matches!(provider, Provider::Codex | Provider::Claude)
            && ui
                .add_enabled(
                    !panel.busy() && panel.login.is_none(),
                    egui::Button::new(if ready {
                        "Sign in again…"
                    } else {
                        "Sign in…"
                    }),
                )
                .clicked()
            && !preview
        {
            panel.sign_in(prefs);
        }
        let allowed = !checking && (provider != Provider::OpenRouter || panel.key_saved);
        if ui
            .add_enabled(
                allowed,
                egui::Button::new(if provider == Provider::Local {
                    "Connect"
                } else {
                    "Check connection"
                }),
            )
            .clicked()
            && !preview
        {
            panel.refresh(prefs, ui.ctx().clone());
        }
    });
    ui.add_space(6.);
    egui::CollapsingHeader::new("Configure").show(ui, |ui| match provider {
        Provider::Codex | Provider::Claude => {
            note(
                ui,
                if provider == Provider::Codex {
                    "Reuses the ChatGPT desktop app's Codex engine or an installed Codex CLI."
                } else {
                    "Reuses your Claude Code installation and sign-in."
                },
            );
            ui.add_space(6.);
            crate::ai_workspace::model_picker(ui, panel, prefs);
            ui.add_space(8.);
            note(ui, "Engine executable");
            let path = if provider == Provider::Codex {
                &mut prefs.codex_path
            } else {
                &mut prefs.claude_path
            };
            ui.add(
                egui::TextEdit::singleline(path)
                    .desired_width(ui.available_width())
                    .hint_text("Automatic detection"),
            );
            ui.horizontal(|ui| {
                if ui.button("Browse…").clicked() && !preview {
                    if let Some(file) = rfd::FileDialog::new()
                        .add_filter("Provider engine", &["exe"])
                        .pick_file()
                    {
                        *path = file.display().to_string();
                    }
                }
                if ui.button("Use automatic").clicked() {
                    path.clear();
                }
            });
            ui.hyperlink_to(
                "Install / help",
                if provider == Provider::Codex {
                    "https://developers.openai.com/codex/cli/"
                } else {
                    "https://code.claude.com/docs/en/setup"
                },
            );
        }
        Provider::OpenRouter => {
            note(
                ui,
                if panel.key_saved {
                    "An encrypted API key is saved for your Windows user."
                } else {
                    "Add your own API key. Requests can use your OpenRouter credits."
                },
            );
            ui.add_space(6.);
            ui.add(
                egui::TextEdit::singleline(&mut panel.key_input)
                    .password(true)
                    .hint_text("API key")
                    .desired_width(ui.available_width()),
            );
            ui.horizontal_wrapped(|ui| {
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
                    .add_enabled(
                        panel.key_saved && !panel.busy(),
                        egui::Button::new("Remove key"),
                    )
                    .clicked()
                    && !preview
                {
                    if let Err(e) = panel.remove_key() {
                        panel.connection_note = e;
                    }
                }
            });
            ui.add_space(6.);
            crate::ai_workspace::model_picker(ui, panel, prefs);
        }
        Provider::Local => {
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut prefs.local_api, LocalApi::Ollama, "Ollama");
                ui.selectable_value(&mut prefs.local_api, LocalApi::OpenAi, "OpenAI compatible");
            });
            ui.add(
                egui::TextEdit::singleline(&mut prefs.local_url)
                    .hint_text("http://127.0.0.1:11434")
                    .desired_width(ui.available_width()),
            );
            note(ui, "Loopback only · Ollama 11434 · LM Studio 1234");
            crate::ai_workspace::model_picker(ui, panel, prefs);
        }
    });
    if !panel.refreshes.errors[provider.index()].is_empty() {
        ui.add_space(5.);
        note(ui, &panel.refreshes.errors[provider.index()]);
    }
    ui.ctx().data_mut(|d| {
        d.insert_temp(
            egui::Id::new(("ai-connection-card", provider.index())),
            ui.min_rect(),
        )
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    use egui::vec2;
    #[test]
    fn all_provider_cards_render_without_changing_the_chat_provider_or_draft() {
        let ctx = egui::Context::default();
        let mut panel = Panel::new(std::env::temp_dir().join("notch-connection-ui-fixture"));
        let mut prefs = Preferences::default();
        prefs.provider = Provider::Claude;
        panel.conversations[1].draft = "Keep this draft".into();
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    vec2(880., 560.),
                )),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default()
                    .show(ctx, |ui| show(ui, &mut panel, &mut prefs, true));
            },
        );
        assert_eq!(prefs.provider, Provider::Claude);
        assert_eq!(panel.conversations[1].draft, "Keep this draft");
        for p in Provider::ALL {
            let r = ctx
                .data(|d| {
                    d.get_temp::<egui::Rect>(egui::Id::new(("ai-connection-card", p.index())))
                })
                .unwrap();
            assert!(r.bottom() < 560., "{r:?}");
        }
    }
}
