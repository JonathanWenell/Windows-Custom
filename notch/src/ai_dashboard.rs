use crate::ai::*;
use chrono::{Datelike, Days, NaiveDate};
use egui::{Align2, Color32, Rect, RichText, Sense, Stroke, pos2, vec2};
const TEXT: Color32 = Color32::from_rgb(232, 232, 235);
const MUTED: Color32 = Color32::from_rgb(151, 151, 158);
const SURFACE: Color32 = Color32::from_rgb(18, 18, 20);
const BLUE: Color32 = Color32::from_rgb(133, 151, 220);
pub fn card<R>(ui: &mut egui::Ui, body: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::new()
        .fill(SURFACE)
        .corner_radius(16)
        .inner_margin(14)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            body(ui)
        })
        .inner
}
pub fn provider_mark(ui: &mut egui::Ui, p: Provider, size: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    let c = r.center();
    let color = match p {
        Provider::Codex => Color32::from_gray(211),
        Provider::Claude => Color32::from_rgb(197, 134, 108),
        Provider::OpenRouter => BLUE,
        Provider::Local => Color32::from_rgb(145, 186, 164),
    };
    ui.painter().rect_filled(r, 9, Color32::from_gray(27));
    if p == Provider::Claude {
        for i in 0..10 {
            let a = i as f32 * std::f32::consts::TAU / 10.;
            let d = vec2(a.cos(), a.sin());
            ui.painter().line_segment(
                [c + d * size * 0.09, c + d * size * 0.30],
                Stroke::new(1.5_f32, color),
            );
        }
    } else if p == Provider::Local {
        let chip = r.shrink(size * 0.28);
        ui.painter().rect_stroke(
            chip,
            2,
            Stroke::new(1.2_f32, color),
            egui::StrokeKind::Inside,
        );
        for d in [-0.12, 0.12] {
            for sign in [-1., 1.] {
                ui.painter().line_segment(
                    [
                        c + vec2(size * d, sign * size * 0.22),
                        c + vec2(size * d, sign * size * 0.32),
                    ],
                    Stroke::new(1.0_f32, color),
                );
            }
        }
    } else {
        let n = if p == Provider::Codex { 6 } else { 3 };
        for i in 0..n {
            let a = i as f32 * std::f32::consts::TAU / n as f32;
            let b = a + std::f32::consts::TAU / n as f32;
            ui.painter().line_segment(
                [
                    c + vec2(a.cos(), a.sin()) * size * 0.25,
                    c + vec2(b.cos(), b.sin()) * size * 0.25,
                ],
                Stroke::new(1.3_f32, color),
            );
        }
    }
}
fn note(ui: &mut egui::Ui, s: impl Into<String>) {
    ui.label(RichText::new(s).size(12.).color(MUTED));
}
fn title(ui: &mut egui::Ui, s: &str) {
    ui.label(RichText::new(s).size(13.).strong().color(TEXT));
}
fn short(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.1}m", n as f64 / 1e6)
    } else if n >= 10_000 {
        format!("{:.1}k", n as f64 / 1e3)
    } else {
        n.to_string()
    }
}
fn line(ui: &mut egui::Ui, label: &str, value: &str, bar: Option<f32>) {
    let (r, response) = ui.allocate_exact_size(vec2(ui.available_width(), 25.), Sense::hover());
    let value_g = ui
        .painter()
        .layout_no_wrap(value.into(), egui::FontId::proportional(12.), MUTED);
    let right = pos2(
        r.right() - value_g.size().x,
        r.center().y - value_g.size().y * 0.5,
    );
    let text = ui
        .painter()
        .layout_no_wrap(label.into(), egui::FontId::proportional(12.), TEXT);
    ui.painter()
        .with_clip_rect(Rect::from_min_max(
            r.min,
            pos2((right.x - 12.).max(r.left()), r.bottom()),
        ))
        .galley(
            pos2(r.left(), r.center().y - text.size().y * 0.5),
            text,
            TEXT,
        );
    ui.painter().galley(right, value_g, MUTED);
    if let Some(value) = bar {
        let rail = Rect::from_min_size(pos2(r.right() - 74., r.bottom() - 2.), vec2(74., 2.));
        ui.painter().rect_filled(rail, 1, Color32::from_gray(35));
        ui.painter().rect_filled(
            Rect::from_min_size(rail.min, vec2(74. * value.clamp(0., 1.), 2.)),
            1,
            BLUE,
        );
    }
    response.on_hover_text(format!("{label} · {value}"));
}
pub fn show(ui: &mut egui::Ui, session: &Conversation, prefs: &Preferences) -> bool {
    let a = &session.account;
    let mut connect = false;
    if a.ready != Some(true) {
        card(ui, |ui| {
            title(
                ui,
                if session.error.is_empty() {
                    "Your AI, connected"
                } else {
                    "Connection needs attention"
                },
            );
            ui.add_space(6.);
            note(
                ui,
                if session.error.is_empty() {
                    format!(
                        "Connect {} to see the details it reports.",
                        prefs.provider.label()
                    )
                } else {
                    session.error.clone()
                },
            );
            ui.add_space(8.);
            connect = ui.button("Open connection").clicked();
        });
        ui.add_space(10.);
    }
    if !a.limits.is_empty() {
        card(ui, |ui| {
            ui.horizontal(|ui| {
                title(ui, "Limits");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    note(
                        ui,
                        if a.plan.is_empty() {
                            prefs.provider.label()
                        } else {
                            &a.plan
                        },
                    );
                });
            });
            ui.add_space(9.);
            for limits in a.limits.chunks(2) {
                ui.columns(limits.len(), |cols| {
                    for (ui, limit) in cols.iter_mut().zip(limits) {
                        let stale = limit
                            .resets
                            .is_some_and(|t| t <= chrono::Utc::now().timestamp());
                        if let Some(used) = limit.used.filter(|_| !stale) {
                            line(ui, &limit.label, &format!("{used:.0}% used"), None);
                            let (r, _) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 3.),
                                Sense::hover(),
                            );
                            ui.painter().rect_filled(r, 2, Color32::from_gray(37));
                            ui.painter().rect_filled(
                                Rect::from_min_size(r.min, vec2(r.width() * used / 100., 3.)),
                                2,
                                Color32::from_rgb(174, 184, 209),
                            );
                        } else {
                            note(
                                ui,
                                if stale {
                                    "Snapshot expired"
                                } else {
                                    "Usage not reported"
                                },
                            );
                        }
                        if let Some(remaining) = limit.remaining {
                            note(
                                ui,
                                limit
                                    .total
                                    .map(|t| format!("${remaining:.2} left of ${t:.2}"))
                                    .unwrap_or_else(|| format!("${remaining:.2} remaining")),
                            );
                        }
                        if let Some(time) = limit
                            .resets
                            .and_then(|t| chrono::DateTime::from_timestamp(t, 0))
                        {
                            note(
                                ui,
                                format!(
                                    "{} {}",
                                    if stale { "Refresh after" } else { "Resets" },
                                    time.with_timezone(&chrono::Local).format("%a %H:%M")
                                ),
                            );
                        }
                    }
                });
                ui.add_space(7.);
            }
            if let Some(t) = a.observed {
                let age = chrono::Utc::now().timestamp().saturating_sub(t).max(0);
                let label = if age < 60 {
                    "Updated just now".into()
                } else {
                    format!("Updated {} min ago", age / 60)
                };
                ui.add(egui::Label::new(
                    RichText::new(label).size(11.).color(MUTED),
                ))
                .on_hover_text(&a.source);
            }
        });
        ui.add_space(10.);
    }
    ui.columns(2, |cols| {
        card(&mut cols[0], |ui| {
            ui.set_min_height(
                if session.metrics.models.len() > 1 || session.usage.cost.is_some() {
                    118.0
                } else {
                    100.0
                },
            );
            ui.spacing_mut().item_spacing.y = 2.0;
            title(ui, "Models");
            ui.add_space(7.);
            if !session.metrics.models.is_empty() {
                let mut models = session.metrics.models.clone();
                models.sort_by_key(|m| std::cmp::Reverse(m.tokens));
                let largest = models.iter().map(|m| m.tokens).max().unwrap_or(1).max(1);
                for m in models.iter().take(3) {
                    line(
                        ui,
                        &m.model,
                        &m.cost
                            .map(|c| format!("${c:.2}"))
                            .unwrap_or_else(|| short(m.tokens)),
                        Some(m.tokens as f32 / largest as f32),
                    );
                }
                note(ui, "Reported here · this run");
            } else {
                line(
                    ui,
                    if prefs.model().is_empty() {
                        "Provider default"
                    } else {
                        prefs.model()
                    },
                    "—",
                    None,
                );
                if !session.models.is_empty() {
                    note(ui, format!("{} models available", session.models.len()));
                } else {
                    note(ui, "Usage appears after a reply");
                }
            }
        });
        card(&mut cols[1], |ui| {
            ui.set_min_height(
                if session.metrics.models.len() > 1 || session.usage.cost.is_some() {
                    118.0
                } else {
                    100.0
                },
            );
            ui.spacing_mut().item_spacing.y = 2.0;
            title(ui, "This chat");
            ui.add_space(7.);
            let reported =
                session.usage.input > 0 || session.usage.output > 0 || session.usage.cost.is_some();
            ui.columns(2, |cols| {
                for (col, (label, n)) in cols.iter_mut().zip([
                    ("Input tokens", session.usage.input),
                    ("Output tokens", session.usage.output),
                ]) {
                    col.label(
                        RichText::new(if reported { short(n) } else { "—".into() })
                            .size(21.0)
                            .color(TEXT),
                    );
                    note(col, label);
                }
            });
            if session.usage.cached > 0 {
                line(ui, "Cached", &short(session.usage.cached), None);
            }
            if let Some(c) = session.usage.cost {
                line(ui, "Reported value", &format!("${c:.4}"), None);
            }
        });
    });
    ui.add_space(10.);
    card(ui, |ui| activity(ui, session));
    if let Some(credits) = a.reset_credits {
        ui.add_space(10.);
        card(ui, |ui| {
            ui.horizontal(|ui| {
                title(ui, "Resets");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(credits.to_string()).size(13.).color(BLUE));
                });
            });
            ui.add_space(5.);
            note(
                ui,
                if credits == 1 {
                    "1 available reset".into()
                } else {
                    format!("{credits} available resets")
                },
            );
            if let Some(time) = a
                .reset_expiry
                .and_then(|t| chrono::DateTime::from_timestamp(t, 0))
            {
                note(
                    ui,
                    format!(
                        "Next expires {}",
                        time.with_timezone(&chrono::Local).format("%d %b")
                    ),
                );
            }
            ui.add_space(7.);
            ui.hyperlink_to("Manage in ChatGPT", "https://chatgpt.com")
                .on_hover_text("Reset credits are managed by ChatGPT. Notch doesn’t consume them.");
        });
    } else if prefs.provider == Provider::Local {
        ui.add_space(8.);
        note(
            ui,
            "Local server · no subscription limit is supplied by Notch",
        );
    }
    connect
}
pub fn cells(days: &[Daily], today: NaiveDate) -> Vec<(NaiveDate, Option<u64>)> {
    let start = today
        .checked_sub_days(Days::new(
            today.weekday().num_days_from_monday() as u64 + 84,
        ))
        .unwrap_or(today);
    (0..91)
        .map(|i| {
            let date = start.checked_add_days(Days::new(i)).unwrap_or(start);
            let key = date.format("%Y-%m-%d").to_string();
            let tokens = days.iter().find(|d| d.date == key).map(|d| d.tokens);
            (date, tokens)
        })
        .collect()
}
fn activity(ui: &mut egui::Ui, session: &Conversation) {
    let a = &session.account;
    let provider = !a.days.is_empty();
    let days = if provider {
        &a.days
    } else {
        &session.metrics.days
    };
    ui.horizontal(|ui| {
        title(ui, "Activity");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if let Some(streak) = a.streak {
                note(ui, format!("{streak} day streak"));
            }
        });
    });
    ui.add_space(9.);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 99.), Sense::hover());
    let today = chrono::Local::now().date_naive();
    let cells = cells(days, today);
    let total = cells
        .iter()
        .filter_map(|(_, n)| *n)
        .fold(0u64, u64::saturating_add);
    let maximum = cells
        .iter()
        .filter_map(|(_, n)| *n)
        .max()
        .unwrap_or(1)
        .max(1);
    let active = cells
        .iter()
        .filter(|(_, n)| n.is_some_and(|n| n > 0))
        .count();
    let step = if r.width() < 480. { 11. } else { 12. };
    let size = step - 3.;
    for (i, (date, tokens)) in cells.iter().enumerate() {
        let cell = Rect::from_min_size(
            r.min + vec2((i / 7) as f32 * step, (i % 7) as f32 * step),
            vec2(size, size),
        );
        let gray = match tokens {
            Some(n) if *n > 0 => 55. + 155. * (*n as f32 / maximum as f32).sqrt(),
            Some(_) => 31.,
            None => 23.,
        };
        ui.painter()
            .rect_filled(cell, 2, Color32::from_gray(gray as u8));
        if *date == today {
            ui.painter().rect_stroke(
                cell,
                2,
                Stroke::new(1.0_f32, Color32::from_gray(125)),
                egui::StrokeKind::Inside,
            );
        }
        ui.interact(cell, ui.id().with(("usage-day", i)), Sense::hover())
            .on_hover_text(format!(
                "{} · {}",
                date,
                tokens
                    .map(|n| format!("{n} tokens"))
                    .unwrap_or_else(|| "No data reported".into())
            ));
    }
    let left = r.left() + 13. * step + 18.;
    ui.painter().text(
        pos2(left, r.top() + 10.),
        Align2::LEFT_CENTER,
        if days.is_empty() {
            "—".into()
        } else {
            short(total)
        },
        egui::FontId::proportional(25.),
        TEXT,
    );
    ui.painter().text(
        pos2(left, r.top() + 34.),
        Align2::LEFT_CENTER,
        if provider {
            "Tokens · 13 weeks"
        } else {
            "Tokens · this Notch run"
        },
        egui::FontId::proportional(11.),
        MUTED,
    );
    ui.painter().text(
        pos2(left, r.top() + 62.),
        Align2::LEFT_CENTER,
        if days.is_empty() {
            "No activity reported yet".into()
        } else {
            format!("{active} active day{}", if active == 1 { "" } else { "s" })
        },
        egui::FontId::proportional(12.),
        MUTED,
    );
    if let Some(total) = a.lifetime_tokens {
        ui.painter().text(
            pos2(left, r.top() + 82.),
            Align2::LEFT_CENTER,
            format!("{} account tokens", short(total)),
            egui::FontId::proportional(11.),
            MUTED,
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unreported_days_are_distinct_from_reported_zero_and_future_days() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 3).unwrap();
        let days = vec![
            Daily {
                date: "2026-12-01".into(),
                tokens: 0,
            },
            Daily {
                date: "2026-12-02".into(),
                tokens: 20,
            },
        ];
        let c = cells(&days, today);
        assert_eq!(c.len(), 91);
        assert_eq!(
            c.iter()
                .find(|(d, _)| d.to_string() == "2026-12-01")
                .unwrap()
                .1,
            Some(0)
        );
        assert_eq!(
            c.iter()
                .find(|(d, _)| d.to_string() == "2026-12-02")
                .unwrap()
                .1,
            Some(20)
        );
        assert_eq!(c.iter().find(|(d, _)| *d == today).unwrap().1, None);
    }
}
