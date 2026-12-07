impl Notch {
    fn spatial_extra(&mut self, ui: &mut egui::Ui, r: Rect, widget: HomeWidget) {
        match widget {
            HomeWidget::Transfers => {
                let record=self.transfers.glance().or_else(||self.transfers.records.first());
                let title=record.map(|r|r.name.as_str()).unwrap_or("Transfers");
                paint_single_line(ui,Rect::from_min_size(r.min+vec2(12.,10.),vec2((r.width()-24.).max(1.),24.)),title,heading(13.),WHITE);
                if r.height()>65. {let detail=record.map(|r|r.detail()).unwrap_or_else(||"Downloads and file copies".into());paint_single_line(ui,Rect::from_min_size(r.min+vec2(12.,36.),vec2((r.width()-24.).max(1.),24.)),&detail,body_font(12.),MUTED);}
                if let Some(record)=record.filter(|r|r.active()) {let bar=Rect::from_min_size(r.left_bottom()+vec2(12.,-12.),vec2((r.width()-24.).max(1.),2.));ui.painter().rect_filled(bar,1,Color32::from_gray(45));if let Some(f)=record.fraction(){ui.painter().rect_filled(Rect::from_min_size(bar.min,vec2(bar.width()*f,2.)),1,GREEN);}}
                if ui.interact(r,ui.id().with("open-transfers"),Sense::click()).on_hover_text("Open transfers").clicked(){self.show(Tab::Transfers,ui.ctx());}
            }
            HomeWidget::Calendar => {
                let now=chrono::Utc::now().timestamp();let event=self.calendar.next_meeting(now).cloned();
                let title=event.as_ref().map(|e|e.title.as_str()).unwrap_or("Calendar");
                let inline=r.height()<65.;let has_join=event.as_ref().is_some_and(|e|e.join.is_some());
                let title_width=if inline{((r.width()-if has_join{112.}else{24.})*0.58).max(1.)}else{(r.width()-24.).max(1.)};
                let title_rect=Rect::from_min_size(pos2(r.left()+12.,if inline{r.center().y-12.}else{r.top()+8.}),vec2(title_width,24.));
                paint_single_line(ui,title_rect,title,heading(13.),WHITE);
                let detail=event.as_ref().map(|e|crate::calendar::countdown(e,now)).unwrap_or_else(||if self.calendar.view.sources.is_empty(){"Add a calendar".into()}else{"No upcoming meetings".into()});
                if r.height()>65. {paint_single_line(ui,Rect::from_min_size(r.min+vec2(12.,36.),vec2((r.width()-24.).max(1.),24.)),&detail,body_font(12.),MUTED);}
                else {paint_single_line(ui,Rect::from_min_max(pos2(title_rect.right()+12.,title_rect.top()),pos2((r.right()-if has_join{96.}else{12.}).max(title_rect.right()+12.),title_rect.bottom())),&detail,body_font(12.),MUTED);}
                let open=ui.interact(r,ui.id().with("open-calendar"),Sense::click()).on_hover_text("Open calendar").clicked();let mut joined=false;
                if let Some(event)=event {ui.ctx().request_repaint_after(Duration::from_secs(1));if let Some(link)=event.join {
                    let join_rect=if inline{Rect::from_center_size(pos2(r.right()-43.,r.center().y),vec2(66.,28.))}else{Rect::from_min_size(r.right_bottom()-vec2(76.,36.),vec2(66.,28.))};
                    let mut controls=crate::ai_chat_ui::child(ui,join_rect,"home-join");
                    if controls.button("Join").clicked(){joined=true;if self.preview.is_none(){ui.ctx().open_url(egui::OpenUrl::new_tab(link));}}
                }}
                if open&&!joined{self.show(Tab::Calendar,ui.ctx());}
            }
            HomeWidget::Notes => {
                let note=self.notes.glance();
                let title=note.map(|n|if n.title.is_empty(){"Untitled note"}else{n.title.as_str()}).unwrap_or("Quick Notes");
                paint_single_line(ui,Rect::from_min_size(r.min+vec2(12.,10.),vec2(r.width()-24.,24.)),title,heading(13.),WHITE);
                if r.height()>75. {let text=note.map(|n|n.text.lines().find(|l|!l.trim().is_empty()).map(str::to_owned).unwrap_or_else(||if n.items.is_empty(){"Write a note".into()}else{format!("{} of {} done",n.items.iter().filter(|i|i.done).count(),n.items.len())})).unwrap_or_else(||"A space for your next thought".into());paint_single_line(ui,Rect::from_min_size(r.min+vec2(12.,36.),vec2(r.width()-24.,24.)),&text,body_font(12.),MUTED);}
                if ui.interact(r,ui.id().with("open-notes"),Sense::click()).on_hover_text("Open Quick Notes").clicked(){self.notes.open_glance();self.show(Tab::Notes,ui.ctx());}
            }
            HomeWidget::Ai => {
                let provider = self.settings.ai.provider;
                let index = provider.index();
                if self.preview.is_none()
                    && !self.ai.busy()
                    && !self.ai.checked[index]
                    && (provider != crate::ai::Provider::OpenRouter || self.ai.key_saved)
                {
                    self.ai.refresh(&self.settings.ai, ui.ctx().clone());
                }
                let account = &self.ai.conversations[index].account;
                let title = provider.label().to_owned();
                let ready = account.ready == Some(true);
                paint_single_line(
                    ui,
                    Rect::from_min_size(
                        r.min + vec2(13., 10.),
                        vec2(
                            if r.height() < 70. {
                                (r.width() - 124.).max(20.)
                            } else {
                                r.width() - 26.
                            },
                            22.,
                        ),
                    ),
                    &title,
                    heading(13.),
                    WHITE,
                );
                if r.height() >= 70. {
                    ui.painter().circle_filled(
                        r.right_top() + vec2(-16., 18.),
                        2.5,
                        if ready { GREEN } else { MUTED },
                    );
                }
                let detail = account
                    .limits
                    .first()
                    .and_then(|l| l.used.map(|p| format!("{} · {p:.0}% used", l.label)))
                    .unwrap_or_else(|| {
                        if self.ai.busy() {
                            "Connecting…".into()
                        } else if ready {
                            "Connected".into()
                        } else {
                            "Connect your account".into()
                        }
                    });
                if r.height() >= 100. {
                    paint_single_line(
                        ui,
                        Rect::from_min_size(r.min + vec2(13., 34.), vec2(r.width() - 26., 20.)),
                        &detail,
                        body_font(11.),
                        MUTED,
                    );
                }
                let button_y = if r.height() < 70. {
                    r.center().y
                } else {
                    r.bottom() - 23.
                };
                let right = r.right() - 10.;
                for (n, (label, page)) in [
                    ("Chat", crate::ai::Page::Chat),
                    ("Usage", crate::ai::Page::Usage),
                ]
                .into_iter()
                .enumerate()
                {
                    let w = if r.height() < 70. {
                        48.
                    } else if r.width() < 160. {
                        (r.width() - 28.) * 0.5
                    } else {
                        66.
                    };
                    let b = Rect::from_center_size(
                        pos2(right - w * 0.5 - (1 - n) as f32 * (w + 4.), button_y),
                        vec2(w, 27.),
                    );
                    let response = ui.interact(b, ui.id().with(label), Sense::click());
                    ui.painter().rect_filled(
                        b,
                        7,
                        Color32::from_gray(if response.hovered() { 40 } else { 29 }),
                    );
                    paint_single_line(ui, b.shrink2(vec2(5., 0.)), label, body_font(11.), WHITE);
                    if response.clicked() {
                        self.ai.page = page;
                        self.show(Tab::Ai, ui.ctx());
                    }
                }
            }
            HomeWidget::Files => {
                if spatial_button(
                    ui,
                    Rect::from_min_size(r.min + vec2(9., 8.), vec2(26., 26.)),
                    Icon::Shelf,
                    true,
                    "Open file shelf",
                ) {
                    self.tab = Tab::Files;
                }
                let entries: Vec<_> = self
                    .history
                    .shelf
                    .iter()
                    .take(((r.height() - 12.) / 25.).max(1.) as usize)
                    .cloned()
                    .collect();
                for (n, entry) in entries.iter().enumerate() {
                    let row = Rect::from_min_size(
                        r.min + vec2(42., 8. + n as f32 * 25.),
                        vec2(r.width() - 52., 24.),
                    );
                    paint_single_line(ui, row, &entry.label, body_font(12.), WHITE);
                    let response =
                        ui.interact(row, ui.id().with(entry.id), Sense::click_and_drag());
                    if response.clicked() {
                        self.send(Command::Open(entry.clone()));
                    }
                    if response.drag_started() {
                        self.pending_drag = Some(entry.clone());
                    }
                    response.on_hover_text(entry.path.display().to_string());
                }
                if entries.is_empty() {
                    paint_single_line(
                        ui,
                        Rect::from_min_size(r.min + vec2(42., 9.), vec2(r.width() - 54., 22.)),
                        "File shelf",
                        body_font(12.),
                        MUTED,
                    );
                }
            }
            HomeWidget::Search => {
                let center = r.center();
                draw_icon(
                    ui.painter(),
                    Rect::from_center_size(pos2(r.left() + 24., center.y), vec2(18., 18.)),
                    Icon::Search,
                    MUTED,
                );
                paint_single_line(
                    ui,
                    Rect::from_min_size(
                        pos2(r.left() + 43., center.y - 13.),
                        vec2(r.width() - 56., 26.),
                    ),
                    "Search apps and files",
                    body_font(13.),
                    WHITE,
                );
                let response = ui.interact(r, ui.id().with("open-search"), Sense::click());
                if response.clicked() {
                    self.show(Tab::Search, ui.ctx());
                }
                response.on_hover_text("Search · Ctrl+Alt+Space");
            }
            HomeWidget::Battery => {
                let text = self
                    .battery
                    .percent
                    .map(|p| format!("{p}%"))
                    .unwrap_or("AC".into());
                paint_single_line(
                    ui,
                    Rect::from_min_size(
                        pos2(
                            r.left() + 14.,
                            r.center().y - if r.height() < 70. { 17. } else { 24. },
                        ),
                        vec2(r.width() - 28., 34.),
                    ),
                    &text,
                    heading(27.),
                    WHITE,
                );
                if r.height() >= 70. {
                    paint_single_line(
                        ui,
                        Rect::from_min_size(
                            pos2(r.left() + 14., r.center().y + 13.),
                            vec2(r.width() - 28., 20.),
                        ),
                        if self.battery.charging {
                            "Charging"
                        } else if self.battery.percent.is_some() {
                            "Battery"
                        } else {
                            "External power"
                        },
                        body_font(11.),
                        MUTED,
                    );
                }
            }
            _ => {}
        }
    }
}
