impl Notch {
    fn track_seek(&mut self, ui: &mut egui::Ui, r: Rect) {
        use crate::waveform::{BINS, eligible};
        let now = Instant::now();
        self.waveform.select(&self.media);
        self.waveform_loader
            .select(&crate::seek::Track::of(&self.media));
        if let Some((track, result)) = self.waveform_loader.poll() {
            match result {
                Ok(None) => self.waveform.loading = false,
                Ok(Some(peaks)) => self.waveform.load(&track, Ok(peaks)),
                Err(error) => self.waveform.load(&track, Err(error)),
            }
        }
        let valid = self.media.duration.is_finite() && self.media.duration > 0.;
        let enabled = valid && self.media.seek;
        let mut response = ui.interact(
            r,
            ui.id().with("track-seek"),
            if enabled {
                Sense::click_and_drag()
            } else {
                Sense::hover()
            },
        );
        if self.seek_preview.is_some() {
            ui.ctx()
                .data_mut(|d| d.insert_temp(egui::Id::new("seek-test-rect"), r));
        }
        if enabled {
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.scrub.cancel_drag();
            }
            response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
            if response.drag_started()
                || (response.is_pointer_button_down_on() && !response.dragged())
            {
                self.scrub.begin(&self.media, now);
                response.request_focus();
            }
            if response.is_pointer_button_down_on()
                || response.dragged()
                || response.clicked()
                || response.drag_stopped()
            {
                if let Some(at) = response
                    .interact_pointer_pos()
                    .or_else(|| ui.input(|i| i.pointer.latest_pos()))
                {
                    // A plain click may not have had a preceding press frame.
                    if response.clicked() {
                        self.scrub.begin(&self.media, now);
                    }
                    self.scrub.drag(
                        ((at.x - r.left()) / r.width()).clamp(0., 1.) as f64 * self.media.duration,
                        self.media.duration,
                    );
                }
            }
            if response.clicked() || response.drag_stopped() {
                if let Some(position) = self.scrub.take_drag() {
                    self.media_command(MediaCommand::Action("seek", position));
                }
            }
            if response.has_focus() {
                let current = self.scrub.value(&self.media, now);
                let destination = ui.input(|i| {
                    let step = if i.modifiers.shift { 30. } else { 5. };
                    if i.key_pressed(egui::Key::ArrowRight) {
                        Some(current + step)
                    } else if i.key_pressed(egui::Key::ArrowLeft) {
                        Some(current - step)
                    } else if i.key_pressed(egui::Key::Home) {
                        Some(0.)
                    } else if i.key_pressed(egui::Key::End) {
                        Some(self.media.duration)
                    } else {
                        None
                    }
                });
                if let Some(position) = destination {
                    self.media_command(MediaCommand::Action(
                        "seek",
                        position.clamp(0., self.media.duration),
                    ));
                }
            }
        }
        let position = self.scrub.value(&self.media, now);
        response.widget_info(|| egui::WidgetInfo::slider(enabled, position, "Track position"));
        let fraction = track_times(position, self.media.duration).map_or(0., |t| t.fraction);
        let x = r.left() + fraction * r.width();
        let active = enabled
            && (response.hovered()
                || response.dragged()
                || response.is_pointer_button_down_on()
                || response.has_focus());
        let visibility = ui.ctx().animate_bool_with_time(
            response.id.with("hover"),
            active,
            if self.settings.reduce_motion {
                0.
            } else {
                0.12
            },
        );
        let visual_wave = eligible(self.media.duration)
            && self.waveform.peaks.iter().any(Option::is_some)
            && r.height() >= 14.;
        if visual_wave {
            let count = ((r.width() / 4.).floor() as usize).clamp(1, BINS);
            for bar in 0..count {
                let center = r.left() + (bar as f32 + 0.5) * r.width() / count as f32;
                let level = self.waveform.level(
                    bar * BINS / count,
                    ((bar + 1) * BINS / count).max(bar * BINS / count + 1),
                );
                let height =
                    level.map_or(1.5, |peak| 1.5 + peak.sqrt() * (r.height() - 6.).max(0.));
                let color = match (level.is_some(), center <= x) {
                    (false, _) => Color32::from_gray(43),
                    (true, true) => WHITE,
                    (true, false) => Color32::from_gray(95),
                };
                ui.painter().rect_filled(
                    Rect::from_center_size(pos2(center, r.center().y), vec2(2., height)),
                    1,
                    color,
                );
            }
        } else {
            let height = 2. + visibility * 2.;
            let rail = Rect::from_center_size(r.center(), vec2(r.width(), height));
            ui.painter().rect_filled(rail, 2, Color32::from_gray(48));
            if valid {
                ui.painter().rect_filled(
                    Rect::from_min_max(rail.min, pos2(x, rail.bottom())),
                    2,
                    WHITE,
                );
            }
        }
        if enabled && visibility > 0.01 {
            ui.painter()
                .circle_filled(pos2(x, r.center().y), 2.5 + visibility * 1.5, WHITE);
        }
        if enabled {
            crate::polish::focus(ui, &response, 4.);
            if response.hovered() || response.dragged() {
                let preview = response
                    .hover_pos()
                    .or_else(|| response.interact_pointer_pos())
                    .map(|p| {
                        ((p.x - r.left()) / r.width()).clamp(0., 1.) as f64 * self.media.duration
                    })
                    .unwrap_or(position);
                // Tooltip floats over content; it never grows the notch.
                response.clone().on_hover_text_at_pointer(time(preview));
            }
        }
        response.context_menu(|ui| {
            if eligible(self.media.duration) {
                ui.label(if self.waveform.complete {
                    "Local audio waveform"
                } else {
                    "Waveform builds as this app plays"
                });
                if ui
                    .add_enabled(
                        !self.waveform.loading,
                        egui::Button::new(if self.waveform.loading {
                            "Analyzing…"
                        } else {
                            "Load full waveform from audio file…"
                        }),
                    )
                    .clicked()
                {
                    self.waveform.error.clear();
                    self.waveform.loading = true;
                    if self.preview.is_none() {
                        self.waveform_loader.start(
                            crate::seek::Track::of(&self.media),
                            self.media.duration,
                            self.ui_ctx.clone(),
                        );
                    }
                    ui.close();
                }
                if !self.waveform.error.is_empty() {
                    ui.label(&self.waveform.error);
                }
            } else {
                ui.label("Waveforms are available for tracks up to 8 minutes.");
            }
            ui.label("Seek: ← / → 5 sec · Shift 30 sec");
        });
        if self.media.playing && self.preview.is_none() && valid {
            ui.ctx()
                .request_repaint_after(Duration::from_millis(if self.settings.reduce_motion {
                    250
                } else {
                    33
                }));
        }
    }
}

struct SeekPreview {
    frame: usize,
    rect: Rect,
    commands: Vec<f64>,
    failures: Vec<String>,
}
impl Default for SeekPreview {
    fn default() -> Self {
        Self {
            frame: 0,
            rect: Rect::NOTHING,
            commands: Vec::new(),
            failures: Vec::new(),
        }
    }
}
impl Notch {
    fn seek_preview_input(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        let mut test = self.seek_preview.take().unwrap();
        raw.events.clear();
        raw.focused = true;
        raw.time = Some(test.frame as f64 / 60.);
        raw.predicted_dt = 1. / 60.;
        let button = |at, pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        if test.frame == 20 {
            test.rect = ctx
                .data(|d| d.get_temp::<Rect>(egui::Id::new("seek-test-rect")))
                .unwrap_or(Rect::NOTHING);
            if !test.rect.is_positive() {
                test.failures.push("No timeline hit area".into());
            }
        }
        let at = |fraction: f32| {
            pos2(
                test.rect.left() + test.rect.width() * fraction,
                test.rect.center().y,
            )
        };
        if test.frame == 20 {
            raw.events
                .extend([egui::Event::PointerMoved(at(0.2)), button(at(0.2), true)]);
        }
        if (21..=30).contains(&test.frame) {
            if test.frame >= 22 {
                let expected = (0.2 + (test.frame - 21) as f64 * 0.06) * self.media.duration;
                if (self.scrub.value(&self.media, Instant::now()) - expected).abs() > 0.25 {
                    test.failures
                        .push(format!("Drag lagged at frame {}", test.frame));
                }
            }
            if !test.commands.is_empty() {
                test.failures
                    .push("A native seek was sent before release".into());
            }
            raw.events.push(egui::Event::PointerMoved(at(
                0.2 + (test.frame - 20) as f32 * 0.06
            )));
        }
        if test.frame == 31 {
            raw.events.push(button(at(0.8), false));
        }
        if test.frame == 33 {
            if test.commands.len() != 1
                || (test.commands[0] - self.media.duration * 0.8).abs() > 0.1
            {
                test.failures
                    .push("Release did not send one final seek".into());
            }
            // The late native acknowledgement is synthetic; it never touches a real player.
            self.scrub.finish(1, false);
        }
        if test.frame == 35 {
            raw.events
                .extend([egui::Event::PointerMoved(at(0.3)), button(at(0.3), true)]);
        }
        if test.frame == 36 {
            raw.events.push(egui::Event::PointerMoved(at(0.6)));
        }
        if test.frame == 37 {
            self.media.title = "New track".into();
            self.media.position = 0.;
            self.scrub.observe(&self.media, Instant::now());
        }
        if test.frame == 38 {
            raw.events.push(button(at(0.6), false));
        }
        if test.frame == 40 {
            if test.commands.len() != 1 {
                test.failures
                    .push("Track change committed an old drag".into());
            }
            self.media.seek = false;
        }
        if test.frame == 42 {
            raw.events
                .extend([egui::Event::PointerMoved(at(0.4)), button(at(0.4), true)]);
        }
        if test.frame == 43 {
            raw.events.push(egui::Event::PointerMoved(at(0.9)));
        }
        if test.frame == 44 {
            raw.events.push(button(at(0.9), false));
        }
        if test.frame == 47 {
            if test.commands.len() != 1 {
                test.failures
                    .push("Disabled timeline sent a command".into());
            }
            if let Some(directory) = &self.preview {
                let _ = std::fs::create_dir_all(directory);
                let report = serde_json::json!({"passed":test.failures.is_empty(),"failures":test.failures,"native_seek_requests":test.commands,"drag_frames":10,"hit_height":test.rect.height(),"real_media_used":false});
                let _ = std::fs::write(
                    directory.join("seek-test.json"),
                    serde_json::to_vec_pretty(&report).unwrap(),
                );
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        test.frame += 1;
        self.seek_preview = Some(test);
        ctx.request_repaint();
    }
}
