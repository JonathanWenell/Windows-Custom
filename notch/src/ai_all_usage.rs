//! Connected providers share an overview, but their scopes and bills stay distinct.
use crate::ai::*;
use crate::ai_dashboard::{card, provider_color};
use chrono::{Days, NaiveDate};
use egui::{self, Color32, Rect, RichText, Stroke, vec2};
const MUTED: Color32 = Color32::from_rgb(151, 151, 158);
pub fn providers(panel: &Panel) -> Vec<Provider> {
    Provider::ALL
        .into_iter()
        .filter(|p| {
            let a = &panel.conversations[p.index()].account;
            a.ready == Some(true)
                || !a.chats.is_empty()
                || panel.refreshes.checking(*p)
                || !panel.refreshes.errors[p.index()].is_empty()
        })
        .collect()
}
pub fn summary(panel: &Panel, providers: &[Provider]) -> crate::ai_cost::Summary {
    let mut total = crate::ai_cost::Summary::default();
    for provider in providers {
        let value = crate::ai_cost::Summary::from_chats(
            &panel.conversations[provider.index()].account.chats,
        );
        total.low += value.low;
        total.high += value.high;
        total.chats += value.chats;
        total.known_chats += value.known_chats;
        total.partial_chats += value.partial_chats;
        total.priced_groups += value.priced_groups;
        total.unknown_groups += value.unknown_groups;
        total.provider_values += value.provider_values;
        total.tokens = total.tokens.saturating_add(value.tokens);
        total.cached = total.cached.saturating_add(value.cached);
    }
    total
}
pub fn show(ui: &mut egui::Ui, panel: &mut Panel, prefs: &mut Preferences, preview: bool) {
    let providers = providers(panel);
    if providers.is_empty() {
        ui.add_space(16.);
        ui.label(RichText::new("Your AI, together").size(21.).strong());
        ui.label("Connect a provider to see its usage here.");
        if ui.button("Connections").clicked() {
            panel.page = Page::Connections;
        }
        return;
    }
    let value = summary(panel, &providers);
    card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Estimated token value").size(13.).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if crate::ai_chat_ui::icon_button(
                    ui,
                    crate::ai_chat_ui::Icon::Refresh,
                    !Provider::ALL.iter().any(|p| panel.refreshes.checking(*p)),
                    false,
                    "Refresh all connected providers",
                )
                .clicked()
                    && !preview
                {
                    panel.refresh_all(prefs, ui.ctx().clone());
                }
                ui.label(
                    RichText::new(format!("{} providers", providers.len()))
                        .size(12.)
                        .color(MUTED),
                );
            });
        });
        ui.label(RichText::new(value.label()).size(30.));
        ui.label(RichText::new("Available history · API-equivalent estimate").size(12.).color(MUTED)).on_hover_text("A token-value comparison, not your subscription bill. Provider estimates are used when returned. Otherwise verified list rates account for cached input, cache writes and known speed/context tiers. One number uses provider estimates or known base rates. Missing context/cache categories can change the actual value; coverage lists unpriced or incomplete records. Reported API spend is shown separately on each provider.");
        ui.horizontal_wrapped(|ui|{
            ui.label(RichText::new(format!("{} covered · {} partial · {} without a price",value.known_chats,value.partial_chats,value.chats.saturating_sub(value.known_chats+value.partial_chats))).size(11.).color(MUTED));
            ui.menu_button("Coverage",|ui|{
                for provider in &providers{let a=&panel.conversations[provider.index()].account;ui.label(RichText::new(provider.label()).strong().color(provider_color(*provider)));ui.add(egui::Label::new(&a.source).wrap());if !a.data_note.is_empty(){ui.add(egui::Label::new(&a.data_note).wrap());}ui.separator();}
                ui.label("Rates checked 4 Dec 2026. Historical subscription charges and unreported tool/region fees are not reconstructed.");ui.hyperlink_to("OpenAI prices","https://developers.openai.com/api/docs/pricing");ui.hyperlink_to("Claude prices","https://platform.claude.com/docs/en/about-claude/pricing");
            });
        });
    });
    ui.add_space(10.);
    if ui.available_width() >= 620. {
        for pair in providers.chunks(if ui.available_width() >= 1050. { 4 } else { 2 }) {
            ui.columns(pair.len(), |cols| {
                for (ui, provider) in cols.iter_mut().zip(pair) {
                    provider_card(ui, panel, prefs, *provider);
                }
            });
            ui.add_space(10.);
        }
    } else {
        for provider in &providers {
            provider_card(ui, panel, prefs, *provider);
            ui.add_space(10.);
        }
    }
    card(ui, |ui| activity(ui, panel, &providers));
    ui.add_space(10.);
    card(ui, |ui| {
        ui.label(RichText::new("Models · observed tokens").size(13.).strong());
        ui.add_space(6.);
        let mut rows: Vec<_> = providers
            .iter()
            .flat_map(|p| {
                let session = &panel.conversations[p.index()];
                let mut models: std::collections::BTreeMap<String, u64> = Default::default();
                let mut seen = std::collections::HashSet::new();
                if !session.account.chats.is_empty() {
                    for chat in &session.account.chats {
                        if !seen.insert(&chat.id) {
                            continue;
                        }
                        for g in &chat.groups {
                            let amount = models.entry(g.model.clone()).or_default();
                            *amount = amount.saturating_add(g.input).saturating_add(g.output);
                        }
                    }
                } else {
                    for m in &session.metrics.models {
                        models.insert(m.model.clone(), m.tokens);
                    }
                }
                models
                    .into_iter()
                    .map(|(model, tokens)| (*p, model, tokens))
                    .collect::<Vec<_>>()
            })
            .collect();
        rows.sort_by_key(|r| std::cmp::Reverse(r.2));
        if rows.is_empty() {
            ui.label(
                RichText::new("No model breakdown returned yet")
                    .size(12.)
                    .color(MUTED),
            );
        }
        for (provider, model, tokens) in rows.iter().take(8) {
            ui.horizontal(|ui| {
                dot(ui, provider_color(*provider));
                ui.add(
                    egui::Label::new(if model.is_empty() {
                        "Unreported model"
                    } else {
                        model
                    })
                    .truncate(),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(crate::ai_cost::compact(*tokens));
                });
            });
        }
    });
}
fn dot(ui: &mut egui::Ui, color: Color32) {
    let (r, _) = ui.allocate_exact_size(vec2(8., 18.), egui::Sense::hover());
    ui.painter().circle_filled(r.center(), 3., color);
}
fn provider_card(
    ui: &mut egui::Ui,
    panel: &mut Panel,
    prefs: &mut Preferences,
    provider: Provider,
) {
    let mut details = false;
    card(ui, |ui| {
        let a = &panel.conversations[provider.index()].account;
        let color = provider_color(provider);
        ui.horizontal(|ui| {
            dot(ui, color);
            ui.label(RichText::new(provider.label()).size(14.).strong())
                .on_hover_text(format!(
                    "{}\nUpdated: {}",
                    a.source,
                    a.observed
                        .and_then(|t| chrono::DateTime::from_timestamp(t, 0))
                        .map(|d| d
                            .with_timezone(&chrono::Local)
                            .format("%d %b %H:%M")
                            .to_string())
                        .unwrap_or_else(|| "not reported".into())
                ));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if panel.refreshes.checking(provider) {
                    ui.spinner();
                } else {
                    details = ui
                        .add(egui::Button::new("Details ›").small().frame(false))
                        .clicked();
                }
            });
        });
        let cost = crate::ai_cost::Summary::from_chats(&a.chats);
        if cost.known_chats + cost.partial_chats > 0 {
            ui.horizontal(|ui|{
                ui.label(RichText::new(cost.label()).size(23.).color(color));
                ui.label(RichText::new("token value").size(11.).color(MUTED)).on_hover_text(format!("{} covered / {} listed chats. {} partial. Provider subscription billing is separate.",cost.known_chats,cost.chats,cost.partial_chats));
            });
        }
        if let Some(spend) = a.reported_spend {
            ui.label(RichText::new(format!("${spend:.2} reported spend")).size(15.));
            ui.label(RichText::new(&a.spend_scope).size(11.).color(MUTED));
        }
        let mut native = 0.;
        let mut native_count = 0;
        let mut seen = std::collections::HashSet::new();
        for chat in &a.chats {
            if seen.insert(&chat.id) {
                if let Some(value) = chat.native_usd.filter(|v| v.is_finite() && *v >= 0.) {
                    native += value;
                    native_count += 1;
                }
            }
        }
        if native_count > 0 {
            ui.label(
                RichText::new(format!(
                    "${native:.2} reported API usage · {native_count} listed chats"
                ))
                .size(12.),
            );
        }
        if let Some(credits) = a.reset_credits {
            if credits > 0 {
                ui.label(
                    RichText::new(format!("{credits} reset credits · manage in Details"))
                        .size(11.)
                        .color(color),
                );
            }
        }
        if a.limits.is_empty() {
            ui.add_space(6.);
            ui.label(
                RichText::new(if provider == Provider::Local {
                    "Local model · plan limits not reported"
                } else {
                    "Plan limits not returned"
                })
                .size(12.)
                .color(MUTED),
            );
        }
        for limit in &a.limits {
            let stale = limit
                .resets
                .is_some_and(|t| t <= chrono::Utc::now().timestamp());
            ui.add_space(6.);
            ui.horizontal(|ui| {
                ui.add(egui::Label::new(RichText::new(&limit.label).size(12.)).truncate());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(if stale {
                            "Refresh needed".into()
                        } else {
                            limit.used.map_or("—".into(), |v| format!("{v:.0}%"))
                        })
                        .size(12.)
                        .color(color),
                    );
                });
            });
            if let Some(used) = limit.used.filter(|v| !stale && v.is_finite()) {
                let (r, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 3.), egui::Sense::hover());
                ui.painter().rect_filled(r, 2, Color32::from_gray(37));
                ui.painter().rect_filled(
                    Rect::from_min_size(r.min, vec2(r.width() * used.clamp(0., 100.) / 100., 3.)),
                    2,
                    color,
                );
            }
            if let Some(time) = limit
                .resets
                .and_then(|t| chrono::DateTime::from_timestamp(t, 0))
            {
                ui.label(
                    RichText::new(format!(
                        "Resets {}",
                        time.with_timezone(&chrono::Local).format("%a %H:%M")
                    ))
                    .size(11.)
                    .color(MUTED),
                );
            }
            if let Some(remaining) = limit.remaining {
                ui.label(
                    RichText::new(format!("${remaining:.2} remaining"))
                        .size(11.)
                        .color(MUTED),
                );
            }
        }
        if !panel.refreshes.errors[provider.index()].is_empty() {
            ui.add(
                egui::Label::new(
                    RichText::new("Refresh unavailable · last snapshot kept")
                        .size(11.)
                        .color(Color32::from_rgb(207, 163, 105)),
                )
                .wrap(),
            )
            .on_hover_text(&panel.refreshes.errors[provider.index()]);
        }
    });
    if details {
        panel.overview_provider = Some(provider);
        panel.overview_notch = false;
        panel.overview_archive = None;
        prefs.scope_thread = None;
    }
}
fn day(panel: &Panel, provider: Provider, date: NaiveDate) -> Option<u64> {
    let session = &panel.conversations[provider.index()];
    let days = if !session.account.days.is_empty() {
        &session.account.days
    } else {
        &session.metrics.days
    };
    let key = date.to_string();
    days.iter()
        .filter(|d| d.date == key)
        .map(|d| d.tokens)
        .reduce(u64::saturating_add)
}
fn activity(ui: &mut egui::Ui, panel: &Panel, providers: &[Provider]) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Activity · 13 weeks").size(13.).strong());
        for provider in providers {
            dot(ui, provider_color(*provider));
            ui.label(RichText::new(provider.label()).size(11.).color(MUTED));
        }
    });
    ui.add_space(8.);
    let today = chrono::Local::now().date_naive();
    let start = today.checked_sub_days(Days::new(90)).unwrap_or(today);
    let step = ((ui.available_width() / 13.).floor()).clamp(11., 16.);
    let size = step - 3.;
    let (r, _) =
        ui.allocate_exact_size(vec2(ui.available_width(), step * 7.), egui::Sense::hover());
    for i in 0..91 {
        let date = start.checked_add_days(Days::new(i as u64)).unwrap_or(today);
        let cell = Rect::from_min_size(
            r.min + vec2((i / 7) as f32 * step, (i % 7) as f32 * step),
            vec2(size, size),
        );
        ui.painter().rect_filled(cell, 2, Color32::from_gray(24));
        let counts: Vec<_> = providers
            .iter()
            .filter_map(|p| day(panel, *p, date).map(|n| (*p, n)))
            .collect();
        let active: Vec<_> = counts.iter().filter(|(_, n)| *n > 0).collect();
        if !active.is_empty() {
            let band = size / active.len() as f32;
            for (j, (p, _)) in active.iter().enumerate() {
                ui.painter().rect_filled(
                    Rect::from_min_size(cell.min + vec2(0., j as f32 * band), vec2(size, band)),
                    1,
                    provider_color(*p).gamma_multiply(0.75),
                );
            }
        } else if !counts.is_empty() {
            ui.painter().rect_filled(cell, 2, Color32::from_gray(35));
        }
        if date == today {
            ui.painter().rect_stroke(
                cell,
                2,
                Stroke::new(1_f32, Color32::from_gray(145)),
                egui::StrokeKind::Inside,
            );
        }
        let tooltip = counts
            .iter()
            .map(|(p, n)| {
                format!(
                    "{} · {} observed tokens",
                    p.label(),
                    crate::ai_cost::compact(*n)
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        ui.interact(cell, ui.id().with(("all-ai-day", i)), egui::Sense::hover())
            .on_hover_text(format!(
                "{date}\n{}",
                if tooltip.is_empty() {
                    "No data returned"
                } else {
                    &tooltip
                }
            ));
    }
    ui.label(RichText::new("Provider activity where returned; otherwise Notch sessions. Missing days stay unreported.").size(11.).color(MUTED));
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_connected_providers_contribute_without_adding_a_chat_session_twice() {
        let mut panel = Panel::new(std::env::temp_dir().join("notch-aggregate-fixture"));
        for (provider, value) in [(Provider::Codex, 4.), (Provider::Claude, 6.)] {
            let session = &mut panel.conversations[provider.index()];
            session.account.ready = Some(true);
            session.account.chats = vec![ChatUsage {
                id: "one".into(),
                estimated_usd: Some(value),
                ..Default::default()
            }];
            session.usage.cost = Some(value);
        }
        let connected = providers(&panel);
        assert_eq!(connected.len(), 2);
        let total = summary(&panel, &connected);
        assert_eq!(total.low, 10.);
        assert_eq!(total.chats, 2);
    }
}
