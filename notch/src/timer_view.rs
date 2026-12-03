//! Compact timer layout based on the supplied horizontal-ruler reference.
use crate::{
    clock,
    model::Settings,
    timer::{MAX_SECONDS, ORANGE, Stopwatch, Timer},
};
use egui::{Align2, Color32, FontId, Rect, Sense, Stroke, pos2, vec2};
use std::time::{Duration, Instant};
const TEXT: Color32 = Color32::from_rgb(235, 235, 237);
const MUTED: Color32 = Color32::from_rgb(157, 157, 163);
#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Timer,
    Pomodoro,
    Stopwatch,
}
pub struct Page {
    pub mode: Mode,
    pub pomodoro: Timer,
    pub break_time: bool,
    pub stopwatch: Stopwatch,
    pub custom_open: bool,
}
impl Default for Page {
    fn default() -> Self {
        let mut pomodoro = Timer::default();
        pomodoro.configure(1500);
        Self {
            mode: Mode::Timer,
            pomodoro,
            break_time: false,
            stopwatch: Stopwatch::default(),
            custom_open: false,
        }
    }
}
impl Page {
    pub fn height(&self) -> f32 {
        if self.custom_open && self.mode == Mode::Timer {
            254.0
        } else {
            204.0
        }
    }
}
fn action(ui: &mut egui::Ui, rect: Rect, label: &str) -> bool {
    let response = ui.interact(rect, ui.id().with("timer-primary-action"), Sense::click());
    let pressed = response.is_pointer_button_down_on();
    let hover = crate::polish::hover(ui, &response, true);
    let fill = if pressed {
        Color32::from_rgb(80, 53, 4)
    } else if hover > 0.0 {
        Color32::from_rgb(48, 32, 1).lerp_to_gamma(Color32::from_rgb(65, 44, 5), hover)
    } else {
        Color32::from_rgb(48, 32, 1)
    };
    ui.painter().rect_filled(rect, rect.height() * 0.5, fill);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(14.0),
        ORANGE,
    );
    crate::polish::focus(ui, &response, 18.0);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}
/// A drag preserves the value under the initial grab; only this strip owns drag input.
/// Minute changes retain any custom seconds. Disabled rulers ignore all input.
#[cfg(test)]
pub fn ruler(ui: &mut egui::Ui, rect: Rect, seconds: &mut u64, enabled: bool) -> egui::Response {
    ruler_at(ui, rect, seconds, enabled, None, false)
}
fn ruler_at(
    ui: &mut egui::Ui,
    rect: Rect,
    seconds: &mut u64,
    enabled: bool,
    continuous: Option<f64>,
    reduced: bool,
) -> egui::Response {
    let mut response = ui.interact(
        rect,
        ui.id().with("minute-ruler"),
        if enabled {
            Sense::click_and_drag()
        } else {
            Sense::hover()
        },
    );
    let before = *seconds;
    let wheel = crate::wheel::Geometry::new(rect.width());
    ui.ctx()
        .data_mut(|d| d.insert_temp(egui::Id::new("timer-wheel-rect"), rect));
    let id = response.id.with("start-seconds");
    let now = ui.input(|i| i.time);
    let scroll_id = response.id.with("wheel-scroll");
    let mut scroll = ui
        .ctx()
        .data(|d| d.get_temp::<crate::wheel::Scroll>(scroll_id));
    if scroll.is_some_and(|s| now - s.last > 0.14)
        || !enabled
        || response.drag_started()
        || response.clicked()
        || ui.input(|i| {
            i.events
                .iter()
                .any(|e| matches!(e, egui::Event::Key { pressed: true, .. }))
        })
    {
        scroll = None;
    }
    if enabled {
        if response.drag_started() {
            let global = ui
                .input(|i| i.pointer.press_origin())
                .unwrap_or(rect.center());
            let origin = ui
                .ctx()
                .layer_transform_from_global(response.layer_id)
                .unwrap_or_default()
                .mul_pos(global);
            ui.ctx()
                .data_mut(|d| d.insert_temp(id, (*seconds, origin.x)));
            response.request_focus();
        }
        if response.dragged() {
            let (start, origin) = ui
                .ctx()
                .data(|d| d.get_temp::<(u64, f32)>(id))
                .unwrap_or((*seconds, rect.center().x));
            if let Some(at) = response.interact_pointer_pos() {
                let steps = wheel
                    .drag_minutes(origin - rect.center().x, at.x - rect.center().x)
                    .round() as i64;
                *seconds = (start as i64 + steps * 60).clamp(1, MAX_SECONDS as i64) as u64;
            }
        } else if response.clicked() {
            if let Some(at) = response.interact_pointer_pos() {
                let steps = wheel.minutes_at(at.x - rect.center().x).round() as i64;
                *seconds = (*seconds as i64 + steps * 60).clamp(1, MAX_SECONDS as i64) as u64;
            }
            response.request_focus();
        }
        if response.hovered() && !response.dragged() {
            let events = ui.input(|i| i.events.clone());
            let mut consumed = false;
            for event in events {
                if let egui::Event::MouseWheel { unit, delta, .. } = event {
                    let amount = if delta.y.abs() > delta.x.abs() {
                        delta.y
                    } else {
                        -delta.x
                    };
                    if amount == 0.0 {
                        continue;
                    }
                    let points = amount
                        * match unit {
                            egui::MouseWheelUnit::Point => 1.0,
                            egui::MouseWheelUnit::Line => 32.0,
                            egui::MouseWheelUnit::Page => 320.0,
                        };
                    let gesture =
                        scroll.get_or_insert_with(|| crate::wheel::Scroll::new(*seconds, now));
                    *seconds = gesture.push(points, now, unit == egui::MouseWheelUnit::Point);
                    consumed = true;
                }
            }
            if consumed {
                ui.input_mut(|i| {
                    i.raw_scroll_delta = egui::Vec2::ZERO;
                    i.smooth_scroll_delta = egui::Vec2::ZERO;
                });
            }
        }
        if response.has_focus() {
            let step = ui.input(|i| {
                i.key_pressed(egui::Key::ArrowRight) as i64
                    - i.key_pressed(egui::Key::ArrowLeft) as i64
            });
            *seconds = (*seconds as i64 + step * 60).clamp(1, MAX_SECONDS as i64) as u64;
        }
    }
    ui.ctx().data_mut(|d| {
        if let Some(scroll) = scroll {
            d.insert_temp(scroll_id, scroll);
        } else {
            d.remove::<crate::wheel::Scroll>(scroll_id);
        }
    });
    if *seconds != before {
        response.mark_changed();
    }
    let painter = ui.painter().with_clip_rect(rect);
    let target = continuous.unwrap_or(*seconds as f64) as f32;
    let position_id = response.id.with("ruler-position");
    let mut position = ui
        .ctx()
        .data(|d| d.get_temp::<crate::motion::Spring>(position_id))
        .unwrap_or_else(|| crate::motion::Spring::new(target));
    if response.dragged() {
        let (start, origin) = ui
            .ctx()
            .data(|d| d.get_temp::<(u64, f32)>(id))
            .unwrap_or((*seconds, rect.center().x));
        let at = response.interact_pointer_pos().unwrap_or(rect.center());
        position.snap(crate::wheel::resist(
            start as f32
                + wheel.drag_minutes(origin - rect.center().x, at.x - rect.center().x) * 60.0,
        ));
    } else if scroll.is_some_and(|s| s.direct) {
        position.snap(scroll.unwrap().position());
        ui.ctx().request_repaint_after(Duration::from_millis(16));
    } else if continuous.is_some()
        || reduced
        || ui.input(|i| {
            i.events
                .iter()
                .any(|e| matches!(e, egui::Event::Key { pressed: true, .. }))
        })
    {
        position.snap(target);
    } else {
        position.advance(target, ui.input(|i| i.stable_dt).clamp(0.0, 0.05), 38.0);
    }
    if position.active(target) {
        ui.ctx().request_repaint();
    }
    let minutes = position.value / 60.0;
    ui.ctx().data_mut(|d| d.insert_temp(position_id, position));
    let half = wheel.visible_minutes();
    for minute in (minutes.floor() as i32 - half)..=(minutes.ceil() as i32 + half) {
        let outside = minute < 0 || minute > MAX_SECONDS as i32 / 60;
        let Some(tick) = wheel.tick(minute as f32 - minutes) else {
            continue;
        };
        let x = rect.center().x + tick.x;
        let color = ORANGE.gamma_multiply(tick.opacity * if outside { 0.12 } else { 1.0 });
        if !outside && (minute == 1 || minute % 5 == 0) {
            let label = minute.to_string();
            let label_width = painter
                .layout_no_wrap(label.clone(), FontId::proportional(13.0), color)
                .size()
                .x;
            let side_space = [-5.0, 5.0]
                .into_iter()
                .filter_map(|offset| wheel.tick(minute as f32 - minutes + offset))
                .map(|neighbour| (neighbour.x - tick.x).abs())
                .fold(f32::INFINITY, f32::min);
            let density = ((side_space - label_width - 1.0) / 8.0).clamp(0.0, 1.0);
            let zero_fade = if minute == 0 {
                ((4.0 - minutes) / 2.0).clamp(0.0, 1.0)
            } else {
                1.0
            };
            if density * zero_fade > 0.001 {
                painter.text(
                    pos2(x, rect.top() + tick.label_y),
                    Align2::CENTER_CENTER,
                    minute.to_string(),
                    FontId::proportional(13.0),
                    color.gamma_multiply(density * zero_fade),
                );
            }
        }
        painter.rect_filled(
            Rect::from_min_size(
                pos2(x - tick.width * 0.5, rect.top() + tick.top),
                vec2(tick.width, tick.height),
            ),
            tick.width * 0.5,
            color,
        );
    }
    let x = rect.center().x;
    painter.add(egui::Shape::convex_polygon(
        vec![
            pos2(x, rect.top() + 73.0),
            pos2(x - 5.0, rect.top() + 81.0),
            pos2(x + 5.0, rect.top() + 81.0),
        ],
        ORANGE,
        Stroke::NONE,
    ));
    response
        .on_hover_cursor(if enabled {
            egui::CursorIcon::ResizeHorizontal
        } else {
            egui::CursorIcon::Default
        })
        .on_hover_text(if enabled {
            "Drag or scroll to set minutes. Use arrow keys for one minute steps."
        } else {
            "Reset before changing the duration."
        })
}
fn text_button(ui: &mut egui::Ui, rect: Rect, label: &str) -> bool {
    let response = ui.interact(rect, ui.id().with(label), Sense::click());
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(12.0),
        if response.hovered() { TEXT } else { MUTED },
    );
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}
pub fn show(
    ui: &mut egui::Ui,
    timer: &mut Timer,
    page: &mut Page,
    settings: &Settings,
    local: chrono::DateTime<chrono::Local>,
) -> bool {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), page.height()), Sense::hover());
    ui.painter().text(
        r.min + vec2(0.0, 14.0),
        Align2::LEFT_CENTER,
        "Timer",
        FontId::proportional(17.0),
        TEXT,
    );
    let mut changed = false;
    let menu = Rect::from_min_size(pos2(r.right() - 30.0, r.top()), vec2(30.0, 30.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(menu), |ui| {
        ui.visuals_mut().widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
        ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::NONE;
        ui.menu_button("···", |ui| {
            if page.mode == Mode::Timer
                && ui
                    .add_enabled(
                        timer.end.is_none(),
                        egui::Button::new("Set precise duration…"),
                    )
                    .clicked()
            {
                page.custom_open = !page.custom_open;
                ui.close();
            }
            if ui.button("Reset").clicked() {
                match page.mode {
                    Mode::Timer => timer.cancel(),
                    Mode::Pomodoro => page.pomodoro.cancel(),
                    Mode::Stopwatch => page.stopwatch.reset(),
                };
                changed = true;
                ui.close();
            }
        });
    });
    for (mode, label, x, width) in [
        (Mode::Timer, "Timer", 0.0, 48.0),
        (Mode::Pomodoro, "Pomodoro", 58.0, 77.0),
        (Mode::Stopwatch, "Stopwatch", 145.0, 80.0),
    ] {
        let tab = Rect::from_min_size(r.min + vec2(x, 46.0), vec2(width, 27.0));
        let response = ui.interact(tab, ui.id().with(label), Sense::click());
        ui.painter().text(
            tab.left_center(),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(12.5),
            if page.mode == mode { TEXT } else { MUTED },
        );
        if page.mode == mode {
            ui.painter().line_segment(
                [
                    pos2(tab.left(), tab.bottom()),
                    pos2(tab.left() + width - 13.0, tab.bottom()),
                ],
                Stroke::new(2.0_f32, ORANGE),
            );
        }
        if response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            page.mode = mode;
            page.custom_open = false;
        }
    }
    let button = Rect::from_center_size(pos2(r.right() - 34.0, r.top() + 56.0), vec2(68.0, 36.0));
    let value_rect = Rect::from_min_size(pos2(r.right() - 92.0, r.top() + 112.0), vec2(92.0, 45.0));
    let strip = Rect::from_min_size(
        r.min + vec2(3.0, 85.0),
        vec2((r.width() - 110.0).max(200.0), 84.0),
    );
    if page.mode == Mode::Stopwatch {
        let elapsed = page.stopwatch.elapsed(Instant::now());
        if action(
            ui,
            button,
            if page.stopwatch.running() {
                "Pause"
            } else {
                "Start"
            },
        ) {
            page.stopwatch.toggle(Instant::now());
        }
        let mut seconds = elapsed.as_secs();
        ruler_at(
            ui,
            strip,
            &mut seconds,
            false,
            Some(elapsed.as_secs_f64()),
            settings.reduce_motion,
        );
        let display = format!(
            "{}:{:02}.{:02}",
            elapsed.as_secs() / 60,
            elapsed.as_secs() % 60,
            elapsed.subsec_millis() / 10
        );
        crate::polish::time(
            ui,
            ui.id().with("stopwatch-digits"),
            value_rect.right_center(),
            egui::Align::Max,
            &display,
            FontId::proportional(23.0),
            ORANGE,
            !settings.reduce_motion,
            2,
        );
        if text_button(
            ui,
            Rect::from_min_size(r.min + vec2(0.0, 176.0), vec2(40.0, 24.0)),
            "Reset",
        ) {
            page.stopwatch.reset();
        }
        if page.stopwatch.running() {
            ui.ctx()
                .request_repaint_after(Duration::from_millis(if settings.reduce_motion {
                    100
                } else {
                    16
                }));
        }
    } else {
        let active = if page.mode == Mode::Pomodoro {
            &mut page.pomodoro
        } else {
            timer
        };
        let running = active.end.is_some();
        if action(
            ui,
            button,
            if running {
                "Pause"
            } else if active.left.is_zero() && page.mode == Mode::Pomodoro {
                if page.break_time { "Focus" } else { "Break" }
            } else if active.left.is_zero() {
                "Again"
            } else if !active.idle() {
                "Resume"
            } else {
                "Start"
            },
        ) {
            if active.left.is_zero() && page.mode == Mode::Pomodoro {
                page.break_time = !page.break_time;
                active.configure(if page.break_time { 300 } else { 1500 });
            }
            active.toggle(Instant::now());
            page.custom_open = false;
            changed = true;
        }
        let mut seconds = if active.idle() {
            active.length.as_secs()
        } else {
            active.left.as_secs() + u64::from(active.left.subsec_nanos() > 0)
        };
        let response = ruler_at(
            ui,
            strip,
            &mut seconds,
            !running && active.idle() && page.mode == Mode::Timer,
            if running && !settings.reduce_motion {
                Some(active.left.as_secs_f64())
            } else {
                None
            },
            settings.reduce_motion,
        );
        if response.changed() {
            active.configure(seconds);
            changed = true;
        }
        let readout = crate::timer::display(if active.idle() {
            active.length
        } else {
            active.left
        });
        let value = ui.interact(
            value_rect,
            ui.id().with("precise-duration"),
            if active.idle() && page.mode == Mode::Timer {
                Sense::click()
            } else {
                Sense::hover()
            },
        );
        crate::polish::time(
            ui,
            ui.id().with("countdown-digits"),
            value_rect.right_center(),
            egui::Align::Max,
            &readout,
            FontId::new(27.0, egui::FontFamily::Name("timer".into())),
            ORANGE,
            running && !settings.reduce_motion,
            0,
        );
        if value
            .on_hover_text("Set hours, minutes and seconds")
            .clicked()
        {
            page.custom_open = !page.custom_open;
        }
        if running {
            let end = local
                + chrono::Duration::from_std(active.left)
                    .unwrap_or_else(|_| chrono::Duration::seconds(active.left.as_secs() as i64));
            let mut format = settings.clone();
            format.clock_seconds = false;
            ui.painter().text(
                r.min + vec2(0.0, 188.0),
                Align2::LEFT_CENTER,
                format!("Ends {}", clock::time(end.time(), &format)),
                FontId::proportional(12.0),
                MUTED,
            );
            ui.ctx()
                .request_repaint_after(Duration::from_millis(if settings.reduce_motion {
                    250
                } else {
                    16
                }));
        } else if !active.idle() {
            ui.painter().text(
                r.min + vec2(0.0, 188.0),
                Align2::LEFT_CENTER,
                if active.left.is_zero() {
                    "Finished"
                } else {
                    "Paused"
                },
                FontId::proportional(12.0),
                MUTED,
            );
        }
        if !active.idle()
            && text_button(
                ui,
                Rect::from_min_size(pos2(r.right() - 50.0, r.top() + 176.0), vec2(50.0, 24.0)),
                "Reset",
            )
        {
            active.cancel();
            changed = true;
        }
        if page.mode == Mode::Pomodoro && !running && active.idle() {
            for (is_break, label, x, seconds) in [
                (false, "Focus · 25 min", 0.0, 1500),
                (true, "Break · 5 min", 116.0, 300),
            ] {
                let rect = Rect::from_min_size(r.min + vec2(x, 176.0), vec2(108.0, 24.0));
                if page.break_time == is_break {
                    ui.painter().rect_filled(rect, 4, Color32::from_gray(25));
                }
                if text_button(ui, rect, label) {
                    page.break_time = is_break;
                    active.configure(seconds);
                    changed = true;
                }
            }
        }
        if page.custom_open && page.mode == Mode::Timer {
            let custom = Rect::from_min_size(r.min + vec2(0.0, 211.0), vec2(r.width(), 34.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(custom), |ui| {
                ui.horizontal(|ui| {
                    let mut parts = crate::timer::parts(active.length.as_secs());
                    let before = parts;
                    for (index, label, max) in [(0, " h", 23), (1, " min", 59), (2, " sec", 59)] {
                        ui.add(
                            egui::DragValue::new(&mut parts[index])
                                .range(0..=max)
                                .suffix(label),
                        );
                    }
                    if before != parts && !running {
                        active.configure(crate::timer::seconds(parts));
                        changed = true;
                    }
                    if ui.button("Done").clicked() {
                        page.custom_open = false;
                    }
                });
            });
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Modifiers, PointerButton, Pos2, RawInput};
    fn frame(ctx: &egui::Context, value: &mut u64, time: f64, events: Vec<Event>, enabled: bool) {
        let _ = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(500.0, 300.0))),
                time: Some(time),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ruler(
                        ui,
                        Rect::from_min_size(pos2(10.0, 20.0), vec2(350.0, 84.0)),
                        value,
                        enabled,
                    );
                });
            },
        );
    }
    fn pointer(at: Pos2, pressed: bool) -> Event {
        Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }
    }
    #[test]
    fn clicking_a_projected_edge_tick_selects_the_tick_that_was_drawn() {
        let ctx = egui::Context::default();
        let mut value = 900;
        frame(&ctx, &mut value, 0.0, vec![], true);
        let offset = crate::wheel::Geometry::new(350.0).tick(15.0).unwrap().x;
        let at = pos2(185.0 + offset, 70.0);
        frame(
            &ctx,
            &mut value,
            0.1,
            vec![Event::PointerMoved(at), pointer(at, true)],
            true,
        );
        frame(&ctx, &mut value, 0.2, vec![pointer(at, false)], true);
        assert_eq!(value, 1800);
    }
    #[test]
    fn small_trackpad_deltas_accumulate_instead_of_skipping_a_minute_each_frame() {
        let ctx = egui::Context::default();
        let mut value = 903;
        frame(&ctx, &mut value, 0.0, vec![], true);
        for index in 1..=8 {
            frame(
                &ctx,
                &mut value,
                index as f64 * 0.05,
                vec![
                    Event::PointerMoved(pos2(185.0, 70.0)),
                    Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: vec2(0.0, 4.0),
                        modifiers: Default::default(),
                    },
                ],
                true,
            );
        }
        assert_eq!(value, 963);
        frame(&ctx, &mut value, 1.0, vec![], true);
        frame(
            &ctx,
            &mut value,
            1.1,
            vec![Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: vec2(0.0, 1.0),
                modifiers: Default::default(),
            }],
            true,
        );
        assert_eq!(value, 1023);
    }
    #[test]
    fn ruler_drag_tracks_the_grab_and_disabled_countdowns_ignore_input() {
        let ctx = egui::Context::default();
        let mut value = 900;
        frame(&ctx, &mut value, 0.0, vec![], true);
        let at = pos2(185.0, 70.0);
        frame(
            &ctx,
            &mut value,
            0.1,
            vec![Event::PointerMoved(at), pointer(at, true)],
            true,
        );
        frame(
            &ctx,
            &mut value,
            0.2,
            vec![Event::PointerMoved(at - vec2(28.0, 0.0))],
            true,
        );
        assert_eq!(value, 1020);
        frame(
            &ctx,
            &mut value,
            0.22,
            vec![Event::PointerMoved(at - vec2(56.0, 0.0))],
            true,
        );
        assert_eq!(value, 1140);
        frame(&ctx, &mut value, 0.24, vec![], true);
        assert_eq!(value, 1140);
        frame(
            &ctx,
            &mut value,
            0.3,
            vec![pointer(at - vec2(56.0, 0.0), false)],
            true,
        );
        frame(
            &ctx,
            &mut value,
            0.4,
            vec![Event::PointerMoved(at), pointer(at, true)],
            false,
        );
        frame(
            &ctx,
            &mut value,
            0.5,
            vec![
                Event::PointerMoved(at + vec2(70.0, 0.0)),
                pointer(at + vec2(70.0, 0.0), false),
            ],
            false,
        );
        assert_eq!(value, 1140);
    }
}

#[cfg(test)]
mod page_interaction_tests {
    use super::*;
    use egui::{Event, Modifiers, PointerButton, Pos2, RawInput};
    fn frame(
        ctx: &egui::Context,
        timer: &mut Timer,
        page: &mut Page,
        time: f64,
        events: Vec<Event>,
    ) {
        let _ = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(600.0, 400.0))),
                time: Some(time),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    show(ui, timer, page, &Settings::default(), chrono::Local::now());
                });
            },
        );
    }
    fn click(ctx: &egui::Context, timer: &mut Timer, page: &mut Page, time: &mut f64, at: Pos2) {
        for pressed in [true, false] {
            *time += 0.1;
            frame(
                ctx,
                timer,
                page,
                *time,
                vec![
                    Event::PointerMoved(at),
                    Event::PointerButton {
                        pos: at,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
            );
        }
    }
    fn context() -> egui::Context {
        let ctx = egui::Context::default();
        let mut fonts = egui::FontDefinitions::default();
        fonts.families.insert(
            egui::FontFamily::Name("timer".into()),
            fonts.families[&egui::FontFamily::Proportional].clone(),
        );
        ctx.set_fonts(fonts);
        ctx
    }
    #[test]
    fn tabs_start_pause_and_reset_work_without_resetting_other_running_modes() {
        let ctx = context();
        let mut timer = Timer::default();
        let mut page = Page::default();
        let mut time = 0.0;
        frame(&ctx, &mut timer, &mut page, time, vec![]);
        click(&ctx, &mut timer, &mut page, &mut time, pos2(558.0, 64.0));
        assert!(timer.end.is_some());
        click(&ctx, &mut timer, &mut page, &mut time, pos2(193.0, 67.5));
        assert!(page.mode == Mode::Stopwatch);
        assert!(timer.end.is_some());
        click(&ctx, &mut timer, &mut page, &mut time, pos2(558.0, 64.0));
        assert!(page.stopwatch.running());
        click(&ctx, &mut timer, &mut page, &mut time, pos2(558.0, 64.0));
        assert!(!page.stopwatch.running());
        click(&ctx, &mut timer, &mut page, &mut time, pos2(28.0, 196.0));
        assert!(page.stopwatch.elapsed(Instant::now()).is_zero());
        click(&ctx, &mut timer, &mut page, &mut time, pos2(104.0, 67.5));
        assert!(page.mode == Mode::Pomodoro);
        click(&ctx, &mut timer, &mut page, &mut time, pos2(558.0, 64.0));
        assert!(page.pomodoro.end.is_some());
        assert!(timer.end.is_some());
    }
    #[test]
    fn idle_pomodoro_can_select_either_phase_without_starting_it() {
        let ctx = context();
        let mut timer = Timer::default();
        let mut page = Page::default();
        page.mode = Mode::Pomodoro;
        let mut time = 0.0;
        frame(&ctx, &mut timer, &mut page, time, vec![]);
        click(&ctx, &mut timer, &mut page, &mut time, pos2(178.0, 196.0));
        assert!(page.break_time);
        assert_eq!(page.pomodoro.length.as_secs(), 300);
        assert!(page.pomodoro.end.is_none());
        click(&ctx, &mut timer, &mut page, &mut time, pos2(62.0, 196.0));
        assert!(!page.break_time);
        assert_eq!(page.pomodoro.length.as_secs(), 1500);
        assert!(page.pomodoro.end.is_none());
    }
    #[test]
    fn completed_pomodoro_starts_a_break_from_the_primary_button() {
        let ctx = context();
        let mut timer = Timer::default();
        let mut page = Page::default();
        page.mode = Mode::Pomodoro;
        page.pomodoro.left = Duration::ZERO;
        let mut time = 0.0;
        frame(&ctx, &mut timer, &mut page, time, vec![]);
        click(&ctx, &mut timer, &mut page, &mut time, pos2(558.0, 64.0));
        assert!(page.break_time);
        assert_eq!(page.pomodoro.length.as_secs(), 300);
        assert!(page.pomodoro.end.is_some());
    }
}
