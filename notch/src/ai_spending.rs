use crate::ai::*;
use crate::ai_dashboard::card;
use egui::RichText;
pub fn show(ui: &mut egui::Ui, chats: &[ChatUsage], selected: bool) {
    let summary = crate::ai_cost::Summary::from_chats(chats);
    card(ui, |ui| {
        ui.label(
            RichText::new("API-equivalent token value")
                .size(13.)
                .strong(),
        );
        ui.label(RichText::new(summary.label()).size(29.));
        ui.label(
            RichText::new(format!(
                "{} covered · {} partial · {} without a price",
                summary.known_chats,
                summary.partial_chats,
                summary
                    .chats
                    .saturating_sub(summary.known_chats + summary.partial_chats)
            ))
            .small()
            .weak(),
        );
        ui.add(egui::Label::new(RichText::new("Current list-rate comparison; your subscription bill is separate.").small().weak()).wrap()).on_hover_text("Provider estimates take precedence. Otherwise cached input and cache writes are priced separately, with known speed/context tiers. One number uses provider estimates or known base rates. Missing context/cache categories can change the actual value; coverage lists unpriced or incomplete records. Rates checked 4 Dec 2026. Historical subscription charges, unreported regional premiums and tool charges are not reconstructed.");
        let mut native = 0.;
        let mut count = 0;
        let mut seen = std::collections::HashSet::new();
        for chat in chats {
            if seen.insert(&chat.id) {
                if let Some(value) = chat.native_usd.filter(|v| v.is_finite() && *v >= 0.) {
                    native += value;
                    count += 1;
                }
            }
        }
        if count > 0 {
            ui.label(
                RichText::new(format!(
                    "Reported API usage: ${native:.2} · {count} {}",
                    if selected {
                        "selected chats"
                    } else {
                        "listed chats"
                    }
                ))
                .small()
                .weak(),
            );
        }
    });
    ui.add_space(10.);
    let mut models: std::collections::BTreeMap<String, Vec<UsageGroup>> = Default::default();
    let mut projects: std::collections::BTreeMap<String, Vec<ChatUsage>> = Default::default();
    let mut seen = std::collections::HashSet::new();
    for chat in chats {
        if !seen.insert(&chat.id) {
            continue;
        }
        projects
            .entry(if chat.project.is_empty() {
                "Other chats".into()
            } else {
                chat.project.clone()
            })
            .or_default()
            .push(chat.clone());
        for group in &chat.groups {
            models
                .entry(if group.model.is_empty() {
                    "Unreported model".into()
                } else {
                    group.model.clone()
                })
                .or_default()
                .push(group.clone());
        }
    }
    ui.columns(2, |cols| {
        card(&mut cols[0], |ui| {
            ui.label(RichText::new("Models · observed tokens").size(13.).strong());
            let mut rows: Vec<_> = models
                .iter()
                .map(|(model, groups)| {
                    (
                        model,
                        groups.iter().fold(0u64, |sum, g| {
                            sum.saturating_add(g.input).saturating_add(g.output)
                        }),
                    )
                })
                .collect();
            rows.sort_by_key(|(_, tokens)| std::cmp::Reverse(*tokens));
            for (model, tokens) in rows.iter().take(6) {
                crate::ai_dashboard::line(ui, model, &crate::ai_cost::compact(*tokens), None);
            }
            if rows.is_empty() {
                ui.label(RichText::new("No model breakdown returned").small().weak());
            }
        });
        card(&mut cols[1], |ui| {
            ui.label(RichText::new("Projects · token value").size(13.).strong());
            let mut rows: Vec<_> = projects
                .iter()
                .map(|(project, chats)| (project, crate::ai_cost::Summary::from_chats(chats)))
                .collect();
            rows.sort_by(|(_, a), (_, b)| b.low.total_cmp(&a.low));
            for (project, value) in rows.iter().take(6) {
                crate::ai_dashboard::line(ui, project, &value.label(), None);
            }
            if rows.is_empty() {
                ui.label(
                    RichText::new("No project breakdown returned")
                        .small()
                        .weak(),
                );
            }
        });
    });
}
