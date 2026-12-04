use crate::ai::*;
use egui::RichText;
pub fn show(ui: &mut egui::Ui, panel: &mut Panel, prefs: &mut Preferences, preview: bool) {
    if !panel.overview_checked && !preview {
        panel.refresh_all(prefs, ui.ctx().clone());
    }
    if let Some(provider) = panel.overview_provider {
        ui.horizontal(|ui| {
            if ui.button("‹ All providers").clicked() {
                panel.overview_provider = None;
            }
            ui.label(
                RichText::new(provider.label())
                    .strong()
                    .color(crate::ai_dashboard::provider_color(provider)),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if crate::ai_chat_ui::icon_button(
                    ui,
                    crate::ai_chat_ui::Icon::Refresh,
                    !panel.refreshes.checking(provider),
                    false,
                    "Refresh this provider",
                )
                .clicked()
                    && !preview
                {
                    let mut connection = prefs.clone();
                    connection.provider = provider;
                    panel.refresh(&connection, ui.ctx().clone());
                }
            });
        });
        ui.add_space(10.);
        let mut detail = prefs.clone();
        detail.provider = provider;
        provider_detail(ui, panel, &mut detail, preview);
        prefs.scope_thread = detail.scope_thread;
        prefs.history_limit = detail.history_limit;
    } else {
        crate::ai_all_usage::show(ui, panel, prefs, preview);
    }
}
fn provider_detail(ui: &mut egui::Ui, panel: &mut Panel, prefs: &mut Preferences, preview: bool) {
    ui.horizontal_wrapped(|ui| {
        if ui
            .selectable_label(
                !panel.overview_notch && prefs.scope_thread.is_none(),
                if prefs.provider == Provider::Claude {
                    "On this PC"
                } else {
                    "Account"
                },
            )
            .clicked()
        {
            prefs.scope_thread = None;
            panel.overview_notch = false;
            panel.overview_archive = None;
        }
        if ui
            .selectable_label(
                panel.overview_notch && panel.overview_archive.is_none(),
                "This Notch chat",
            )
            .clicked()
        {
            panel.overview_notch = true;
            panel.overview_archive = None;
        }
        if matches!(prefs.provider, Provider::Codex | Provider::Claude) {
            let a = &panel.conversations[prefs.provider.index()].account;
            let label = prefs
                .scope_thread
                .as_ref()
                .and_then(|id| a.chats.iter().find(|c| &c.id == id))
                .map(|c| c.title.clone())
                .unwrap_or_else(|| "Specific account chat".into());
            egui::ComboBox::from_id_salt("usage-chat-scope")
                .width(170.)
                .selected_text(label)
                .show_ui(ui, |ui| {
                    if a.chats.is_empty() {
                        ui.label("Refresh to load recent chats");
                    }
                    for chat in &a.chats {
                        if ui
                            .selectable_label(
                                prefs.scope_thread.as_deref() == Some(&chat.id),
                                &chat.title,
                            )
                            .on_hover_text(format!("{} · {}", chat.project, chat.model))
                            .clicked()
                        {
                            prefs.scope_thread = Some(chat.id.clone());
                            panel.overview_notch = false;
                            panel.overview_archive = None;
                        }
                    }
                });
        }
    });
    if prefs.provider == Provider::Claude {
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("Local history is separate from your plan quota.")
                    .small()
                    .weak(),
            );
            ui.hyperlink_to("Open account usage", "https://claude.ai/settings/usage");
        });
    }
    ui.add_space(9.);
    let session = &panel.conversations[prefs.provider.index()];
    let mut view = scoped_view(session, prefs.scope_thread.as_deref());
    let mut scope = if prefs.scope_thread.is_some() {
        "Selected chat"
    } else {
        "Account"
    };
    if panel.overview_notch {
        scope = "Current chat";
        view.account.days.clear();
        view.account.lifetime_tokens = None;
        view.account.streak = None;
        if let Some(chat) = panel
            .overview_archive
            .and_then(|id| panel.archives.iter().find(|a| a.id == id))
        {
            view.usage = chat.usage.clone();
            view.account.ready = Some(true);
            ui.label(
                RichText::new(format!("Saved chat · {}", chat.title))
                    .small()
                    .weak(),
            );
        }
        view.metrics.models = vec![];
        if view.usage.input > 0 || view.usage.output > 0 || view.usage.cost.is_some() {
            view.metrics.models.push(ModelUsage {
                model: if prefs.model().is_empty() {
                    "Provider default"
                } else {
                    prefs.model()
                }
                .into(),
                tokens: view.usage.input.saturating_add(view.usage.output),
                requests: 1,
                cost: view.usage.cost,
            });
        }
    }
    if crate::ai_dashboard::show(ui, &view, prefs, scope) {
        panel.page = Page::Connections;
    }
    if prefs.provider == Provider::Codex
        && !panel.overview_notch
        && prefs.scope_thread.is_none()
        && prefs.history_limit < 100
    {
        ui.add_space(8.);
        if ui.add_enabled(!panel.busy(),egui::Button::new("Read 100 recent chats")).on_hover_text("Reads usage metadata for up to 100 locally listed chats. It does not retrieve messages or run a model.").clicked()&&!preview{prefs.history_limit=100;panel.refresh(prefs,ui.ctx().clone());}
    }
    if prefs.provider == Provider::Codex {
        let credits = panel.conversations[0].account.reset_credits;
        let expiry = panel.conversations[0].account.reset_expiry;
        if credits.is_some() || panel.reset_key.is_some() {
            ui.add_space(10.);
            crate::ai_dashboard::card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Account resets").strong());
                    ui.label(
                        RichText::new(
                            credits
                                .map(|n| format!("{n} available"))
                                .unwrap_or("Pending confirmation".into()),
                        )
                        .small()
                        .weak(),
                    );
                });
                if let Some(t) = expiry.and_then(|t| chrono::DateTime::from_timestamp(t, 0)) {
                    ui.label(
                        RichText::new(format!(
                            "Next expires {}",
                            t.with_timezone(&chrono::Local).format("%d %b")
                        ))
                        .small()
                        .weak(),
                    );
                }
                if panel.reset_review {
                    ui.label("Use one reset credit on this ChatGPT account? The provider chooses the eligible window.");
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(
                                !panel.busy(),
                                egui::Button::new(if panel.reset_key.is_some() {
                                    "Retry same reset request"
                                } else {
                                    "Use 1 credit"
                                }),
                            )
                            .clicked()
                            && !preview
                        {
                            panel.use_reset(prefs, ui.ctx().clone());
                        }
                        if ui.button("Cancel").clicked() {
                            panel.reset_review = false;
                        }
                    });
                } else if ui
                    .add_enabled(
                        !panel.busy() && (credits.unwrap_or(0) > 0 || panel.reset_key.is_some()),
                        egui::Button::new(if panel.reset_key.is_some() {
                            "Confirm pending reset…"
                        } else {
                            "Use a reset…"
                        }),
                    )
                    .clicked()
                {
                    panel.reset_review = true;
                }
            });
        }
    }
    if !panel.connection_note.is_empty() {
        ui.add_space(8.);
        ui.add(egui::Label::new(RichText::new(&panel.connection_note).small()).wrap());
    }
}
fn scoped_view(session: &Conversation, selected: Option<&str>) -> Conversation {
    let mut view = Conversation {
        usage: session.usage.clone(),
        account: session.account.clone(),
        models: session.models.clone(),
        metrics: session.metrics.clone(),
        ..Default::default()
    };
    view.account.selected_chat = selected.and_then(|id| {
        session
            .account
            .chats
            .iter()
            .find(|chat| chat.id == id)
            .cloned()
    });
    view
}
#[cfg(test)]
mod scope_tests {
    use super::*;
    #[test]
    fn selecting_chat_usage_preserves_the_account_snapshot_and_combined_totals() {
        let session = Conversation {
            account: Account {
                chats: vec![
                    ChatUsage {
                        id: "one".into(),
                        estimated_usd: Some(2.),
                        ..Default::default()
                    },
                    ChatUsage {
                        id: "two".into(),
                        estimated_usd: Some(3.),
                        ..Default::default()
                    },
                ],
                days: vec![Daily {
                    date: "2026-12-04".into(),
                    tokens: 500,
                }],
                ..Default::default()
            },
            ..Default::default()
        };
        let selected = scoped_view(&session, Some("one"));
        assert_eq!(
            selected.account.selected_chat.unwrap().estimated_usd,
            Some(2.)
        );
        assert!(session.account.selected_chat.is_none());
        assert_eq!(
            crate::ai_cost::Summary::from_chats(&session.account.chats).low,
            5.
        );
        let all = scoped_view(&session, None);
        assert_eq!(all.account.days[0].tokens, 500);
        assert_eq!(all.account.chats.len(), 2);
    }
}
