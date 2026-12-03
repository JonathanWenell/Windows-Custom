// Included in ui.rs so the compact variants share the same actions and state.
impl Notch {
    fn spatial_home_ui(&mut self, ui: &mut egui::Ui) {
        ui.add_space(5.0);
        let height = crate::home_board::height(&self.settings, ui.available_width());
        let (board, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        let slots = crate::home_board::slots(self.settings.home_layout, board.width());
        let order = self.settings.home_slots().to_vec();
        for (i, widget) in order.into_iter().enumerate() {
            if self.settings.home_hidden.contains(&widget) {
                continue;
            }
            let r = slots[i].translate(board.min.to_vec2());
            ui.scope_builder(
                egui::UiBuilder::new()
                    .id_salt(("home-slot", widget))
                    .max_rect(r),
                |ui| {
                    ui.set_clip_rect(r.intersect(ui.clip_rect()));
                    ui.painter().rect_filled(r, 10, SURFACE);
                    match widget {
                        HomeWidget::Media => self.spatial_media(ui, r),
                        HomeWidget::Quick => self.spatial_quick(ui, r),
                        HomeWidget::Clock => {
                            let time = clock::time(self.local_time.time(), &self.settings);
                            let bar = r.height() < 65.0;
                            let font = ((r.width() - 28.0) / (time.chars().count() as f32 * 0.58))
                                .clamp(14.0, 30.0);
                            crate::polish::time(
                                ui,
                                ui.id().with("time"),
                                pos2(r.left() + 14.0, r.center().y - if bar { 0.0 } else { 9.0 }),
                                Align::Min,
                                &time,
                                heading(font),
                                WHITE,
                                !self.settings.reduce_motion,
                                0,
                            );
                            if self.settings.clock_date {
                                paint_single_line(
                                    ui,
                                    Rect::from_min_size(
                                        pos2(
                                            r.left() + if bar { 190.0 } else { 14.0 },
                                            r.center().y + if bar { -10.0 } else { 13.0 },
                                        ),
                                        vec2(
                                            (r.width() - if bar { 204.0 } else { 28.0 }).max(0.0),
                                            20.0,
                                        ),
                                    ),
                                    &clock::date(self.local_time.date_naive()),
                                    body_font(11.0),
                                    MUTED,
                                );
                            }
                        }
                        HomeWidget::Capture => {
                            let image = self
                                .history
                                .images
                                .iter()
                                .max_by_key(|e| (e.time, e.id))
                                .cloned();
                            if let Some(entry) = image {
                                self.request_thumb(&entry);
                                if let Some(texture) = self.textures.get(&entry.id) {
                                    paint_image(ui, texture, r.shrink(8.0), 7.0, false);
                                }
                                let response =
                                    ui.interact(r, ui.id().with("capture"), Sense::click());
                                if response.clicked() {
                                    self.selected = Some(entry.id);
                                    self.tab = Tab::Images;
                                }
                                response.on_hover_text(entry.label);
                            } else {
                                if spatial_button(
                                    ui,
                                    Rect::from_center_size(r.center(), vec2(34.0, 34.0)),
                                    Icon::Camera,
                                    true,
                                    "Open saved images",
                                ) {
                                    self.tab = Tab::Images;
                                }
                            }
                        }
                        HomeWidget::Clipboard => {
                            let compact = r.height() < 65.0;
                            let icon =
                                Rect::from_min_size(r.min + vec2(10.0, 8.0), vec2(26.0, 26.0));
                            if spatial_button(
                                ui,
                                icon,
                                Icon::Clipboard,
                                true,
                                "Open clipboard history",
                            ) {
                                self.tab = Tab::Clipboard;
                            }
                            let rows = ((r.height() - 12.0) / 26.0).floor().max(1.0) as usize;
                            let entries: Vec<_> =
                                self.history.clipboard.iter().take(rows).cloned().collect();
                            for (n, entry) in entries.iter().enumerate() {
                                let row = Rect::from_min_size(
                                    r.min + vec2(43.0, 8.0 + n as f32 * 26.0),
                                    vec2(r.width() - 54.0, 24.0),
                                );
                                let response = ui.interact(
                                    row,
                                    ui.id().with(("copy", entry.id)),
                                    Sense::click(),
                                );
                                if response.hovered() {
                                    ui.painter()
                                        .rect_filled(row, 4, Color32::from_white_alpha(7));
                                }
                                paint_single_line(
                                    ui,
                                    row.shrink2(vec2(4.0, 0.0)),
                                    &entry.text.replace(['\n', '\r'], " "),
                                    body_font(if compact { 11.0 } else { 12.0 }),
                                    WHITE,
                                );
                                if response.clicked() {
                                    self.send(Command::Copy(entry.clone()));
                                }
                                response.on_hover_text("Copy");
                            }
                            if entries.is_empty() {
                                paint_single_line(
                                    ui,
                                    Rect::from_min_size(
                                        r.min + vec2(43.0, 9.0),
                                        vec2(r.width() - 54.0, 24.0),
                                    ),
                                    "Clipboard empty",
                                    body_font(11.0),
                                    MUTED,
                                );
                            }
                        }
                        HomeWidget::Timer => {
                            let text = crate::timer::display(self.active_timer().left);
                            let small = r.height() < 65.0;
                            let narrow = r.width() < 180.0;
                            let x = if small { 14.0 } else { 14.0 };
                            paint_single_line(
                                ui,
                                Rect::from_min_size(
                                    pos2(r.left() + x, r.center().y - 20.0),
                                    vec2(r.width() - x - if narrow { 14.0 } else { 45.0 }, 40.0),
                                ),
                                &text,
                                heading(
                                    ((r.width() - if narrow { 28.0 } else { 60.0 })
                                        / (text.len() as f32 * 0.58))
                                        .clamp(14.0, if small { 24.0 } else { 32.0 }),
                                ),
                                WHITE,
                            );
                            if spatial_button(
                                ui,
                                Rect::from_center_size(
                                    pos2(
                                        r.right() - 25.0,
                                        if narrow { r.top() + 24.0 } else { r.center().y },
                                    ),
                                    vec2(30.0, 30.0),
                                ),
                                Icon::Clock,
                                true,
                                "Open timer",
                            ) {
                                self.tab = Tab::Timer;
                            }
                        }
                        _ => self.spatial_extra(ui, r, widget),
                    }
                },
            );
        }
    }
    fn spatial_media(&mut self, ui: &mut egui::Ui, r: Rect) {
        let bar = r.height() < 126.0;
        let narrow = r.width() < 300.0;
        let tiny = r.width() < 180.0;
        let short_card = bar && r.height() >= 80.;
        let track = if short_card {
            Rect::from_min_size(
                pos2(r.left() + 12., r.bottom() - 34.),
                vec2((r.width() * 0.53 - 18.).max(4.), 28.),
            )
        } else if bar {
            Rect::from_min_max(
                pos2(r.left() + 58., r.bottom() - 13.),
                pos2((r.right() - 108.).max(r.left() + 62.), r.bottom()),
            )
        } else {
            Rect::from_min_size(
                pos2(
                    if narrow {
                        r.left() + 12.
                    } else {
                        r.left() + 100.
                    },
                    r.top()
                        + if tiny {
                            64.
                        } else if narrow {
                            56.
                        } else {
                            49.
                        },
                ),
                vec2(
                    (r.width() - if narrow { 24. } else { 114. }).max(4.),
                    if narrow { 18. } else { 26. },
                ),
            )
        };
        self.track_seek(ui, track);
        let times = track_times(
            self.scrub.value(&self.media, Instant::now()),
            self.media.duration,
        );
        let size = if tiny {
            26.0
        } else if bar {
            34.0
        } else if narrow {
            45.0
        } else {
            76.0
        };
        let art = Rect::from_min_size(
            r.min + vec2(12.0, 10.0_f32.min((r.height() - size) * 0.5)),
            vec2(size, size),
        );
        if let Some(texture) = self.artwork.as_ref() {
            paint_image(ui, texture, art, 7.0, true);
        } else {
            draw_icon(ui.painter(), art.shrink(10.0), Icon::Play, MUTED);
        }
        let start = art.right() + if tiny { 8.0 } else { 12.0 };
        let controls_y = if bar {
            r.top() + 28.0
        } else if tiny {
            r.top() + 106.0
        } else if narrow {
            r.top() + 93.0
        } else {
            r.top() + 107.0
        };
        let end = if bar {
            (r.right() - 106.0).max(start + 10.0)
        } else {
            r.right() - 12.0
        };
        paint_single_line(
            ui,
            Rect::from_min_max(pos2(start, r.top() + 10.0), pos2(end, r.top() + 30.0)),
            if self.media.title.is_empty() {
                "Nothing playing"
            } else {
                &self.media.title
            },
            heading(if narrow { 12.0 } else { 14.0 }),
            WHITE,
        );
        let inline_time = (bar || narrow).then(|| times.as_ref()).flatten();
        let time_width = inline_time.map_or(0.0, |t| {
            ui.painter()
                .layout_no_wrap(t.remaining.clone(), body_font(11.0), MUTED)
                .size()
                .x
                + 8.0
        });
        paint_single_line(
            ui,
            Rect::from_min_max(
                pos2(
                    if tiny { r.left() + 12. } else { start },
                    r.top() + if tiny { 39.0 } else { 31.0 },
                ),
                pos2(
                    (end - time_width).max(start),
                    r.top() + if tiny { 56.0 } else { 48.0 },
                ),
            ),
            &self.media.artist,
            body_font(11.0),
            MUTED,
        );
        if let Some(t) = inline_time {
            ui.painter().text(
                pos2(end, r.top() + if tiny { 47.5 } else { 39.5 }),
                Align2::RIGHT_CENTER,
                &t.remaining,
                body_font(11.0),
                MUTED,
            );
        }
        if !bar && !narrow {
            if let Some(t) = &times {
                let y = r.top() + 82.0;
                ui.painter().text(
                    pos2(start, y),
                    Align2::LEFT_CENTER,
                    &t.elapsed,
                    body_font(11.0),
                    MUTED,
                );
                ui.painter().text(
                    pos2(end, y),
                    Align2::RIGHT_CENTER,
                    &t.remaining,
                    body_font(11.0),
                    MUTED,
                );
            }
        }
        let center = if bar {
            r.right() - 55.0
        } else if narrow {
            r.center().x
        } else {
            (start + r.right() - 12.0) * 0.5
        };
        for (index, (icon, enabled, hint, action)) in [
            (
                Icon::Previous,
                self.media.previous,
                "Previous track",
                "previous",
            ),
            (
                if self.media.playing {
                    Icon::Pause
                } else {
                    Icon::Play
                },
                self.media.toggle,
                "Play or pause",
                "play",
            ),
            (Icon::Next, self.media.next, "Next track", "next"),
        ]
        .into_iter()
        .enumerate()
        {
            let button = Rect::from_center_size(
                pos2(center + (index as f32 - 1.0) * 32.0, controls_y),
                vec2(29.0, 29.0),
            );
            if index == 1 {
                ui.painter()
                    .circle_filled(button.center(), 14.0, Color32::from_gray(36));
            }
            if spatial_button(ui, button, icon, enabled, hint) {
                self.media_command(MediaCommand::Action(action, 0.0));
            }
        }
        if r.height() >= 80.0 {
            let source = self.media.source_id.clone();
            let enabled = self
                .audio
                .as_ref()
                .is_some_and(|a| a.source_id == source && a.controllable());
            let confirmed = self.audio.as_ref().map_or(0.0, |a| a.volume);
            let mut value = self.volume_edit.value(&source, confirmed);
            let volume = Rect::from_min_size(
                pos2(
                    r.left()
                        + if short_card {
                            r.width() * 0.53 + 6.
                        } else {
                            14.
                        },
                    r.bottom() - 34.0,
                ),
                vec2(
                    if short_card {
                        r.width() * 0.47 - 20.
                    } else {
                        r.width() - 28.
                    },
                    28.0,
                ),
            );
            ui.scope_builder(egui::UiBuilder::new().max_rect(volume), |ui| {
                ui.horizontal(|ui| {
                    if !tiny && !short_card {
                        draw_icon(
                            ui.painter(),
                            Rect::from_center_size(
                                pos2(volume.left() + 7.0, volume.center().y),
                                vec2(14.0, 14.0),
                            ),
                            Icon::Volume,
                            if enabled {
                                MUTED
                            } else {
                                Color32::from_gray(65)
                            },
                        );
                        ui.add_space(22.0);
                    }
                    let response = volume_slider(ui, &mut value, enabled);
                    if response.changed() && self.preview.is_none() {
                        self.volume_error.clear();
                        let request = self.volume_edit.begin(&source, value, Instant::now());
                        self.media_command(MediaCommand::Volume(source.clone(), value, request));
                    }
                    response.on_hover_text(if self.volume_error.is_empty() {
                        self.audio.as_ref().map_or("No playing app", AppAudio::hint)
                    } else {
                        &self.volume_error
                    });
                    if !tiny && !short_card {
                        ui.label(
                            RichText::new(if enabled {
                                format!("{}%", (value * 100.0).round())
                            } else {
                                "—".into()
                            })
                            .size(10.0)
                            .color(MUTED),
                        );
                    }
                });
            });
        }
    }
    fn spatial_quick(&mut self, ui: &mut egui::Ui, r: Rect) {
        let columns = if r.height() < 65.0 {
            6
        } else if r.width() < 160.0 {
            2
        } else {
            3
        };
        for (i, (icon, label)) in [
            (Icon::Camera, "Capture screen"),
            (Icon::Shelf, "Snip"),
            (Icon::Coffee, "Keep awake"),
            (Icon::Mic, "Toggle microphone"),
            (Icon::Lock, "Lock Windows"),
            (Icon::Moon, "Lock and turn screen off"),
        ]
        .into_iter()
        .enumerate()
        {
            let rows = 6_usize.div_ceil(columns);
            let cell = vec2(r.width() / columns as f32, r.height() / rows as f32);
            let button = Rect::from_center_size(
                r.min + vec2((i % columns) as f32 + 0.5, (i / columns) as f32 + 0.5) * cell,
                vec2(34.0, 32.0),
            );
            if i == 2 && self.awake_on {
                ui.painter()
                    .rect_filled(button, 7, Color32::from_rgb(25, 39, 34));
            }
            let now = self.started.elapsed().as_secs_f64();
            let enabled = match i {
                1 => self.settings.capture_images,
                2 => !self.awake_pending && !self.sleep.pending(),
                3 => self.mic_muted.is_some() && !self.mic_pending,
                4 => self.lock.available(now),
                5 => self.sleep.available(now),
                _ => true,
            };
            if spatial_button(ui, button, icon, enabled, label) {
                match i {
                    0 => self.request_capture(false),
                    1 => self.request_capture(true),
                    2 => self.request_keep_awake(ui.ctx()),
                    3 => {
                        if self.preview.is_none() {
                            self.mic_pending = self
                                .workers
                                .media
                                .send(MediaCommand::Microphone(self.mic_muted != Some(true)))
                                .is_ok();
                        }
                    }
                    4 => {
                        if self.lock.request(now, self.preview.is_some()) {
                            self.send(Command::Lock);
                        }
                    }
                    _ => self.request_sleep(ui.ctx()),
                }
            }
        }
    }
}
fn spatial_button(ui: &mut egui::Ui, r: Rect, icon: Icon, enabled: bool, hint: &str) -> bool {
    let response = ui.interact(
        r,
        ui.id().with(hint),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let hover = crate::polish::hover(ui, &response, enabled);
    if hover > 0.0 {
        ui.painter()
            .rect_filled(r, 7, Color32::from_white_alpha((hover * 14.0) as u8));
    }
    draw_icon(
        ui.painter(),
        Rect::from_center_size(r.center(), vec2(17.0, 17.0)),
        icon,
        if enabled {
            WHITE
        } else {
            Color32::from_gray(65)
        },
    );
    crate::polish::focus(ui, &response, 7.0);
    let clicked = response.clicked();
    response.on_hover_text(hint);
    clicked
}
