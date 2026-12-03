use crate::ai::*;
use crate::ai_dashboard::card;
use egui::RichText;
#[derive(Default)]
struct Row {
    name: String,
    tokens: u64,
    cost: f64,
    priced: bool,
}
pub fn show(ui: &mut egui::Ui, chats: &[ChatUsage], selected: bool) {
    let mut models: Vec<Row> = vec![];
    let mut projects: Vec<Row> = vec![];
    let mut value = 0.;
    let mut priced = 0;
    let mut native = 0.;
    let mut native_count = 0;
    for chat in chats {
        let cost = crate::ai_cost::chat_estimate(chat);
        if let Some(c) = cost {
            value += c;
            priced += 1;
        }
        if let Some(c) = chat.native_usd {
            native += c;
            native_count += 1;
        }
        let project = if chat.project.is_empty() {
            "Other chats"
        } else {
            &chat.project
        };
        if !projects.iter().any(|r| r.name == project) {
            projects.push(Row {
                name: project.into(),
                ..Default::default()
            });
        }
        let project = projects.iter_mut().find(|r| r.name == project).unwrap();
        if let Some(c) = cost {
            project.cost += c;
            project.priced = true;
        }
        let credits = chat
            .groups
            .iter()
            .map(|g| g.estimated_credits)
            .fold(0u64, u64::saturating_add);
        for group in &chat.groups {
            let name = if group.model.is_empty() {
                "Unreported model"
            } else {
                &group.model
            };
            if !models.iter().any(|r| r.name == name) {
                models.push(Row {
                    name: name.into(),
                    ..Default::default()
                });
            }
            let r = models.iter_mut().find(|r| r.name == name).unwrap();
            r.tokens = r
                .tokens
                .saturating_add(group.input)
                .saturating_add(group.output);
            let estimate = if chat.groups.len() == 1 {
                chat.estimated_usd
            } else if credits > 0 {
                chat.estimated_usd
                    .map(|v| v * group.estimated_credits as f64 / credits as f64)
            } else {
                None
            }
            .or_else(|| crate::ai_cost::estimate(group));
            if let Some(v) = estimate {
                r.cost += v;
                r.priced = true;
            }
            project.tokens = project
                .tokens
                .saturating_add(group.input)
                .saturating_add(group.output);
        }
    }
    card(ui, |ui| {
        ui.label(RichText::new("API-equivalent value").size(13.).strong());
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(if priced > 0 {
                    format!("${value:.2}")
                } else {
                    "—".into()
                })
                .size(29.),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(format!("{priced}/{} chats priced", chats.len()))
                        .small()
                        .weak(),
                )
                .on_hover_text(if selected {
                    "Selected account chat"
                } else {
                    "Recent chats listed on this PC; missing costs are excluded"
                });
            });
        });
        ui.add(egui::Label::new(RichText::new("Estimated usage value; your subscription bill is separate.").small().weak())).on_hover_text("Uses provider dollar estimates where returned; otherwise verified standard API token prices for known models. Missing models/speed prices are excluded. Fallback excludes long-context, tool and cache-write premiums. Prices checked 3 Dec 2026. Account-wide tokens are never multiplied by a guessed price.");
        if native_count > 0 {
            ui.label(
                RichText::new(format!(
                    "Reported API usage: ${native:.2} · {native_count} chats"
                ))
                .small()
                .weak(),
            );
        }
    });
    ui.add_space(10.);
    models.sort_by(|a, b| {
        b.cost
            .total_cmp(&a.cost)
            .then_with(|| b.tokens.cmp(&a.tokens))
    });
    projects.sort_by(|a, b| b.cost.total_cmp(&a.cost));
    // Separate borrows keep each card at its column's available width.
    ui.columns(2, |cols| {
        card(&mut cols[0], |ui| rows(ui, "Models", &models));
        card(&mut cols[1], |ui| rows(ui, "Projects", &projects));
    });
}
fn rows(ui: &mut egui::Ui, title: &str, rows: &[Row]) {
    ui.set_min_height(64.);
    ui.label(RichText::new(title).strong().size(13.));
    ui.add_space(6.);
    if rows.is_empty() {
        ui.label(RichText::new("No breakdown returned").small().weak());
    }
    for r in rows.iter().take(4) {
        crate::ai_dashboard::line(
            ui,
            &r.name,
            &if r.priced {
                format!("$ {:.2}", r.cost)
            } else {
                crate::ai_cost::compact(r.tokens)
            },
            None,
        );
    }
}
