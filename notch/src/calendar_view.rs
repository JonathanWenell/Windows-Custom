use crate::{
    calendar::{Calendar, Command, countdown},
    calendar_parse::Event,
};
use chrono::{DateTime, Local};
use egui::{Color32, RichText, vec2};
fn time(event: &Event, clock24: bool) -> String {
    let Some(start) = DateTime::from_timestamp(event.start, 0) else {
        return String::new();
    };
    let start = start.with_timezone(&Local);
    if event.all_day {
        return start.format("%a, %d %b · All day").to_string();
    }
    let end = DateTime::from_timestamp(event.end, 0)
        .map(|d| {
            d.with_timezone(&Local)
                .format(if clock24 { "%H:%M" } else { "%I:%M %p" })
                .to_string()
        })
        .unwrap_or_default();
    format!(
        "{} – {}",
        start.format(if clock24 {
            "%a, %d %b · %H:%M"
        } else {
            "%a, %d %b · %I:%M %p"
        }),
        end
    )
}
fn join(ui: &mut egui::Ui, event: &Event, preview: bool) {
    if let Some(link) = &event.join {
        if ui.button("Join meeting").clicked() && !preview {
            ui.ctx().open_url(egui::OpenUrl::new_tab(link));
        }
    }
}
fn day_heading(day: chrono::NaiveDate, today: chrono::NaiveDate) -> String {
    let prefix = if day == today {
        "Today".to_owned()
    } else if Some(day) == today.succ_opt() {
        "Tomorrow".to_owned()
    } else {
        day.format("%A").to_string()
    };
    format!("{} · {}", prefix, day.format("%d %B"))
}
#[cfg(test)]
mod tests {
    #[test]
    fn relative_days_follow_the_local_date_across_new_year() {
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        assert_eq!(super::day_heading(today, today), "Today · 31 December");
        assert_eq!(
            super::day_heading(today.succ_opt().unwrap(), today),
            "Tomorrow · 01 January"
        );
    }
}
pub fn show(ui: &mut egui::Ui, calendar: &mut Calendar, preview: bool, clock24: bool) {
    if ui.available_height() < 380. {
        egui::ScrollArea::vertical()
            .id_salt("calendar-short-pane")
            .max_height(ui.available_height().max(0.))
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                let (r, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 500.), egui::Sense::hover());
                let mut body = crate::ai_chat_ui::child(ui, r, "calendar-short-body");
                show(&mut body, calendar, preview, clock24);
            });
        return;
    }
    if !preview {
        calendar.tick();
    }
    let now = chrono::Utc::now().timestamp();
    let bounds = ui.available_rect_before_wrap();
    ui.visuals_mut().widgets.inactive.corner_radius = egui::CornerRadius::same(7);
    ui.visuals_mut().widgets.hovered.corner_radius = egui::CornerRadius::same(7);
    ui.visuals_mut().widgets.active.corner_radius = egui::CornerRadius::same(7);
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Calendar").size(18.).strong());
        if ui
            .add_enabled(
                !calendar.busy && !calendar.view.readonly,
                egui::Button::new("Import…"),
            )
            .on_hover_text("Add an iCalendar (.ics) file")
            .clicked()
            && !preview
        {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("Calendar file", &["ics"])
                .pick_file()
            {
                calendar.send(Command::Import(path, String::new()));
            }
        }
        if ui
            .add_enabled(
                !calendar.busy && !calendar.view.readonly,
                egui::Button::new("Subscribe…"),
            )
            .clicked()
        {
            calendar.adding = !calendar.adding;
            calendar.reconnect = None;
        }
        ui.menu_button("Sources", |ui| {
            if calendar.view.sources.is_empty() {
                ui.label("No calendars added");
            }
            let sources = calendar.view.sources.clone();
            for source in sources {
                ui.label(RichText::new(&source.name).strong());
                if source.updated > 0 {
                    if let Some(at) = DateTime::from_timestamp(source.updated, 0) {
                        ui.label(
                            RichText::new(format!(
                                "Updated {}",
                                at.with_timezone(&Local).format("%d %b · %H:%M")
                            ))
                            .size(11.)
                            .color(Color32::from_gray(145)),
                        );
                    }
                }
                ui.label(
                    RichText::new(if source.subscription {
                        if source.connected {
                            "Subscription"
                        } else {
                            "Saved events · reconnect"
                        }
                    } else {
                        "Imported file"
                    })
                    .size(12.)
                    .color(Color32::from_gray(150)),
                );
                if !source.error.is_empty() {
                    ui.add(
                        egui::Label::new(
                            RichText::new(&source.error)
                                .size(12.)
                                .color(Color32::from_rgb(220, 172, 111)),
                        )
                        .wrap(),
                    );
                }
                if source.subscription
                    && ui
                        .add_enabled(
                            !calendar.busy && !calendar.view.readonly,
                            egui::Button::new("Change link…"),
                        )
                        .clicked()
                {
                    calendar.adding = true;
                    calendar.reconnect = Some(source.id);
                    calendar.name = source.name.clone();
                    ui.close();
                }
                if ui
                    .add_enabled(
                        !calendar.busy && !calendar.view.readonly,
                        egui::Button::new("Remove calendar"),
                    )
                    .clicked()
                    && !preview
                {
                    calendar.send(Command::Remove(source.id));
                    ui.close();
                }
                ui.separator();
            }
        });
        if ui
            .add_enabled(
                !calendar.busy && !calendar.view.readonly,
                egui::Button::new(if calendar.busy {
                    "Refreshing…"
                } else {
                    "Refresh"
                }),
            )
            .clicked()
            && !preview
        {
            calendar.send(Command::Refresh);
        }
    });
    ui.add_space(10.);
    if calendar.adding {
        ui.add(
            egui::TextEdit::singleline(&mut calendar.name)
                .hint_text("Calendar name")
                .char_limit(120)
                .desired_width((ui.available_width() - 12.).max(40.))
                .margin(vec2(6., 5.)),
        );
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut calendar.link)
                    .hint_text("Private iCalendar subscription link")
                    .password(!calendar.show_link)
                    .char_limit(4096)
                    .desired_width((ui.available_width() - 80.).max(40.))
                    .margin(vec2(6., 5.)),
            );
            ui.checkbox(&mut calendar.show_link, "Show");
        });
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    !calendar.busy && !calendar.link.trim().is_empty(),
                    egui::Button::new(if calendar.reconnect.is_some() {
                        "Update subscription"
                    } else {
                        "Add subscription"
                    }),
                )
                .clicked()
                && !preview
            {
                calendar.send(Command::Subscribe(
                    calendar.reconnect,
                    calendar.name.clone(),
                    calendar.link.clone(),
                ));
            }
            if ui
                .add_enabled(!calendar.busy, egui::Button::new("Cancel"))
                .clicked()
            {
                use zeroize::Zeroize;
                calendar.link.zeroize();
                calendar.adding = false;
                calendar.reconnect = None;
            }
        });
        ui.add_space(8.);
    }
    if !calendar.view.error.is_empty() {
        ui.add(
            egui::Label::new(
                RichText::new(&calendar.view.error)
                    .size(12.)
                    .color(Color32::from_rgb(220, 172, 111)),
            )
            .wrap(),
        );
        ui.add_space(6.);
    }
    let next = calendar.next_meeting(now).cloned();
    if let Some(event) = next {
        egui::Frame::new()
            .fill(Color32::from_gray(19))
            .corner_radius(12)
            .inner_margin(14)
            .show(ui, |ui| {
                ui.add(egui::Label::new(RichText::new(&event.title).size(18.).strong()).truncate());
                ui.add_space(3.);
                ui.label(
                    RichText::new(time(&event, clock24))
                        .size(13.)
                        .color(Color32::from_gray(170)),
                );
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(countdown(&event, now)).size(27.));
                    join(ui, &event, preview);
                });
                if !event.location.is_empty()
                    && event.join.as_deref() != Some(event.location.as_str())
                {
                    ui.add(
                        egui::Label::new(
                            RichText::new(&event.location)
                                .size(12.)
                                .color(Color32::from_gray(155)),
                        )
                        .truncate(),
                    );
                }
            });
        ui.add_space(12.);
    }
    let rect = ui.available_rect_before_wrap();
    let mut pane = crate::ai_chat_ui::child(ui, rect, "calendar-agenda");
    egui::ScrollArea::vertical()
        .id_salt("agenda-scroll")
        .max_height(rect.height().max(0.))
        .min_scrolled_height(0.)
        .auto_shrink([false, false])
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .show(&mut pane, |ui| {
            let mut day = String::new();
            let mut count = 0;
            for event in calendar
                .view
                .events
                .iter()
                .filter(|e| e.end >= now)
                .take(300)
            {
                let Some(start) = DateTime::from_timestamp(event.start, 0) else {
                    continue;
                };
                let start = start.with_timezone(&Local);
                let next_day = day_heading(start.date_naive(), Local::now().date_naive());
                if day != next_day {
                    ui.add_space(8.);
                    ui.label(
                        RichText::new(&next_day)
                            .size(12.)
                            .strong()
                            .color(Color32::from_gray(160)),
                    );
                    ui.add_space(5.);
                    day = next_day;
                }
                ui.push_id((&event.uid, event.start, event.source), |ui| {
                    ui.horizontal(|ui| {
                        let time_width = if clock24 { 56. } else { 82. };
                        let join_width = if event.join.is_some() { 110. } else { 0. };
                        ui.add_sized(
                            vec2(time_width, 32.),
                            egui::Label::new(
                                RichText::new(if event.all_day {
                                    "All day".into()
                                } else {
                                    start
                                        .format(if clock24 { "%H:%M" } else { "%-I:%M %p" })
                                        .to_string()
                                })
                                .size(13.)
                                .color(Color32::from_gray(175)),
                            )
                            .truncate(),
                        );
                        ui.vertical(|ui| {
                            ui.set_width(
                                (rect.width()
                                    - time_width
                                    - join_width
                                    - ui.spacing().item_spacing.x * 2.)
                                    .max(40.),
                            );
                            ui.add(
                                egui::Label::new(RichText::new(&event.title).size(14.)).truncate(),
                            );
                            ui.add(
                                egui::Label::new(
                                    RichText::new(calendar.source_name(event.source))
                                        .size(12.)
                                        .color(Color32::from_gray(145)),
                                )
                                .truncate(),
                            );
                        });
                        join(ui, event, preview);
                    });
                    ui.add_space(8.);
                });
                count += 1;
            }
            if count == 0 {
                ui.add_space(24.);
                ui.label(
                    RichText::new(if calendar.busy {
                        "Reading calendars…"
                    } else if calendar.view.sources.is_empty() {
                        "Add a calendar file or subscription to see upcoming events."
                    } else {
                        "No upcoming events in the next 31 days."
                    })
                    .size(14.)
                    .color(Color32::from_gray(165)),
                );
            }
            if calendar.view.skipped > 0 {
                ui.label(
                    RichText::new(format!(
                        "{} events or recurrence results couldn't be included.",
                        calendar.view.skipped
                    ))
                    .size(12.)
                    .color(Color32::from_rgb(211, 171, 111)),
                );
            }
            if calendar.view.sources.iter().any(|s| !s.error.is_empty()) {
                ui.label(
                    RichText::new(
                        "Some calendars couldn't refresh. Saved events are shown; see Sources.",
                    )
                    .size(12.)
                    .color(Color32::from_rgb(211, 171, 111)),
                );
            }
        });
    if calendar.next_meeting(now).is_some() {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs(1));
    } else if !calendar.view.sources.is_empty() {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs(60));
    }
    ui.advance_cursor_after_rect(bounds);
}
