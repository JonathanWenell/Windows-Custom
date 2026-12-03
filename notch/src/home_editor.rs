//! Live grip-only reordering. The preview is the real in-memory Home order;
//! persistence remains deferred until the pointer is released by the app's save queue.
use crate::{
    model::{HomeWidget, Settings},
    motion::Spring,
};
use egui::{Align, Color32, CursorIcon, Layout, Rect, Sense, Stroke, pos2, vec2};
use std::collections::HashMap;
const TEXT: Color32 = Color32::from_rgb(233, 233, 235);
const MUTED: Color32 = Color32::from_rgb(161, 161, 167);
const HEIGHT: f32 = 40.0;
const STEP: f32 = 46.0;
#[derive(Clone)]
struct Drag {
    widget: HomeWidget,
    original: Vec<HomeWidget>,
    grab: f32,
}
#[derive(Clone, Default)]
struct State {
    drag: Option<Drag>,
    positions: HashMap<HomeWidget, Spring>,
    suppressed: bool,
}
fn key() -> egui::Id {
    egui::Id::new("notch-home-reorder")
}
pub fn is_dragging(ctx: &egui::Context) -> bool {
    crate::home_board::is_dragging(ctx)
        || ctx
            .data(|d| d.get_temp::<State>(key()))
            .is_some_and(|s| s.drag.is_some())
}
pub fn cancel(ctx: &egui::Context, settings: &mut Settings) -> bool {
    let mut state = ctx.data(|d| d.get_temp::<State>(key())).unwrap_or_default();
    let Some(drag) = state.drag.take() else {
        return crate::home_board::cancel(ctx, settings);
    };
    settings.home_order = drag.original;
    state.suppressed = true;
    egui::DragAndDrop::take_payload::<HomeWidget>(ctx);
    ctx.data_mut(|d| d.insert_temp(key(), state));
    ctx.request_repaint();
    true
}
#[derive(Clone)]
#[cfg_attr(not(test), allow(dead_code))]
pub struct RowTargets {
    pub widget: HomeWidget,
    pub rect: Rect,
    pub grip: Rect,
    pub toggle: Rect,
    pub up: Rect,
    pub down: Rect,
}
fn arrow(ui: &mut egui::Ui, up: bool, enabled: bool, reduced: bool) -> egui::Response {
    let (r, response) = ui.allocate_exact_size(
        vec2(26.0, 28.0),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let hover = ui.ctx().animate_bool_with_time(
        response.id.with("hover"),
        enabled && response.hovered(),
        if reduced { 0.0 } else { 0.1 },
    );
    let down = enabled && response.is_pointer_button_down_on();
    ui.painter().rect_filled(
        r,
        5,
        Color32::from_white_alpha(if down { 24 } else { (12.0 * hover) as u8 }),
    );
    let c = r.center();
    let d = if up { -1.0 } else { 1.0 };
    let color = if enabled {
        MUTED.lerp_to_gamma(TEXT, hover)
    } else {
        Color32::from_gray(65)
    };
    ui.painter().line_segment(
        [c - vec2(4.0, 2.0 * d), c + vec2(0.0, 2.0 * d)],
        Stroke::new(1.4_f32, color),
    );
    ui.painter().line_segment(
        [c + vec2(0.0, 2.0 * d), c + vec2(4.0, -2.0 * d)],
        Stroke::new(1.4_f32, color),
    );
    crate::polish::focus(ui, &response, 5.0);
    response.on_hover_text(if up { "Move up" } else { "Move down" })
}
pub fn show(ui: &mut egui::Ui, settings: &mut Settings) -> Vec<RowTargets> {
    if is_dragging(ui.ctx())
        && (ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
            || (ui.input(|i| i.pointer.any_down())
                && egui::DragAndDrop::payload::<HomeWidget>(ui.ctx()).is_none()))
    {
        cancel(ui.ctx(), settings);
    }
    let mut state = ui
        .ctx()
        .data(|d| d.get_temp::<State>(key()))
        .unwrap_or_default();
    if !ui.input(|i| i.pointer.any_down()) {
        state.suppressed = false;
    }
    let (list, _) = ui.allocate_exact_size(
        vec2(
            ui.available_width(),
            STEP * settings.home_order.len() as f32 - (STEP - HEIGHT),
        ),
        Sense::hover(),
    );
    let pointer = ui.input(|i| i.pointer.latest_pos()).map(|p| {
        ui.ctx()
            .layer_transform_from_global(ui.layer_id())
            .unwrap_or_default()
            .mul_pos(p)
    });
    if let Some(drag) = state.drag.clone() {
        if let Some(at) = pointer {
            let center = at.y - drag.grab + HEIGHT * 0.5;
            let index = ((center - list.top() - HEIGHT * 0.5) / STEP)
                .round()
                .clamp(0.0, (settings.home_order.len() - 1) as f32)
                as usize;
            settings.move_widget(drag.widget, index);
            let clip = ui.clip_rect();
            let dt = ui.input(|i| i.stable_dt).clamp(0.0, 0.05);
            if at.x >= list.left() && at.x <= list.right() {
                let scroll = if at.y < clip.top() + 18.0 {
                    150.0 * dt
                } else if at.y > clip.bottom() - 18.0 {
                    -150.0 * dt
                } else {
                    0.0
                };
                if scroll != 0.0 {
                    ui.scroll_with_delta(vec2(0.0, scroll));
                }
            }
        }
        if ui.input(|i| i.pointer.any_released() || !i.pointer.any_down()) {
            state.drag = None;
            egui::DragAndDrop::take_payload::<HomeWidget>(ui.ctx());
        }
    }
    let reduced = settings.reduce_motion;
    let keyboard = ui.input(|i| {
        i.events
            .iter()
            .any(|e| matches!(e, egui::Event::Key { pressed: true, .. }))
    });
    let dt = ui.input(|i| i.stable_dt).clamp(0.0, 0.05);
    let mut targets = Vec::new();
    let mut reorder = None;
    for (index, widget) in settings.home_order.clone().into_iter().enumerate() {
        let dragging = state.drag.as_ref().is_some_and(|d| d.widget == widget);
        let target = index as f32 * STEP;
        let spring = state
            .positions
            .entry(widget)
            .or_insert_with(|| Spring::new(target));
        if dragging {
            if let (Some(at), Some(drag)) = (pointer, state.drag.as_ref()) {
                spring.snap(
                    (at.y - list.top() - drag.grab).clamp(-4.0, list.height() - HEIGHT + 4.0),
                );
            }
            ui.painter().rect_filled(
                Rect::from_min_size(list.min + vec2(0.0, target), vec2(list.width(), HEIGHT)),
                6,
                Color32::from_rgb(11, 11, 13),
            );
        } else if reduced || keyboard {
            spring.snap(target);
        } else {
            spring.advance(target, dt, 32.0);
        }
        if dragging || spring.active(target) {
            ui.ctx().request_repaint();
        }
        let rect = Rect::from_min_size(
            pos2(
                list.left(),
                crate::render::snap(list.top() + spring.value, ui.ctx().pixels_per_point()),
            ),
            vec2(list.width(), HEIGHT),
        );
        let mut builder = egui::UiBuilder::new()
            .id_salt(("home-row", widget))
            .max_rect(rect)
            .layout(Layout::left_to_right(Align::Center));
        if dragging {
            builder = builder.layer_id(egui::LayerId::new(
                egui::Order::Tooltip,
                ui.id().with("held-home-row"),
            ));
        }
        let mut hit = RowTargets {
            widget,
            rect,
            grip: Rect::NOTHING,
            toggle: Rect::NOTHING,
            up: Rect::NOTHING,
            down: Rect::NOTHING,
        };
        ui.scope_builder(builder, |ui| {
            ui.set_clip_rect(ui.clip_rect().intersect(list.expand2(vec2(0.0, 4.0))));
            ui.painter().rect_filled(
                rect,
                6,
                if dragging {
                    Color32::from_rgb(31, 31, 34)
                } else {
                    Color32::from_rgb(19, 19, 21)
                },
            );
            if dragging {
                ui.painter().rect_stroke(
                    rect,
                    6,
                    Stroke::new(1.0_f32, Color32::from_white_alpha(26)),
                    egui::StrokeKind::Inside,
                );
            }
            let content = rect.shrink2(vec2(6.0, 6.0));
            ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(content)
                    .layout(Layout::left_to_right(Align::Center)),
                |ui| {
                    let (grip, response) = ui.allocate_exact_size(vec2(20.0, 28.0), Sense::drag());
                    hit.grip = grip;
                    if !state.suppressed {
                        response.dnd_set_drag_payload(widget);
                    }
                    if response.drag_started()
                        && state.drag.is_none()
                        && !state.suppressed
                        && ui.input(|i| i.pointer.any_down())
                    {
                        let origin = ui
                            .input(|i| i.pointer.press_origin())
                            .map(|p| {
                                ui.ctx()
                                    .layer_transform_from_global(ui.layer_id())
                                    .unwrap_or_default()
                                    .mul_pos(p)
                            })
                            .unwrap_or(grip.center());
                        state.drag = Some(Drag {
                            widget,
                            original: settings.home_order.clone(),
                            grab: origin.y - rect.top(),
                        });
                        ui.ctx().request_repaint();
                    }
                    for x in [-2.5, 2.5] {
                        for y in [-5.0, 0.0, 5.0] {
                            ui.painter().circle_filled(
                                grip.center() + vec2(x, y),
                                1.0,
                                if dragging { TEXT } else { MUTED },
                            );
                        }
                    }
                    response
                        .on_hover_cursor(if dragging {
                            CursorIcon::Grabbing
                        } else {
                            CursorIcon::Grab
                        })
                        .on_hover_text("Drag to rearrange · Escape to cancel");
                    let mut visible = !settings.home_hidden.contains(&widget);
                    let toggle = ui.add_enabled(
                        !dragging,
                        egui::Checkbox::new(
                            &mut visible,
                            egui::RichText::new(widget.label()).size(13.0).color(TEXT),
                        ),
                    );
                    hit.toggle = toggle.rect;
                    if toggle.changed() {
                        if visible {
                            settings.home_hidden.retain(|w| *w != widget);
                        } else {
                            settings.home_hidden.push(widget);
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let down = arrow(
                            ui,
                            false,
                            !dragging && index + 1 < settings.home_order.len(),
                            reduced,
                        );
                        hit.down = down.rect;
                        if down.clicked() {
                            reorder = Some((widget, index + 1));
                        }
                        let up = arrow(ui, true, !dragging && index > 0, reduced);
                        hit.up = up.rect;
                        if up.clicked() {
                            reorder = Some((widget, index - 1));
                        }
                    });
                },
            );
        });
        targets.push(hit);
    }
    if let Some((widget, to)) = reorder {
        settings.move_widget(widget, to);
        ui.ctx().request_repaint();
    }
    ui.ctx().data_mut(|d| {
        d.insert_temp(key(), state);
        d.insert_temp(egui::Id::new("home-editor-targets"), targets.clone());
    });
    targets
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Modifiers, PointerButton, Pos2, RawInput};
    fn frame(
        ctx: &egui::Context,
        s: &mut Settings,
        time: f64,
        events: Vec<Event>,
    ) -> Vec<RowTargets> {
        let mut targets = Vec::new();
        let _ = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(600.0, 800.0))),
                time: Some(time),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    egui::ScrollArea::vertical()
                        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                        .max_height(600.0)
                        .show(ui, |ui| {
                            targets = show(ui, s);
                        });
                });
            },
        );
        targets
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
    fn visibility_and_arrow_clicks_with_pointer_jitter_never_start_dragging() {
        let ctx = egui::Context::default();
        let mut s = Settings::default();
        let rows = frame(&ctx, &mut s, 0.0, vec![]);
        let at = rows
            .iter()
            .find(|r| r.widget == HomeWidget::Clock)
            .unwrap()
            .toggle
            .center();
        frame(
            &ctx,
            &mut s,
            0.1,
            vec![Event::PointerMoved(at), pointer(at, true)],
        );
        frame(
            &ctx,
            &mut s,
            0.2,
            vec![Event::PointerMoved(at + vec2(3.0, 1.0))],
        );
        assert!(!egui::DragAndDrop::has_any_payload(&ctx));
        let rows = frame(&ctx, &mut s, 0.3, vec![pointer(at + vec2(3.0, 1.0), false)]);
        assert!(s.home_hidden.contains(&HomeWidget::Clock));
        let at = rows[0].down.center();
        frame(
            &ctx,
            &mut s,
            0.4,
            vec![Event::PointerMoved(at), pointer(at, true)],
        );
        frame(
            &ctx,
            &mut s,
            0.5,
            vec![Event::PointerMoved(at + vec2(2.0, 1.0))],
        );
        assert!(!egui::DragAndDrop::has_any_payload(&ctx));
        frame(&ctx, &mut s, 0.6, vec![pointer(at + vec2(2.0, 1.0), false)]);
        assert_eq!(s.home_order[1], HomeWidget::Media);
    }
    #[test]
    fn only_a_grip_drag_reorders_and_does_not_toggle_visibility() {
        let ctx = egui::Context::default();
        let mut s = Settings::default();
        let rows = frame(&ctx, &mut s, 0.0, vec![]);
        let at = rows[0].grip.center();
        let to = rows[2].toggle.center();
        let hidden = s.home_hidden.clone();
        frame(
            &ctx,
            &mut s,
            0.1,
            vec![Event::PointerMoved(at), pointer(at, true)],
        );
        frame(
            &ctx,
            &mut s,
            0.2,
            vec![Event::PointerMoved(at + vec2(12.0, 0.0))],
        );
        assert!(egui::DragAndDrop::has_any_payload(&ctx));
        let moving = frame(&ctx, &mut s, 0.3, vec![Event::PointerMoved(to)]);
        assert_eq!(
            s.home_order[2],
            HomeWidget::Media,
            "Order must update before release"
        );
        assert!(is_dragging(&ctx));
        let neighbour = moving
            .iter()
            .find(|row| row.widget == HomeWidget::Clock)
            .unwrap();
        assert!(
            neighbour.rect.top() > rows[0].rect.top() && neighbour.rect.top() < rows[1].rect.top(),
            "Neighbour should be moving between slots"
        );
        frame(&ctx, &mut s, 0.4, vec![pointer(to, false)]);
        assert_eq!(s.home_order[2], HomeWidget::Media);
        assert_eq!(s.home_hidden, hidden);
        assert!(!egui::DragAndDrop::has_any_payload(&ctx));
    }
    #[test]
    fn escape_restores_the_original_order_after_multiple_live_moves() {
        let ctx = egui::Context::default();
        let mut s = Settings::default();
        let original = s.home_order.clone();
        let rows = frame(&ctx, &mut s, 0.0, vec![]);
        let at = rows[0].grip.center();
        frame(
            &ctx,
            &mut s,
            0.1,
            vec![Event::PointerMoved(at), pointer(at, true)],
        );
        frame(
            &ctx,
            &mut s,
            0.2,
            vec![Event::PointerMoved(at + vec2(12.0, 0.0))],
        );
        frame(
            &ctx,
            &mut s,
            0.3,
            vec![Event::PointerMoved(rows[3].grip.center())],
        );
        assert_eq!(s.home_order[3], HomeWidget::Media);
        frame(
            &ctx,
            &mut s,
            0.4,
            vec![Event::PointerMoved(rows[1].grip.center())],
        );
        assert_eq!(s.home_order[1], HomeWidget::Media);
        frame(
            &ctx,
            &mut s,
            0.5,
            vec![Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            }],
        );
        assert_eq!(s.home_order, original);
        assert!(!is_dragging(&ctx));
    }
    #[test]
    fn reduced_motion_rearranges_neighbours_immediately_and_tracks_the_held_row() {
        let ctx = egui::Context::default();
        let mut s = Settings::default();
        s.reduce_motion = true;
        let rows = frame(&ctx, &mut s, 0.0, vec![]);
        let at = rows[0].grip.center();
        frame(
            &ctx,
            &mut s,
            0.1,
            vec![Event::PointerMoved(at), pointer(at, true)],
        );
        frame(
            &ctx,
            &mut s,
            0.2,
            vec![Event::PointerMoved(at + vec2(12.0, 0.0))],
        );
        let moving = frame(
            &ctx,
            &mut s,
            0.3,
            vec![Event::PointerMoved(rows[2].grip.center())],
        );
        assert_eq!(s.home_order[2], HomeWidget::Media);
        assert!(
            (moving
                .iter()
                .find(|r| r.widget == HomeWidget::Clock)
                .unwrap()
                .rect
                .top()
                - rows[0].rect.top())
            .abs()
                < 1.0
        );
        assert!(
            (moving
                .iter()
                .find(|r| r.widget == HomeWidget::Media)
                .unwrap()
                .rect
                .top()
                - rows[2].rect.top())
            .abs()
                < 1.0
        );
    }
}
