// Included in ui.rs: small feedback and compact-control details share native styling.
const COMPACT_CONTROL_STEP: f32 = 28.0;
const COMPACT_AWAKE_WIDTH: f32 = 26.0;

struct TrackTimes {
    elapsed: String,
    remaining: String,
    fraction: f32,
}
fn track_times(position: f64, duration: f64) -> Option<TrackTimes> {
    if !duration.is_finite() || duration <= 0.0 || !position.is_finite() {
        return None;
    }
    let position = position.clamp(0.0, duration);
    Some(TrackTimes {
        elapsed: time(position),
        remaining: format!("−{}", time((duration - position).ceil())),
        fraction: (position / duration) as f32,
    })
}
fn compact_awake_rect(r: Rect) -> Rect {
    Rect::from_center_size(pos2(r.right() - 10.0, r.center().y), vec2(24.0, 26.0))
}
fn compact_awake_control(ui: &mut egui::Ui, r: Rect, enabled: bool, hint: &str) -> bool {
    let response = ui.interact(
        r,
        ui.id().with("compact-awake"),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    if enabled && (response.hovered() || response.is_pointer_button_down_on()) {
        ui.painter().rect_filled(
            r.shrink(1.0),
            6,
            Color32::from_white_alpha(if response.is_pointer_button_down_on() {
                20
            } else {
                12
            }),
        );
    }
    draw_icon(
        ui.painter(),
        Rect::from_center_size(r.center(), vec2(14.0, 14.0)),
        Icon::Coffee,
        if enabled { GREEN } else { MUTED },
    );
    if enabled {
        crate::polish::focus(ui, &response, 6.0);
    }
    let clicked = enabled && response.clicked();
    response
        .on_hover_cursor(if enabled {
            egui::CursorIcon::PointingHand
        } else {
            egui::CursorIcon::Default
        })
        .on_hover_text(hint);
    clicked
}
fn compact_controls_area(r: Rect, settings: &Settings, awake: bool) -> Rect {
    let count = [
        settings.compact_previous,
        settings.compact_play_pause,
        settings.compact_next,
    ]
    .into_iter()
    .filter(|v| *v)
    .count();
    let right = r.right() - if awake { COMPACT_AWAKE_WIDTH } else { 0.0 };
    let playback = if count > 0 {
        Rect::from_min_max(
            pos2(
                right - count as f32 * COMPACT_CONTROL_STEP,
                r.center().y - 14.0,
            ),
            pos2(right + 3.0, r.center().y + 14.0),
        )
    } else {
        Rect::NOTHING
    };
    if awake {
        playback.union(compact_awake_rect(r))
    } else {
        playback
    }
}
fn copy_feedback(ui: &egui::Ui, r: Rect, active: bool) -> bool {
    if !active {
        return false;
    }
    let galley = ui
        .painter()
        .layout_no_wrap("Copied".into(), body_font(11.0), GREEN);
    if r.width() < galley.size().x + 16.0 || r.height() < galley.size().y {
        return false;
    }
    ui.painter()
        .with_clip_rect(r.intersect(ui.clip_rect()))
        .galley(
            pos2(
                r.center().x - galley.size().x * 0.5,
                r.center().y - galley.size().y * 0.5,
            ),
            galley,
            GREEN,
        );
    true
}
#[derive(Debug, PartialEq)]
enum CollectionAction {
    Copy,
    Open,
    Drag,
}
fn collection_action(kind: &Kind, response: &egui::Response) -> Option<CollectionAction> {
    if response.drag_started() {
        Some(CollectionAction::Drag)
    } else if *kind == Kind::Image && response.clicked() {
        Some(CollectionAction::Copy)
    } else if *kind != Kind::Image && response.double_clicked() {
        Some(CollectionAction::Open)
    } else {
        None
    }
}

#[cfg(test)]
mod detail_tests {
    use super::*;
    fn click(at: Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        }
    }
    #[test]
    fn remaining_time_clamps_seek_bounds_and_keeps_the_final_second_visible() {
        let t = track_times(41.8, 238.0).unwrap();
        assert_eq!(
            (t.elapsed.as_str(), t.remaining.as_str()),
            ("0:41", "−3:17")
        );
        assert_eq!(track_times(237.9, 238.0).unwrap().remaining, "−0:01");
        assert_eq!(track_times(999.0, 238.0).unwrap().remaining, "−0:00");
        assert_eq!(track_times(-10.0, 238.0).unwrap().elapsed, "0:00");
        for (p, d) in [(0.0, 0.0), (f64::NAN, 5.0), (3.0, f64::INFINITY)] {
            assert!(track_times(p, d).is_none());
        }
    }
    #[test]
    fn one_image_click_copies_once_but_dragging_and_file_selection_do_not_copy() {
        for kind in [Kind::Image, Kind::File] {
            let ctx = egui::Context::default();
            let r = Rect::from_min_size(pos2(30.0, 30.0), vec2(90.0, 72.0));
            let at = r.center();
            let mut actions = vec![];
            let frames = vec![
                vec![],
                vec![egui::Event::PointerMoved(at), click(at, true)],
                vec![click(at, false)],
                vec![egui::Event::PointerMoved(at), click(at, true)],
                vec![egui::Event::PointerMoved(at + vec2(45.0, 0.0))],
                vec![click(at + vec2(45.0, 0.0), false)],
            ];
            for (i, events) in frames.into_iter().enumerate() {
                let _ = ctx.run(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 200.0))),
                        time: Some(i as f64 * 0.1),
                        events,
                        ..Default::default()
                    },
                    |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            let response =
                                ui.interact(r, ui.id().with("image"), Sense::click_and_drag());
                            if let Some(action) = collection_action(&kind, &response) {
                                actions.push(action);
                            }
                        });
                    },
                );
            }
            assert_eq!(
                actions,
                if kind == Kind::Image {
                    vec![CollectionAction::Copy, CollectionAction::Drag]
                } else {
                    vec![CollectionAction::Drag]
                }
            );
        }
    }
    #[test]
    fn compact_awake_click_is_disabled_while_pending_and_never_opens_the_parent() {
        for enabled in [true, false] {
            let ctx = egui::Context::default();
            let r = Rect::from_min_size(pos2(20.0, 20.0), vec2(300.0, 24.0));
            let at = compact_awake_rect(r).center();
            let mut toggles = 0;
            let mut opened = false;
            let mut s = Settings::default();
            s.compact_previous = false;
            s.compact_play_pause = false;
            s.compact_next = false;
            for events in [
                vec![],
                vec![egui::Event::PointerMoved(at), click(at, true)],
                vec![click(at, false)],
            ] {
                let _ = ctx.run(
                    egui::RawInput {
                        events,
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 120.0))),
                        ..Default::default()
                    },
                    |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            let parent =
                                ui.interact(r.expand(12.0), ui.id().with("pill"), Sense::click());
                            if compact_awake_control(
                                ui,
                                compact_awake_rect(r),
                                enabled,
                                "Turn Keep awake off",
                            ) {
                                toggles += 1;
                            }
                            if parent.clicked() && !compact_controls_area(r, &s, true).contains(at)
                            {
                                opened = true;
                            }
                        });
                    },
                );
            }
            assert_eq!(toggles, if enabled { 1 } else { 0 });
            assert!(!opened);
            assert!(compact_controls_area(r, &s, true).contains(at));
        }
    }
    #[test]
    fn all_compact_playback_hitboxes_stay_inside_the_control_area() {
        let r = Rect::from_min_size(pos2(20.0, 20.0), vec2(400.0, 24.0));
        for mask in 0..8 {
            for awake in [false, true] {
                let mut s = Settings::default();
                s.compact_previous = mask & 1 != 0;
                s.compact_play_pause = mask & 2 != 0;
                s.compact_next = mask & 4 != 0;
                let area = compact_controls_area(r, &s, awake);
                let mut right = r.right() - if awake { COMPACT_AWAKE_WIDTH } else { 0.0 };
                for show in [s.compact_next, s.compact_play_pause, s.compact_previous] {
                    if show {
                        let b = Rect::from_center_size(
                            pos2(right - 10.0, r.center().y),
                            vec2(25.0, 26.0),
                        );
                        assert!(area.contains(b.left_top()) && area.contains(b.right_bottom()));
                        right -= COMPACT_CONTROL_STEP;
                    }
                }
            }
        }
    }
    #[test]
    fn copy_feedback_uses_only_existing_header_space() {
        let ctx = egui::Context::default();
        let mut shown = vec![];
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let before = ui.cursor();
                for width in [30.0, 160.0] {
                    shown.push(copy_feedback(
                        ui,
                        Rect::from_min_size(pos2(20.0, 20.0), vec2(width, 28.0)),
                        true,
                    ));
                }
                assert_eq!(
                    ui.cursor(),
                    before,
                    "Copy feedback must not allocate a row or change height"
                );
            });
        });
        assert_eq!(shown, vec![false, true]);
    }
}
