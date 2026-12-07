//! Fixed spatial slots. Only the small grip owns the drag; controls keep their clicks.
use crate::{
    model::{HomeLayout, HomeWidget, Settings},
    motion::Spring,
};
use egui::{Color32, Rect, Sense, Stroke, pos2, vec2};
use std::collections::HashMap;

pub fn slots(layout: HomeLayout, width: f32) -> Vec<Rect> {
    let gap = 8.0;
    let half = (width - gap) * 0.5;
    let rect = |x, y, w, h| Rect::from_min_size(pos2(x, y), vec2(w, h));
    if layout == HomeLayout::Wide {
        let quarter = (half - gap) * 0.5;
        let mut result = vec![
            rect(0., 0., half, 164.),
            rect(half + gap, 0., quarter, 164.),
            rect(half + gap + quarter + gap, 0., quarter, 164.),
            rect(0., 172., width, 54.),
            rect(0., 234., half, 104.),
            rect(half + gap, 234., half, 104.),
        ];
        for i in 0..HomeWidget::ALL.len().saturating_sub(6) {
            result.push(rect(
                (i % 2) as f32 * (half + gap),
                346.0 + (i / 2) as f32 * 112.0,
                half,
                104.0,
            ));
        }
        result
    } else if layout == HomeLayout::Grid {
        let mut result = vec![
            rect(0., 0., width, 164.),
            rect(0., 172., half, 84.),
            rect(half + gap, 172., half, 84.),
            rect(0., 264., width, 54.),
        ];
        for i in 0..HomeWidget::ALL.len().saturating_sub(4) {
            result.push(rect(
                (i % 2) as f32 * (half + gap),
                326. + (i / 2) as f32 * 112.,
                half,
                104.,
            ));
        }
        result
    } else if layout == HomeLayout::Stack {
        let mut top = 0.;
        (0..HomeWidget::ALL.len())
            .map(|i| {
                let h = if i == 0 {
                    164.
                } else if i == 3 {
                    54.
                } else {
                    104.
                };
                let r = rect(0., top, width, h);
                top += h + gap;
                r
            })
            .collect()
    } else {
        (0..HomeWidget::ALL.len())
            .map(|i| {
                rect(
                    (i % 2) as f32 * (half + gap),
                    (i / 2) as f32 * 148.,
                    half,
                    140.,
                )
            })
            .collect()
    }
}
pub fn height(settings: &Settings, width: f32) -> f32 {
    slots(settings.home_layout, width)
        .iter()
        .zip(settings.home_slots())
        .filter(|(_, w)| !settings.home_hidden.contains(w))
        .map(|(r, _)| r.bottom())
        .fold(48., f32::max)
}
#[derive(Clone)]
struct Drag {
    widget: HomeWidget,
    original: Vec<HomeWidget>,
    layout: HomeLayout,
    grab: egui::Vec2,
    size: egui::Vec2,
    over: usize,
}
#[derive(Clone, Default)]
struct State {
    drag: Option<Drag>,
    positions: HashMap<HomeWidget, [Spring; 2]>,
    layout: Option<HomeLayout>,
}
fn key() -> egui::Id {
    egui::Id::new("home-spatial-editor")
}
pub fn is_dragging(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<State>(key()))
        .is_some_and(|s| s.drag.is_some())
}
pub fn cancel(ctx: &egui::Context, settings: &mut Settings) -> bool {
    let mut state = ctx.data(|d| d.get_temp::<State>(key())).unwrap_or_default();
    let Some(drag) = state.drag.take() else {
        return false;
    };
    if settings.home_layout == drag.layout {
        settings.set_home_slots(drag.original);
    }
    ctx.data_mut(|d| d.insert_temp(key(), state));
    ctx.request_repaint();
    true
}
#[derive(Clone, Debug)]
#[cfg_attr(not(test), allow(dead_code))]
pub struct Target {
    pub widget: HomeWidget,
    pub rect: Rect,
    pub grip: Rect,
    pub toggle: Rect,
}
pub fn show(ui: &mut egui::Ui, settings: &mut Settings) -> Vec<Target> {
    if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
        cancel(ui.ctx(), settings);
    }
    let mut state = ui
        .ctx()
        .data(|d| d.get_temp::<State>(key()))
        .unwrap_or_default();
    if state.layout != Some(settings.home_layout) {
        state.positions.clear();
        state.drag = None;
        state.layout = Some(settings.home_layout);
    }
    let width = ui.available_width();
    let geometry = slots(settings.home_layout, width);
    let scale = if settings.home_layout == HomeLayout::Stack {
        0.38
    } else {
        0.58
    };
    let height = if settings.home_layout == HomeLayout::Stack {
        geometry.len() as f32 * 46.0 + 20.0
    } else {
        geometry
            .iter()
            .map(|r| r.bottom() * scale)
            .fold(0., f32::max)
    };
    let (board, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let rects: Vec<_> = geometry
        .iter()
        .enumerate()
        .map(|(i, r)| {
            if settings.home_layout == HomeLayout::Stack {
                return Rect::from_min_size(
                    board.min
                        + vec2(
                            0.,
                            if i == 0 {
                                0.
                            } else {
                                66. + (i - 1) as f32 * 46.
                            },
                        ),
                    vec2(width, if i == 0 { 60. } else { 40. }),
                );
            }
            Rect::from_min_size(
                board.min + vec2(r.left(), r.top() * scale),
                vec2(r.width(), r.height() * scale),
            )
        })
        .collect();
    let pointer = ui.input(|i| i.pointer.latest_pos()).map(|p| {
        ui.ctx()
            .layer_transform_from_global(ui.layer_id())
            .unwrap_or_default()
            .mul_pos(p)
    });
    if let Some(drag) = state.drag.as_mut() {
        if drag.layout != settings.home_layout {
            state.drag = None;
        } else if let Some(at) = pointer {
            if at.y > ui.clip_rect().bottom() - 25.0 {
                ui.scroll_with_delta(vec2(0.0, -260.0 * ui.input(|i| i.stable_dt)));
            } else if at.y < ui.clip_rect().top() + 25.0 {
                ui.scroll_with_delta(vec2(0.0, 260.0 * ui.input(|i| i.stable_dt)));
            }
            if let Some(to) = rects.iter().position(|r| r.contains(at)) {
                if to != drag.over {
                    let mut order = settings.home_slots().to_vec();
                    if let Some(from) = order.iter().position(|w| *w == drag.widget) {
                        order.swap(from, to);
                        settings.set_home_slots(order);
                    }
                    drag.over = to;
                }
            }
        }
    }
    if !ui.input(|i| i.pointer.primary_down()) {
        state.drag = None;
    }
    let dt = ui.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let mut targets = Vec::new();
    let order = settings.home_slots().to_vec();
    let mut draw_order: Vec<_> = (0..order.len()).collect();
    draw_order.sort_by_key(|i| state.drag.as_ref().is_some_and(|d| d.widget == order[*i]));
    for i in draw_order {
        let widget = order[i];
        let slot = rects[i];
        let held = state.drag.as_ref().filter(|d| d.widget == widget);
        let springs = state
            .positions
            .entry(widget)
            .or_insert([Spring::new(slot.left()), Spring::new(slot.top())]);
        let r;
        if let (Some(d), Some(at)) = (held, pointer) {
            r = Rect::from_min_size(at - d.grab, d.size);
            springs[0].snap(r.left());
            springs[1].snap(r.top());
        } else {
            if settings.reduce_motion {
                springs[0].snap(slot.left());
                springs[1].snap(slot.top());
            } else {
                springs[0].advance(slot.left(), dt, 30.);
                springs[1].advance(slot.top(), dt, 30.);
            }
            r = Rect::from_min_size(pos2(springs[0].value, springs[1].value), slot.size());
            if springs[0].active(slot.left()) || springs[1].active(slot.top()) {
                ui.ctx().request_repaint();
            }
        }
        let visible = !settings.home_hidden.contains(&widget);
        let paint = ui.painter().with_clip_rect(board.intersect(ui.clip_rect()));
        paint.rect_filled(
            r,
            8,
            if held.is_some() {
                Color32::from_gray(37)
            } else {
                Color32::from_gray(23)
            },
        );
        paint.rect_stroke(
            r,
            8,
            Stroke::new(
                1.0_f32,
                Color32::from_gray(if held.is_some() { 100 } else { 42 }),
            ),
            egui::StrokeKind::Inside,
        );
        let grip = Rect::from_min_size(r.min + vec2(4., 4.), vec2(25., 26.));
        let response = ui.interact(
            grip,
            ui.id().with(("slot-grip", widget)),
            Sense::click_and_drag(),
        );
        for x in [0., 4.] {
            for y in [-4., 0., 4.] {
                paint.circle_filled(grip.center() + vec2(x - 2., y), 1., Color32::from_gray(125));
            }
        }
        if response.drag_started() {
            if let Some(at) = pointer {
                state.drag = Some(Drag {
                    widget,
                    original: settings.home_slots().to_vec(),
                    layout: settings.home_layout,
                    grab: ui
                        .ctx()
                        .layer_transform_from_global(ui.layer_id())
                        .unwrap_or_default()
                        .mul_pos(ui.input(|i| i.pointer.press_origin()).unwrap_or(at))
                        - r.min,
                    size: r.size(),
                    over: i,
                });
            }
        }
        if response.has_focus() {
            let delta = if ui.input(|k| {
                k.key_pressed(egui::Key::ArrowRight) || k.key_pressed(egui::Key::ArrowDown)
            }) {
                1
            } else if ui
                .input(|k| k.key_pressed(egui::Key::ArrowLeft) || k.key_pressed(egui::Key::ArrowUp))
            {
                -1
            } else {
                0
            };
            if delta != 0 {
                let to = (i as i32 + delta).clamp(0, (order.len() - 1) as i32) as usize;
                let mut order = settings.home_slots().to_vec();
                order.swap(i, to);
                settings.set_home_slots(order);
            }
        }
        response
            .on_hover_cursor(egui::CursorIcon::Grab)
            .on_hover_text(
                "Drag to another space · Escape cancels · arrow keys move the focused grip",
            );
        let toggle = Rect::from_min_size(r.right_top() + vec2(-27., 5.), vec2(22., 24.));
        let resp = ui.interact(
            toggle,
            ui.id().with(("slot-toggle", widget)),
            Sense::click(),
        );
        paint.circle_stroke(
            toggle.center(),
            5.,
            Stroke::new(1.0_f32, Color32::from_gray(if visible { 210 } else { 90 })),
        );
        if visible {
            paint.circle_filled(toggle.center(), 2.5, Color32::from_gray(210));
        }
        if resp.clicked() {
            if visible {
                settings.home_hidden.push(widget);
            } else {
                settings.home_hidden.retain(|w| *w != widget);
            }
        }
        resp.on_hover_text(if visible { "Hide block" } else { "Show block" });
        let label = paint.layout(
            widget.label().into(),
            egui::FontId::proportional(11.),
            Color32::from_gray(if visible { 220 } else { 110 }),
            (r.width() - 16.).max(20.),
        );
        let at = pos2(
            r.center().x - label.size().x * 0.5,
            r.center().y - label.size().y * 0.5 + if r.height() > 55. { 8. } else { 0. },
        );
        paint.galley(at, label, Color32::WHITE);
        targets.push(Target {
            widget,
            rect: r,
            grip,
            toggle,
        });
    }
    ui.ctx().data_mut(|d| {
        d.insert_temp(key(), state);
        d.insert_temp(egui::Id::new("home-board-targets"), targets.clone());
    });
    targets
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Modifiers, PointerButton, Pos2, RawInput};
    fn frame(ctx: &egui::Context, s: &mut Settings, time: f64, events: Vec<Event>) -> Vec<Target> {
        let mut targets = Vec::new();
        let _ = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(760., 700.))),
                time: Some(time),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    targets = show(ui, s);
                });
            },
        );
        targets
    }
    fn press(at: Pos2, pressed: bool) -> Event {
        Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }
    }
    #[test]
    fn sideways_and_vertical_moves_are_live_and_escape_restores_the_preset() {
        for layout in [
            HomeLayout::Wide,
            HomeLayout::Split,
            HomeLayout::Grid,
            HomeLayout::Stack,
        ] {
            let ctx = egui::Context::default();
            let mut s = Settings::default();
            s.home_layout = layout;
            let original = s.home_slots().to_vec();
            let hidden = s.home_hidden.clone();
            let rows = frame(&ctx, &mut s, 0., vec![]);
            let at = rows[0].grip.center();
            frame(
                &ctx,
                &mut s,
                0.1,
                vec![Event::PointerMoved(at), press(at, true)],
            );
            frame(
                &ctx,
                &mut s,
                0.2,
                vec![Event::PointerMoved(at + vec2(13., 0.))],
            );
            let side = if layout == HomeLayout::Wide { 2 } else { 1 };
            let moving = frame(
                &ctx,
                &mut s,
                0.3,
                vec![Event::PointerMoved(rows[side].rect.center())],
            );
            assert_eq!(
                s.home_slots()[side],
                HomeWidget::Media,
                "Must swap before release"
            );
            assert!(is_dragging(&ctx));
            let neighbour = moving.iter().find(|r| r.widget == original[side]).unwrap();
            assert!(
                neighbour.rect.min.distance(rows[0].rect.min) > 0.1,
                "Neighbour has not jumped instantly to its target"
            );
            frame(
                &ctx,
                &mut s,
                0.4,
                vec![Event::PointerMoved(rows[5].rect.center())],
            );
            assert_eq!(s.home_slots()[5], HomeWidget::Media);
            frame(
                &ctx,
                &mut s,
                0.5,
                vec![Event::Key {
                    key: egui::Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                }],
            );
            assert_eq!(s.home_slots(), original);
            assert_eq!(s.home_hidden, hidden);
            assert!(!is_dragging(&ctx));
        }
    }
    #[test]
    fn visibility_click_with_jitter_does_not_drag_and_release_commits_slots() {
        let ctx = egui::Context::default();
        let mut s = Settings::default();
        s.home_layout = HomeLayout::Wide;
        let rows = frame(&ctx, &mut s, 0., vec![]);
        let at = rows[1].toggle.center();
        frame(
            &ctx,
            &mut s,
            0.1,
            vec![Event::PointerMoved(at), press(at, true)],
        );
        frame(
            &ctx,
            &mut s,
            0.2,
            vec![Event::PointerMoved(at + vec2(2., 1.))],
        );
        assert!(!is_dragging(&ctx));
        let rows = frame(&ctx, &mut s, 0.3, vec![press(at + vec2(2., 1.), false)]);
        assert!(s.home_hidden.contains(&HomeWidget::Clock));
        let at = rows[0].grip.center();
        let to = rows[1].rect.center();
        frame(
            &ctx,
            &mut s,
            0.4,
            vec![Event::PointerMoved(at), press(at, true)],
        );
        frame(
            &ctx,
            &mut s,
            0.5,
            vec![Event::PointerMoved(at + vec2(13., 0.))],
        );
        frame(&ctx, &mut s, 0.6, vec![Event::PointerMoved(to)]);
        assert_eq!(s.home_slots()[1], HomeWidget::Media);
        frame(&ctx, &mut s, 0.7, vec![press(to, false)]);
        assert_eq!(s.home_slots()[1], HomeWidget::Media);
        assert!(!is_dragging(&ctx));
        assert_eq!(
            s.home_split,
            HomeWidget::ALL.to_vec(),
            "Other preset stays independent"
        );
    }
    #[test]
    fn slots_fit_and_do_not_overlap_at_all_supported_widths() {
        for layout in [
            HomeLayout::Wide,
            HomeLayout::Split,
            HomeLayout::Grid,
            HomeLayout::Stack,
        ] {
            for width in [452., 520., 732., 912., 1372.] {
                let r = slots(layout, width);
                assert_eq!(r.len(), HomeWidget::ALL.len());
                for (i, a) in r.iter().enumerate() {
                    assert!(a.width() > 0. && a.left() >= 0. && a.right() <= width + 0.01);
                    for b in &r[i + 1..] {
                        assert!(!a.intersects(*b));
                    }
                }
            }
        }
    }
    #[test]
    fn hidden_bottom_slots_do_not_make_wide_layout_tall() {
        let mut s = Settings::default();
        s.home_layout = HomeLayout::Wide;
        assert_eq!(height(&s, 912.), 226.);
        s.home_hidden.clear();
        assert_eq!(height(&s, 912.), 786.);
    }
}
