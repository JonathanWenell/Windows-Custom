//! Shared, bounded reading surface. Only the transcript scrolls; controls keep
//! their place when text grows or the notch is resized.
use egui::{self, Align2, Color32, FontId, Rect, RichText, Sense, Stroke, pos2, vec2};
const TEXT: Color32 = Color32::from_rgb(233, 233, 236);
const MUTED: Color32 = Color32::from_rgb(150, 150, 158);
pub const DOCK_AT: f32 = 640.;
pub const TEXT_SIZE: f32 = 15.;
pub const READING_WIDTH: f32 = 720.;
pub fn text_size(ctx: &egui::Context) -> f32 {
    ctx.data(|d| d.get_temp::<f32>(egui::Id::new("ai-text-size")))
        .unwrap_or(TEXT_SIZE)
        .clamp(13., 18.)
}
/// Keep long replies readable on a wide notch without wasting narrow layouts.
pub fn column(rect: Rect) -> Rect {
    Rect::from_center_size(
        rect.center(),
        vec2(rect.width().min(READING_WIDTH), rect.height()),
    )
}
#[derive(Clone, Copy)]
pub struct Split {
    pub main: Rect,
    pub sidebar: Option<Rect>,
}
pub fn split(rect: Rect, sidebar: bool) -> Split {
    let side = if sidebar && rect.width() >= DOCK_AT {
        Some(220_f32.min(rect.width() * 0.26))
    } else {
        None
    };
    Split {
        main: Rect::from_min_max(
            rect.min,
            pos2(rect.right() - side.map_or(0., |w| w + 20.), rect.bottom()),
        ),
        sidebar: side.map(|w| Rect::from_min_max(pos2(rect.right() - w, rect.top()), rect.max)),
    }
}
pub fn child(ui: &mut egui::Ui, rect: Rect, id: impl std::hash::Hash) -> egui::Ui {
    let mut child = ui.new_child(egui::UiBuilder::new().id_salt(id).max_rect(rect));
    child.set_clip_rect(rect.intersect(ui.clip_rect()));
    child
}
pub fn rule(ui: &mut egui::Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.), Sense::hover());
    ui.painter().rect_filled(r, 0, Color32::from_gray(29));
}
#[derive(Clone, Copy)]
pub enum Icon {
    Plus,
    Chats,
    More,
    Send,
    Stop,
    Back,
    Refresh,
    Down,
}
pub fn icon_button(
    ui: &mut egui::Ui,
    icon: Icon,
    enabled: bool,
    selected: bool,
    hint: &str,
) -> egui::Response {
    let (r, response) = ui.allocate_exact_size(
        vec2(28., 28.),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let action = matches!(icon, Icon::Send | Icon::Stop);
    let color = if action && enabled {
        Color32::from_gray(20)
    } else if enabled {
        TEXT
    } else {
        Color32::from_gray(78)
    };
    if action {
        ui.painter().circle_filled(
            r.center(),
            13.,
            Color32::from_gray(if enabled {
                if response.is_pointer_button_down_on() {
                    195
                } else {
                    233
                }
            } else {
                38
            }),
        );
    } else if selected || (enabled && response.hovered()) {
        ui.painter().rect_filled(
            r,
            7,
            Color32::from_gray(if response.is_pointer_button_down_on() {
                43
            } else {
                27
            }),
        );
    }
    let c = r.center();
    let stroke = Stroke::new(1.4_f32, color);
    match icon {
        Icon::Plus => {
            ui.painter()
                .line_segment([c - vec2(5., 0.), c + vec2(5., 0.)], stroke);
            ui.painter()
                .line_segment([c - vec2(0., 5.), c + vec2(0., 5.)], stroke);
        }
        Icon::Chats => {
            let a = Rect::from_center_size(c, vec2(15., 12.));
            ui.painter()
                .rect_stroke(a, 2, stroke, egui::StrokeKind::Inside);
            ui.painter().line_segment(
                [
                    pos2(c.x + 2., a.top() + 1.),
                    pos2(c.x + 2., a.bottom() - 1.),
                ],
                stroke,
            );
        }
        Icon::More => {
            for dx in [-4., 0., 4.] {
                ui.painter().circle_filled(c + vec2(dx, 0.), 1.2, color);
            }
        }
        Icon::Send => {
            ui.painter()
                .line_segment([c + vec2(0., 6.), c - vec2(0., 5.)], stroke);
            ui.painter()
                .line_segment([c + vec2(-4., -1.), c - vec2(0., 5.)], stroke);
            ui.painter()
                .line_segment([c + vec2(4., -1.), c - vec2(0., 5.)], stroke);
        }
        Icon::Stop => {
            ui.painter()
                .rect_filled(Rect::from_center_size(c, vec2(9., 9.)), 2, color);
        }
        Icon::Back => {
            ui.painter()
                .line_segment([c + vec2(5., 0.), c - vec2(5., 0.)], stroke);
            ui.painter()
                .line_segment([c + vec2(-1., -4.), c - vec2(5., 0.)], stroke);
            ui.painter()
                .line_segment([c + vec2(-1., 4.), c - vec2(5., 0.)], stroke);
        }
        Icon::Refresh => {
            let points: Vec<_> = (0..20)
                .map(|i| {
                    let a = 0.4 + i as f32 * 0.26;
                    c + vec2(a.cos(), a.sin()) * 6.
                })
                .collect();
            ui.painter().add(egui::Shape::line(points, stroke));
            ui.painter()
                .line_segment([c + vec2(6., -1.), c + vec2(6., 4.)], stroke);
            ui.painter()
                .line_segment([c + vec2(6., 4.), c + vec2(1., 3.)], stroke);
        }
        Icon::Down => {
            ui.painter()
                .line_segment([c - vec2(0., 5.), c + vec2(0., 5.)], stroke);
            ui.painter()
                .line_segment([c + vec2(-4., 1.), c + vec2(0., 5.)], stroke);
            ui.painter()
                .line_segment([c + vec2(4., 1.), c + vec2(0., 5.)], stroke);
        }
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, hint));
    crate::polish::focus(ui, &response, 7.);
    response.on_hover_text(hint)
}
pub fn message(ui: &mut egui::Ui, user: bool, content: &str) {
    if content.is_empty() {
        return;
    }
    if user {
        let max_width = (ui.available_width() * 0.88).max(1.);
        let width = if content.len() > 4096 {
            max_width
        } else {
            let size = text_size(ui.ctx());
            (ui.fonts(|f| {
                f.layout(
                    content.to_owned(),
                    FontId::proportional(size),
                    TEXT,
                    (max_width - 28.).max(1.),
                )
                .size()
                .x
            }) + 28.)
                .clamp(28_f32.min(max_width), max_width)
        };
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
            egui::Frame::new()
                .fill(Color32::from_gray(23))
                .corner_radius(12)
                .inner_margin(egui::Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    ui.set_width((width - 28.).max(1.));
                    ui.vertical(|ui| {
                        crate::ai_markdown::show_user(ui, content);
                    });
                });
        });
    } else {
        crate::ai_markdown::show(ui, content);
    }
}
pub fn transcript<'a>(
    ui: &mut egui::Ui,
    rect: Rect,
    id: impl std::hash::Hash,
    messages: impl IntoIterator<Item = (&'a str, &'a str)>,
    stick: bool,
    provider: crate::ai::Provider,
) -> Rect {
    let id = egui::Id::new(id);
    let offset_id = id.with("selection-scroll-offset");
    let messages: Vec<_> = messages
        .into_iter()
        .enumerate()
        .map(|(index, (role, text))| (index, role, crate::ai_content::readable(role, text)))
        .filter(|(_, _, text)| !text.trim().is_empty())
        .collect();
    let jump = ui.ctx().data_mut(|d| {
        let id = egui::Id::new("ai-jump-latest");
        let jump = d.get_temp::<bool>(id).unwrap_or(false);
        d.insert_temp(id, false);
        jump
    });
    let finding = ui
        .ctx()
        .data(|d| d.get_temp::<String>(egui::Id::new("ai-find-query")))
        .is_some_and(|q| !q.is_empty());
    ui.ctx().data_mut(|d| {
        d.remove::<Rect>(egui::Id::new("ai-find-target"));
    });
    let mut pane = child(ui, rect, "transcript-pane");
    let mut scroll = egui::ScrollArea::vertical()
        .id_salt(id)
        .max_height(rect.height().max(0.))
        .min_scrolled_height(0.)
        .auto_shrink([false, false])
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .stick_to_bottom(stick && !finding);
    let edge = ui.input(|i| {
        if !i.pointer.primary_down()
            || !i.pointer.is_decidedly_dragging()
            || !i.pointer.press_origin().is_some_and(|p| rect.contains(p))
        {
            return 0.;
        }
        let Some(p) = i.pointer.interact_pos() else {
            return 0.;
        };
        if p.x < rect.left() - 16. || p.x > rect.right() + 16. {
            return 0.;
        }
        let band = 28.;
        if p.y < rect.top() + band {
            -((rect.top() + band - p.y) / band).clamp(0., 2.)
        } else if p.y > rect.bottom() - band {
            ((p.y - (rect.bottom() - band)) / band).clamp(0., 2.)
        } else {
            0.
        }
    });
    if edge != 0. && egui::text_selection::LabelSelectionState::load(ui.ctx()).has_selection() {
        let offset = ui
            .ctx()
            .data(|d| d.get_temp::<f32>(offset_id))
            .unwrap_or(0.);
        let dt = ui.input(|i| i.stable_dt).clamp(0.001, 0.05);
        scroll = scroll.vertical_scroll_offset((offset + edge * 420. * dt).max(0.));
        ui.ctx().request_repaint();
    }
    if ui.ctx().data(|d| {
        d.get_temp::<bool>(egui::Id::new("ai-preview-transcript-top"))
            .unwrap_or(false)
    }) {
        scroll = scroll.vertical_scroll_offset(0.);
    }
    let result = scroll.show(&mut pane, |ui| {
        ui.set_width(rect.width());
        let mut groups = 0_usize;
        let reading = column(rect);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.;
            ui.add_space((rect.width() - reading.width()) * 0.5);
            ui.vertical(|ui| {
                ui.set_width(reading.width());
                ui.spacing_mut().item_spacing.y = 0.;
                ui.add_space(6.);
                let mut previous = None;
                let mut index = 0;
                while index < messages.len() {
                    let (original, role, text) = &messages[index];
                    ui.ctx().data_mut(|d| {
                        d.insert_temp(egui::Id::new("ai-message-index"), *original);
                        d.insert_temp(egui::Id::new("ai-message-user"), *role == "user");
                        d.insert_temp(egui::Id::new("ai-find-ordinal"), 0_usize);
                    });
                    if previous.is_some() {
                        ui.add_space(if *role == "user" { 24. } else { 18. });
                    }
                    if *role == "progress" {
                        let end = (index + 1..messages.len())
                            .find(|i| messages[*i].1 != "progress")
                            .unwrap_or(messages.len());
                        let count = end - index;
                        groups += 1;
                        egui::CollapsingHeader::new(
                            RichText::new(format!(
                                "Activity · {count} {}",
                                if count == 1 { "update" } else { "updates" }
                            ))
                            .size(12.)
                            .color(MUTED),
                        )
                        .id_salt(("activity", index))
                        .open(
                            if ui
                                .ctx()
                                .data(|d| {
                                    d.get_temp::<Option<crate::ai_find::Hit>>(egui::Id::new(
                                        "ai-find-hit",
                                    ))
                                })
                                .flatten()
                                .is_some_and(|h| {
                                    messages[index..end].iter().any(|m| m.0 == h.message)
                                })
                            {
                                Some(true)
                            } else {
                                None
                            },
                        )
                        .show(ui, |ui| {
                            for (original, _, text) in &messages[index..end] {
                                ui.ctx().data_mut(|d| {
                                    d.insert_temp(egui::Id::new("ai-message-index"), *original);
                                    d.insert_temp(egui::Id::new("ai-find-ordinal"), 0_usize);
                                });
                                ui.horizontal_top(|ui| {
                                    ui.add(
                                        egui::Label::new(RichText::new("•").color(MUTED))
                                            .selectable(false),
                                    );
                                    crate::ai_markdown::show(ui, text);
                                });
                                ui.add_space(5.);
                            }
                        });
                        index = end;
                        previous = Some("progress");
                    } else {
                        ui.push_id(("message", original), |ui| {
                            message(ui, *role == "user", text)
                        });
                        previous = Some(*role);
                        index += 1;
                    }
                }
                ui.add_space(12.);
            });
        });
        ui.ctx()
            .data_mut(|d| d.insert_temp(egui::Id::new("ai-progress-groups"), groups));
    });
    let find_target = ui.ctx().data_mut(|d| {
        let jump = d
            .get_temp::<bool>(egui::Id::new("ai-find-jump"))
            .unwrap_or(false);
        d.remove::<bool>(egui::Id::new("ai-find-jump"));
        if jump {
            d.get_temp::<Rect>(egui::Id::new("ai-find-target"))
        } else {
            None
        }
    });
    if let Some(target) = find_target {
        let mut state = egui::scroll_area::State::default();
        state.offset.y = (result.state.offset.y + target.top() - result.inner_rect.top() - 12.)
            .clamp(
                0.,
                (result.content_size.y - result.inner_rect.height()).max(0.),
            );
        state.store(ui.ctx(), result.id);
        ui.ctx().request_repaint();
    }
    if jump {
        // Reset old momentum and resume following at the measured content end.
        let mut state = egui::scroll_area::State::default();
        state.offset = vec2(
            0.,
            (result.content_size.y - result.inner_rect.height()).max(0.),
        );
        state.store(ui.ctx(), result.id);
        ui.ctx().request_repaint();
    }
    ui.ctx().data_mut(|d| {
        d.insert_temp(egui::Id::new("ai-scroll-offset"), result.state.offset.y);
        d.insert_temp(offset_id, result.state.offset.y);
        d.insert_temp(
            egui::Id::new("ai-scroll-max"),
            (result.content_size.y - result.inner_rect.height()).max(0.),
        );
        d.insert_temp(
            egui::Id::new("ai-scroll-at-bottom"),
            result.content_size.y - result.inner_rect.height() - result.state.offset.y < 24.,
        );
    });
    let at_bottom =
        result.content_size.y - result.inner_rect.height() - result.state.offset.y < 24.;
    if !at_bottom
        && result.content_size.y > result.inner_rect.height() + 40.
        && !ui
            .ctx()
            .data(|d| d.get_temp::<bool>(egui::Id::new("ai-preview-transcript-top")))
            .unwrap_or(false)
    {
        let button = Rect::from_center_size(
            pos2(column(rect).right() - 19., rect.bottom() - 21.),
            vec2(30., 30.),
        );
        ui.ctx()
            .data_mut(|d| d.insert_temp(egui::Id::new("ai-jump-button"), button));
        ui.painter()
            .circle_filled(button.center(), 15., Color32::from_gray(32));
        ui.painter().circle_stroke(
            button.center(),
            15.,
            Stroke::new(1_f32, Color32::from_gray(56)),
        );
        let mut action = child(ui, button, "jump-to-latest");
        if icon_button(&mut action, Icon::Down, true, false, "Jump to latest reply").clicked() {
            ui.ctx()
                .data_mut(|d| d.insert_temp(egui::Id::new("ai-jump-latest"), true));
            ui.ctx().request_repaint();
        }
    }
    ui.ctx()
        .data_mut(|d| d.insert_temp(egui::Id::new("ai-reading-column"), column(rect)));
    if rect.contains(ui.input(|i| i.pointer.hover_pos().unwrap_or(egui::Pos2::ZERO)))
        && ui.input_mut(|i| {
            i.consume_key(egui::Modifiers::CTRL | egui::Modifiers::SHIFT, egui::Key::C)
        })
    {
        if !ui.ctx().data(|d| {
            d.get_temp::<bool>(egui::Id::new("ai-render-preview"))
                .unwrap_or(false)
        }) {
            ui.ctx().copy_text(crate::ai_content::conversation(
                messages
                    .iter()
                    .map(|(_, role, text)| (*role, text.as_ref())),
                provider,
            ));
        }
    }
    result.inner_rect
}
pub fn empty(ui: &mut egui::Ui, rect: Rect, provider: &str) {
    let c = pos2(rect.center().x, rect.top() + rect.height() * 0.42);
    ui.painter().text(
        c,
        Align2::CENTER_CENTER,
        "What’s on your mind?",
        FontId::proportional(22.),
        TEXT,
    );
    ui.painter().text(
        c + vec2(0., 29.),
        Align2::CENTER_CENTER,
        format!("Message {provider}"),
        FontId::proportional(13.),
        MUTED,
    );
}
pub fn composer_height(ui: &egui::Ui, draft: &str, width: f32) -> f32 {
    let size = text_size(ui.ctx());
    if draft.len() > 8192 {
        return size * 5.5 + 44.;
    }
    let height = ui.fonts(|fonts| {
        fonts
            .layout(
                draft.to_owned(),
                FontId::proportional(size),
                TEXT,
                (width - 28.).max(1.),
            )
            .size()
            .y
    });
    height.clamp(size * 1.5, size * 5.5) + 44.
}
pub fn reading_rect(rect: Rect, composer: f32, alert: bool) -> Rect {
    Rect::from_min_max(
        rect.min,
        pos2(
            rect.right(),
            (rect.bottom() - composer - 10. - if alert { 24. } else { 0. }).max(rect.top()),
        ),
    )
}
pub fn metrics(ctx: &egui::Context) -> serde_json::Value {
    let get = |key| ctx.data(|d| d.get_temp::<Rect>(egui::Id::new(key)));
    let pane = get("ai-pane-rect");
    let transcript = get("ai-transcript-rect");
    let composer = get("ai-composer-rect");
    let nav = get("ai-navigation-rect");
    let column = get("ai-reading-column");
    let controls = get("ai-composer-controls");
    let attachment = ctx
        .data(|d| d.get_temp::<bool>(egui::Id::new("ai-attachment-visible")))
        .unwrap_or(false);
    serde_json::json!({
        "progress_groups":ctx.data(|d|d.get_temp::<usize>(egui::Id::new("ai-progress-groups"))).unwrap_or(0),
        "attachment_preview_ready":attachment,
        "navigation_centered":pane.zip(nav).map(|(p,n)|(p.center().x-n.center().x).abs()<2.),
        "navigation_inside":pane.zip(nav).map(|(p,n)|p.expand(1.).contains_rect(n)),
        "navigation_hover_inside":ctx.data(|d|d.get_temp::<bool>(egui::Id::new("ai-nav-hover-inside"))),
        "navigation_pressed":ctx.data(|d|d.get_temp::<bool>(egui::Id::new("ai-nav-pressed"))),
        "pane_height":pane.map(|r|r.height()),
        "transcript_height":transcript.map(|r|r.height()),
        "transcript_width":transcript.map(|r|r.width()),
        "reading_column_width":column.map(|r|r.width()),
        "reading_column_inside":transcript.zip(column).map(|(t,c)|t.expand(1.).contains_rect(c)),
        "composer_matches_column":composer.zip(column).map(|(p,c)|(p.left()-c.left()).abs()<1. && (p.width()-c.width()).abs()<1.),
        "composer_controls_inside":composer.zip(controls).map(|(p,c)|p.contains_rect(c)),
        "visible_text_lines":transcript.map(|r|(r.height()/(text_size(ctx)*1.55)).floor()),
        "composer_height":composer.map(|r|r.height()),
        "transcript_inside":pane.zip(transcript).map(|(p,r)|p.expand(1.).contains_rect(r)),
        "composer_inside":pane.zip(composer).map(|(p,r)|p.expand(1.).contains_rect(r)),
        "transcript_above_composer":transcript.zip(composer).map(|(t,c)|t.bottom()<=c.top()),
        "message_text_points":text_size(ctx)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dragging_at_the_transcript_edge_scrolls_without_losing_the_original_selection() {
        let ctx = egui::Context::default();
        let text = (0..60)
            .map(|i| format!("Paragraph {i:02} to select across the conversation."))
            .collect::<Vec<_>>()
            .join("\n\n");
        let frame = |events| {
            ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(400., 200.))),
                    events,
                    focused: true,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE)
                        .show(ctx, |ui| {
                            transcript(
                                ui,
                                ui.available_rect_before_wrap(),
                                "edge-selection",
                                [("assistant", text.as_str())],
                                false,
                                crate::ai::Provider::Claude,
                            );
                        });
                },
            )
        };
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let initial = frame(vec![]);
        let start = initial
            .shapes
            .iter()
            .find_map(|s| {
                if let egui::Shape::Text(t) = &s.shape {
                    t.galley
                        .text()
                        .starts_with("Paragraph 00")
                        .then_some(t.pos + vec2(1., 8.))
                } else {
                    None
                }
            })
            .unwrap();
        let edge = pos2(240., 198.);
        let _ = frame(vec![]);
        let _ = frame(vec![egui::Event::PointerMoved(start), button(start, true)]);
        let _ = frame(vec![egui::Event::PointerMoved(edge)]);
        for _ in 0..55 {
            let _ = frame(vec![]);
        }
        let offset = ctx
            .data(|d| d.get_temp::<f32>(egui::Id::new("ai-scroll-offset")))
            .unwrap();
        assert!(offset > 200., "{offset}");
        let _ = frame(vec![button(edge, false)]);
        let out = frame(vec![egui::Event::Copy]);
        let copied = out
            .platform_output
            .commands
            .iter()
            .find_map(|c| {
                if let egui::OutputCommand::CopyText(t) = c {
                    Some(t)
                } else {
                    None
                }
            })
            .expect("No copy command");
        assert!(copied.contains("Paragraph 00"), "{copied}");
        assert!(copied.contains("Paragraph 05"), "{copied}");
    }
    #[test]
    fn narrow_chats_keep_all_their_width_and_wide_chats_get_a_bounded_sidebar() {
        for width in [340., 452., 520., 639., 640., 872., 1372.] {
            let r = Rect::from_min_size(pos2(14., 100.), vec2(width, 500.));
            let s = split(r, true);
            assert!(r.contains_rect(s.main));
            if width < DOCK_AT {
                assert_eq!(s.main, r);
                assert!(s.sidebar.is_none());
            } else {
                let side = s.sidebar.unwrap();
                assert!(r.contains_rect(side));
                assert!(s.main.width() >= 450.);
                assert_eq!(side.bottom(), s.main.bottom());
            }
        }
    }
    #[test]
    fn long_drafts_are_capped_and_reading_area_grows_with_the_window() {
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let empty = composer_height(ui, "", 600.);
                assert_eq!(empty, 66.5);
                assert_eq!(composer_height(ui, &"word ".repeat(5000), 400.), 126.5);
                for height in [300., 400., 500., 600.] {
                    let r = Rect::from_min_size(pos2(0., 0.), vec2(600., height));
                    let reading = reading_rect(r, empty, false);
                    assert_eq!(reading.height(), height - 76.5);
                    assert!(r.contains_rect(reading));
                }
                assert!(
                    reading_rect(
                        Rect::from_min_size(pos2(0., 0.), vec2(600., 500.)),
                        empty,
                        false
                    )
                    .height()
                        / (TEXT_SIZE * 1.55)
                        >= 18.
                );
            });
        });
    }
    fn panel() -> crate::ai::Panel {
        let mut p = crate::ai::Panel::new(
            std::env::temp_dir().join(format!("notch-ui-only-fixture-{}", std::process::id())),
        );
        p.page = crate::ai::Page::Chat;
        p.conversations[0].messages = vec![crate::ai::Message {
            role: "assistant",
            content: "A readable line of conversation. ".repeat(300),
        }];
        p.conversations[0].capabilities = vec![crate::ai::ModelOption {
            id: "fixture".into(),
            default: true,
            efforts: vec!["low".into(), "high".into()],
        }];
        p
    }
    fn frame(
        ctx: &egui::Context,
        panel: &mut crate::ai::Panel,
        prefs: &mut crate::ai::Preferences,
        size: egui::Vec2,
        events: Vec<egui::Event>,
        modifiers: egui::Modifiers,
    ) -> egui::FullOutput {
        ctx.run(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0., 0.), size)),
                events,
                modifiers,
                focused: true,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ctx, |ui| crate::ai_view::show(ui, panel, prefs, true));
            },
        )
    }
    #[test]
    fn actual_chat_uses_available_height_and_keeps_composer_inside_the_window() {
        for width in [452., 872., 1372.] {
            for height in [340., 480., 580.] {
                for font_size in [13, 15, 18] {
                    let ctx = egui::Context::default();
                    let mut panel = panel();
                    let mut prefs = crate::ai::Preferences::default();
                    prefs.chat_text_size = font_size;
                    let _ = frame(
                        &ctx,
                        &mut panel,
                        &mut prefs,
                        vec2(width, height),
                        vec![],
                        Default::default(),
                    );
                    let metrics = metrics(&ctx);
                    assert_eq!(metrics["message_text_points"], font_size as f64);
                    assert_eq!(metrics["transcript_inside"], true, "{metrics}");
                    assert_eq!(metrics["composer_inside"], true, "{metrics}");
                    assert_eq!(metrics["transcript_above_composer"], true);
                    assert_eq!(metrics["reading_column_inside"], true);
                    assert_eq!(metrics["composer_matches_column"], true);
                    assert_eq!(metrics["composer_controls_inside"], true);
                    assert!(
                        metrics["reading_column_width"].as_f64().unwrap() <= READING_WIDTH as f64
                    );
                    assert!(
                        metrics["transcript_height"].as_f64().unwrap() > height as f64 - 180.,
                        "{metrics}"
                    );
                    if width < DOCK_AT {
                        assert_eq!(metrics["transcript_width"].as_f64().unwrap(), width as f64);
                    }
                }
            }
        }
    }
    #[test]
    fn composer_enter_shortcuts_and_long_drafts_preserve_the_reading_area_without_sending() {
        let ctx = egui::Context::default();
        let mut panel = panel();
        let mut prefs = crate::ai::Preferences::default();
        panel.focus_draft = true;
        let size = vec2(872., 580.);
        let _ = frame(
            &ctx,
            &mut panel,
            &mut prefs,
            size,
            vec![],
            Default::default(),
        );
        let _ = frame(
            &ctx,
            &mut panel,
            &mut prefs,
            size,
            vec![egui::Event::Text("hello".into())],
            Default::default(),
        );
        let key = |modifiers| egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: Some(egui::Key::Enter),
            pressed: true,
            repeat: false,
            modifiers,
        };
        let _ = frame(
            &ctx,
            &mut panel,
            &mut prefs,
            size,
            vec![key(Default::default())],
            Default::default(),
        );
        assert_eq!(panel.conversations[0].draft, "hello");
        assert!(!panel.busy());
        let _ = frame(
            &ctx,
            &mut panel,
            &mut prefs,
            size,
            vec![key(egui::Modifiers::SHIFT)],
            egui::Modifiers::SHIFT,
        );
        assert!(panel.conversations[0].draft.contains('\n'));
        let _ = frame(
            &ctx,
            &mut panel,
            &mut prefs,
            size,
            vec![egui::Event::Paste("large paragraph ".repeat(300))],
            Default::default(),
        );
        let _ = frame(
            &ctx,
            &mut panel,
            &mut prefs,
            size,
            vec![],
            Default::default(),
        );
        let m = metrics(&ctx);
        assert_eq!(m["composer_height"], 126.5);
        assert!(m["transcript_height"].as_f64().unwrap() > 350., "{m}");
    }
    #[test]
    fn incoming_text_does_not_pull_a_reader_back_to_the_bottom() {
        let ctx = egui::Context::default();
        let mut panel = panel();
        let mut prefs = crate::ai::Preferences::default();
        let size = vec2(872., 580.);
        for _ in 0..3 {
            let _ = frame(
                &ctx,
                &mut panel,
                &mut prefs,
                size,
                vec![],
                Default::default(),
            );
        }
        let position = ctx
            .data(|d| d.get_temp::<Rect>(egui::Id::new("ai-transcript-rect")))
            .unwrap()
            .center();
        let original = ctx
            .data(|d| d.get_temp::<f32>(egui::Id::new("ai-scroll-offset")))
            .unwrap();
        assert!(original > 100.);
        let events = vec![
            egui::Event::PointerMoved(position),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0., 160.),
                modifiers: Default::default(),
            },
        ];
        let _ = frame(
            &ctx,
            &mut panel,
            &mut prefs,
            size,
            events,
            Default::default(),
        );
        for _ in 0..10 {
            let _ = frame(
                &ctx,
                &mut panel,
                &mut prefs,
                size,
                vec![],
                Default::default(),
            );
        }
        panel.conversations[0].messages[0]
            .content
            .push_str(&"New incoming text. ".repeat(300));
        let _ = frame(
            &ctx,
            &mut panel,
            &mut prefs,
            size,
            vec![],
            Default::default(),
        );
        let after = ctx
            .data(|d| d.get_temp::<f32>(egui::Id::new("ai-scroll-offset")))
            .unwrap();
        assert!(
            after < original - 40.,
            "Reader was pulled down: before={original}, after={after}"
        );
        let button = ctx
            .data(|d| d.get_temp::<Rect>(egui::Id::new("ai-jump-button")))
            .expect("No return-to-latest button")
            .center();
        let click = |pressed| egui::Event::PointerButton {
            pos: button,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let _ = frame(
            &ctx,
            &mut panel,
            &mut prefs,
            size,
            vec![egui::Event::PointerMoved(button), click(true)],
            Default::default(),
        );
        let _ = frame(
            &ctx,
            &mut panel,
            &mut prefs,
            size,
            vec![click(false)],
            Default::default(),
        );
        assert!(
            ctx.data(|d| d.get_temp::<bool>(egui::Id::new("ai-jump-latest")))
                .unwrap_or(false),
            "Jump button did not receive the click"
        );
        for _ in 0..3 {
            let _ = frame(
                &ctx,
                &mut panel,
                &mut prefs,
                size,
                vec![],
                Default::default(),
            );
        }
        assert!(
            ctx.data(|d| d.get_temp::<bool>(egui::Id::new("ai-scroll-at-bottom")))
                .unwrap(),
            "offset={:?}, max={:?}",
            ctx.data(|d| d.get_temp::<f32>(egui::Id::new("ai-scroll-offset"))),
            ctx.data(|d| d.get_temp::<f32>(egui::Id::new("ai-scroll-max")))
        );
        panel.conversations[0].messages[0]
            .content
            .push_str(&" Following the latest reply.".repeat(80));
        for _ in 0..3 {
            let _ = frame(
                &ctx,
                &mut panel,
                &mut prefs,
                size,
                vec![],
                Default::default(),
            );
        }
        assert!(
            ctx.data(|d| d.get_temp::<bool>(egui::Id::new("ai-scroll-at-bottom")))
                .unwrap()
        );
    }
}
