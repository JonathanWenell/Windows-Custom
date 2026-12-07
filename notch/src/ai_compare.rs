//! Independent, explicitly requested comparisons never mutate the active chat.
use crate::ai::*;
use egui::{Color32, RichText, vec2};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Instant,
};
struct Work {
    rx: mpsc::Receiver<Event>,
    cancel: Arc<AtomicBool>,
    started: Instant,
}
#[derive(Default)]
pub struct Reply {
    pub text: String,
    pub error: String,
    pub prefs: Preferences,
    pub usage: Usage,
    pub finished: bool,
    work: Option<Work>,
}
impl Reply {
    pub fn label(&self) -> String {
        format!(
            "{} · {}",
            self.prefs.provider.label(),
            if self.prefs.model().is_empty() {
                "Default model"
            } else {
                self.prefs.model()
            }
        )
    }
}
#[derive(Default)]
pub struct Comparison {
    pub open: bool,
    pub configure: bool,
    pub options: [Preferences; 2],
    pub context: Vec<Message>,
    pub replies: [Reply; 2],
    pub selected: usize,
    pub error: String,
}
impl Comparison {
    pub fn prepare(
        &mut self,
        prefs: &Preferences,
        messages: Vec<Message>,
        sessions: &[Conversation; 4],
    ) {
        if self.busy() {
            self.open = true;
            return;
        }
        self.open = true;
        self.configure = true;
        self.context = messages;
        self.error.clear();
        self.options = [prefs.clone(), prefs.clone()];
        if let Some(model) = sessions[prefs.provider.index()]
            .models
            .iter()
            .find(|m| m.as_str() != prefs.model() && m.as_str() != "default")
        {
            self.options[1].set_model(model.clone());
        }
        self.replies = std::array::from_fn(|i| Reply {
            prefs: self.options[i].clone(),
            ..Default::default()
        });
        self.selected = 0;
    }
    pub fn busy(&self) -> bool {
        self.replies.iter().any(|r| r.work.is_some())
    }
    pub fn cancel(&self) {
        for r in &self.replies {
            if let Some(w) = &r.work {
                w.cancel.store(true, Ordering::Relaxed);
            }
        }
    }
    pub fn start(&mut self, root: std::path::PathBuf, ctx: egui::Context) {
        if self.busy() {
            return;
        }
        if self.context.last().is_none_or(|m| m.role != "user") {
            self.error = "Choose a user message to compare.".into();
            return;
        }
        if self.options[0].provider == self.options[1].provider
            && self.options[0].model() == self.options[1].model()
        {
            self.error = "Choose two different models or providers.".into();
            return;
        }
        for prefs in &mut self.options {
            prefs.normalize();
        }
        if self
            .options
            .iter()
            .any(|p| p.provider == Provider::Local && p.model().trim().is_empty())
        {
            self.error = "Choose a model for each local connection.".into();
            return;
        }
        let context = crate::ai::bounded_history(&self.context);
        self.replies = std::array::from_fn(|i| Reply {
            prefs: self.options[i].clone(),
            ..Default::default()
        });
        self.error.clear();
        self.configure = false;
        for reply in &mut self.replies {
            let (tx, rx) = mpsc::channel();
            let cancel = Arc::new(AtomicBool::new(false));
            reply.work = Some(Work {
                rx,
                cancel: cancel.clone(),
                started: Instant::now(),
            });
            let sink = Sink {
                tx,
                ctx: ctx.clone(),
                cancel,
            };
            let prefs = reply.prefs.clone();
            let root = root.clone();
            let messages = context.clone();
            std::thread::spawn(move || {
                let result = match prefs.provider {
                    Provider::Codex | Provider::Claude => {
                        crate::ai_cli::chat(&prefs, &root, &messages, &sink)
                    }
                    _ => crate::ai_http::chat(&prefs, &root, &messages, &sink),
                };
                sink.send(Event::Finished(result));
            });
        }
    }
    pub fn poll(&mut self) -> Vec<(Provider, String, Usage)> {
        let mut usage = vec![];
        for reply in &mut self.replies {
            let mut done = false;
            if let Some(work) = &reply.work {
                for _ in 0..256 {
                    match work.rx.try_recv() {
                        Ok(Event::Delta(text)) => {
                            if reply.text.len() + text.len() <= 256 * 1024 {
                                reply.text.push_str(&text)
                            } else {
                                work.cancel.store(true, Ordering::Relaxed);
                                reply.error = "Reply reached the size limit.".into();
                            }
                        }
                        Ok(Event::Replace(text)) => {
                            reply.text = text.chars().take(128 * 1024).collect()
                        }
                        Ok(Event::Usage(u)) => {
                            reply.usage.input = reply.usage.input.saturating_add(u.input);
                            reply.usage.output = reply.usage.output.saturating_add(u.output);
                            reply.usage.cached = reply.usage.cached.saturating_add(u.cached);
                            if let Some(c) = u.cost {
                                reply.usage.cost = Some(reply.usage.cost.unwrap_or(0.) + c);
                            }
                            usage.push((reply.prefs.provider, reply.prefs.model().to_owned(), u));
                        }
                        Ok(Event::Finished(result)) => {
                            if let Err(e) = result {
                                reply.error = e;
                            }
                            if work.cancel.load(Ordering::Relaxed) {
                                reply.error = "Stopped. Partial reply kept.".into();
                            }
                            done = true;
                            break;
                        }
                        Ok(_) => {}
                        Err(mpsc::TryRecvError::Empty) => break,
                        Err(mpsc::TryRecvError::Disconnected) => {
                            reply.error = "Provider connection ended.".into();
                            done = true;
                            break;
                        }
                    }
                }
                if work.started.elapsed().as_secs() > 300 {
                    work.cancel.store(true, Ordering::Relaxed);
                }
            }
            if done {
                reply.work = None;
                reply.finished = true;
            }
        }
        usage
    }
    pub fn archives(&self) -> Vec<crate::ai_archive::ArchivedChat> {
        let now = chrono::Utc::now();
        let id = now.timestamp_micros().max(0) as u64;
        self.replies
            .iter()
            .enumerate()
            .filter(|(_, r)| r.finished && !r.text.is_empty())
            .map(|(i, r)| {
                let mut messages = self.context.clone();
                messages.push(Message {
                    role: "assistant",
                    content: r.text.clone(),
                });
                crate::ai_archive::ArchivedChat {
                    id: id + i as u64,
                    provider: r.prefs.provider,
                    title: format!(
                        "{} · {}",
                        r.label(),
                        crate::ai_titles::current(&self.context)
                    )
                    .chars()
                    .take(120)
                    .collect(),
                    model: r.prefs.model().into(),
                    effort: r.prefs.effort().into(),
                    created: now.timestamp(),
                    messages: messages
                        .iter()
                        .map(|m| crate::ai_archive::SavedMessage {
                            role: m.role.into(),
                            content: m.content.clone(),
                        })
                        .collect(),
                    draft: String::new(),
                    usage: r.usage.clone(),
                }
            })
            .collect()
    }
}
impl Drop for Comparison {
    fn drop(&mut self) {
        self.cancel();
    }
}
pub fn show(ui: &mut egui::Ui, panel: &mut Panel, preview: bool) {
    if panel.tools.compare.configure && ui.available_height() < 360. {
        egui::ScrollArea::vertical()
            .id_salt("compare-short-config")
            .max_height(ui.available_height().max(0.))
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                let (r, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 440.), egui::Sense::hover());
                let mut child = crate::ai_chat_ui::child(ui, r, "compare-short-body");
                show(&mut child, panel, preview);
            });
        return;
    }
    let can_start = !panel.busy() && !panel.archive_busy();
    let models: Vec<Vec<String>> = panel
        .conversations
        .iter()
        .map(|s| s.models.clone())
        .collect();
    let capabilities: Vec<_> = panel
        .conversations
        .iter()
        .map(|s| s.capabilities.clone())
        .collect();
    let archive_ready = panel.archive_writable();
    let mut save = false;
    let comparison = &mut panel.tools.compare;
    ui.horizontal(|ui| {
        if crate::utility_ui::icon_button(
            ui,
            crate::utility_ui::Icon::Back,
            true,
            false,
            "Back to chat",
        )
        .clicked()
        {
            comparison.open = false;
        }
        ui.label(RichText::new("Compare").size(18.).strong());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if comparison.busy() {
                if ui.button("Stop both").clicked() {
                    comparison.cancel();
                }
            } else {
                if ui
                    .add_enabled(
                        archive_ready
                            && comparison
                                .replies
                                .iter()
                                .any(|r| r.finished && !r.text.is_empty()),
                        egui::Button::new("Save replies"),
                    )
                    .clicked()
                {
                    save = true;
                }
                if !comparison.configure && ui.button("Change models").clicked() {
                    comparison.configure = true;
                }
            }
        });
    });
    ui.add_space(6.);
    if comparison.configure {
        let picker = |ui: &mut egui::Ui, i: usize, p: &mut Preferences| {
            egui::Frame::new()
                .fill(Color32::from_gray(15))
                .corner_radius(10)
                .inner_margin(12)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(if i == 0 { "A" } else { "B" })
                                .size(13.)
                                .color(crate::utility_ui::MUTED),
                        );
                        egui::ComboBox::from_id_salt("provider")
                            .selected_text(p.provider.label())
                            .width((ui.available_width() - 16.).max(60.))
                            .show_ui(ui, |ui| {
                                for provider in Provider::ALL {
                                    ui.selectable_value(
                                        &mut p.provider,
                                        provider,
                                        provider.label(),
                                    );
                                }
                            });
                    });
                    ui.add_space(5.);
                    let mut model = p.model().to_owned();
                    egui::ComboBox::from_id_salt("model")
                        .selected_text(if model.is_empty() {
                            "Default model"
                        } else {
                            &model
                        })
                        .width((ui.available_width() - 16.).max(60.))
                        .wrap_mode(egui::TextWrapMode::Truncate)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut model, String::new(), "Default model");
                            for m in models[p.provider.index()]
                                .iter()
                                .filter(|m| m.as_str() != "default")
                            {
                                ui.selectable_value(&mut model, m.clone(), m);
                            }
                            ui.separator();
                            ui.add(
                                egui::TextEdit::singleline(&mut model)
                                    .hint_text("Custom model ID")
                                    .char_limit(200),
                            );
                        });
                    p.set_model(model);
                    let efforts: Vec<String> = if p.provider == Provider::OpenRouter {
                        ["none", "minimal", "low", "medium", "high", "xhigh"]
                            .iter()
                            .map(|s| s.to_string())
                            .collect()
                    } else {
                        capabilities[p.provider.index()]
                            .iter()
                            .find(|m| {
                                if p.model().is_empty() {
                                    m.default
                                } else {
                                    m.id == p.model()
                                }
                            })
                            .map(|m| m.efforts.clone())
                            .unwrap_or_default()
                    };
                    ui.add_space(5.);
                    if !efforts.is_empty() {
                        let value = match p.provider {
                            Provider::Codex => &mut p.codex_effort,
                            Provider::Claude => &mut p.claude_effort,
                            _ => &mut p.openrouter_effort,
                        };
                        if !value.is_empty() && !efforts.contains(value) {
                            value.clear();
                        }
                        egui::ComboBox::from_id_salt("effort")
                            .selected_text(if value.is_empty() {
                                "Default effort"
                            } else {
                                value.as_str()
                            })
                            .width((ui.available_width() - 16.).max(60.))
                            .show_ui(ui, |ui| {
                                ui.selectable_value(value, String::new(), "Default effort");
                                for e in efforts {
                                    ui.selectable_value(value, e.clone(), e);
                                }
                            });
                    } else {
                        ui.label(
                            RichText::new("Model default effort")
                                .size(12.)
                                .color(crate::utility_ui::MUTED),
                        );
                    }
                });
        };
        if ui.available_width() >= 660. {
            ui.columns(2, |columns| {
                for i in 0..2 {
                    columns[i].push_id(i, |ui| picker(ui, i, &mut comparison.options[i]));
                }
            });
        } else {
            for i in 0..2 {
                ui.push_id(i, |ui| picker(ui, i, &mut comparison.options[i]));
                ui.add_space(8.);
            }
        }
        ui.add_space(10.);
        ui.horizontal(|ui| {
            if ui
                .add_enabled(can_start, egui::Button::new("Compare · 2 requests"))
                .clicked()
                && !preview
            {
                comparison.start(panel.root.clone(), ui.ctx().clone());
            }
            if let Some(prompt) = comparison.context.last() {
                ui.add(
                    egui::Label::new(
                        RichText::new(&prompt.content)
                            .size(12.)
                            .color(Color32::from_gray(165)),
                    )
                    .truncate(),
                )
                .on_hover_text(&prompt.content);
            }
        });
        if !comparison.error.is_empty() {
            ui.label(RichText::new(&comparison.error).color(Color32::from_rgb(220, 172, 111)));
        }
        ui.add_space(8.);
    }
    if comparison.configure
        && comparison
            .replies
            .iter()
            .all(|r| r.text.is_empty() && r.work.is_none() && r.error.is_empty())
    {
        return;
    }
    let mut rect = ui.available_rect_before_wrap();
    let wide = rect.width() >= 780.;
    if !wide {
        ui.horizontal(|ui| {
            for i in 0..2 {
                let label = if comparison.replies[i].prefs.model().is_empty() {
                    format!("Reply {}", if i == 0 { "A" } else { "B" })
                } else {
                    comparison.replies[i].label()
                };
                let width = (ui.available_width() / (2 - i) as f32 - 6.).max(40.);
                if ui
                    .add_sized(
                        vec2(width, 30.),
                        egui::Button::selectable(
                            comparison.selected == i,
                            RichText::new(label).size(13.),
                        )
                        .truncate()
                        .corner_radius(8),
                    )
                    .clicked()
                {
                    comparison.selected = i;
                }
            }
        });
        rect = ui.available_rect_before_wrap();
    }
    if wide {
        let x = rect.center().x;
        ui.painter().line_segment(
            [egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())],
            egui::Stroke::new(1_f32, Color32::from_gray(27)),
        );
    }
    for i in 0..2 {
        if !wide && comparison.selected != i {
            continue;
        }
        let area = if wide {
            let w = (rect.width() - 20.) * 0.5;
            egui::Rect::from_min_size(
                rect.min + vec2(i as f32 * (w + 20.), 0.),
                vec2(w, rect.height()),
            )
        } else {
            rect
        };
        let mut pane = crate::ai_chat_ui::child(ui, area, ("compare-pane", i));
        let reply = &comparison.replies[i];
        pane.label(
            RichText::new(reply.label())
                .size(14.)
                .strong()
                .color(crate::ai_dashboard::provider_color(reply.prefs.provider)),
        );
        pane.add_space(8.);
        let mut reading = pane.available_rect_before_wrap();
        if !reply.error.is_empty() {
            reading.max.y = (reading.bottom() - 24.).max(reading.top());
        }
        crate::ai_chat_ui::transcript(
            &mut pane,
            reading,
            ("compare-reply", i),
            [("assistant", reply.text.as_str())],
            true,
            reply.prefs.provider,
        );
        if reply.text.is_empty()
            && (!comparison.configure || reply.work.is_some() || !reply.error.is_empty())
        {
            pane.painter().text(
                reading.left_top() + vec2(0., 8.),
                egui::Align2::LEFT_TOP,
                if reply.work.is_some() {
                    "Responding…"
                } else if !reply.error.is_empty() {
                    &reply.error
                } else {
                    "Choose two models to compare their replies."
                },
                egui::FontId::proportional(14.),
                Color32::from_gray(170),
            );
        } else if !reply.error.is_empty() {
            pane.put(
                egui::Rect::from_min_size(
                    reading.left_bottom() + vec2(0., 4.),
                    vec2(reading.width(), 20.),
                ),
                egui::Label::new(
                    RichText::new(&reply.error)
                        .size(12.)
                        .color(Color32::from_rgb(220, 172, 111)),
                )
                .truncate(),
            )
            .on_hover_text(&reply.error);
        }
    }
    if save && !preview {
        let mut chats = panel.archives.clone();
        let mut replies = panel.tools.compare.archives();
        replies.append(&mut chats);
        panel.save_archives(replies, ui.ctx().clone());
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn comparison_streams_are_isolated_and_partial_failure_keeps_the_other_reply() {
        let mut c = Comparison::default();
        let mut senders = vec![];
        for r in &mut c.replies {
            let (tx, rx) = mpsc::channel();
            senders.push(tx);
            r.work = Some(Work {
                rx,
                cancel: Arc::new(AtomicBool::new(false)),
                started: Instant::now(),
            });
        }
        senders[0]
            .send(Event::Delta("First answer".into()))
            .unwrap();
        senders[0].send(Event::Finished(Ok(()))).unwrap();
        senders[1].send(Event::Delta("Partial".into())).unwrap();
        senders[1]
            .send(Event::Finished(Err("Fixture failure".into())))
            .unwrap();
        c.poll();
        assert!(!c.busy());
        assert_eq!(c.replies[0].text, "First answer");
        assert_eq!(c.replies[1].text, "Partial");
        assert!(c.replies[0].error.is_empty());
        assert_eq!(c.replies[1].error, "Fixture failure");
    }
}
