use crate::ai::*;
use egui::{Color32, RichText, vec2};
const MUTED: Color32 = Color32::from_rgb(151, 151, 158);
pub fn model_picker(ui: &mut egui::Ui, panel: &Panel, prefs: &mut Preferences) {
    let index = prefs.provider.index();
    let session = &panel.conversations[index];
    let mut models = session.models.clone();
    if models.is_empty() && prefs.provider == Provider::Claude {
        models = vec!["opus".into(), "sonnet".into(), "haiku".into()];
    }
    let model = match prefs.provider {
        Provider::Codex => &mut prefs.codex_model,
        Provider::Claude => &mut prefs.claude_model,
        Provider::OpenRouter => &mut prefs.openrouter_model,
        Provider::Local => &mut prefs.local_model,
    };
    ui.add_enabled_ui(!panel.busy(), |ui| {
        ui.horizontal_wrapped(|ui| {
            egui::ComboBox::from_id_salt("chat-model")
                .width(145.0)
                .selected_text(if model.is_empty() {
                    "Model default"
                } else {
                    model.as_str()
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(model, String::new(), "Model default");
                    for name in models.into_iter().filter(|s| s != "default") {
                        ui.selectable_value(model, name.clone(), name);
                    }
                });
            egui::CollapsingHeader::new("Custom model")
                .id_salt("custom-model")
                .show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::singleline(model)
                            .hint_text("Model ID")
                            .desired_width(160.0),
                    );
                });
        });
    });
}
pub fn show(
    ui: &mut egui::Ui,
    panel: &mut Panel,
    prefs: &mut Preferences,
    preview: bool,
    chat: fn(&mut egui::Ui, &mut Panel, &mut Preferences, bool),
) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Conversations").size(17.0).strong());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .small_button(if panel.sidebar_open {
                    "Hide chats"
                } else {
                    "Show chats"
                })
                .clicked()
            {
                panel.sidebar_open = !panel.sidebar_open;
            }
            if ui
                .add_enabled(
                    !panel.busy() && !panel.archive_busy(),
                    egui::Button::new("New chat").small(),
                )
                .clicked()
            {
                panel.local_view = None;
                panel.archive_view = None;
                if !preview {
                    panel.archive_current(prefs, ui.ctx().clone());
                }
            }
            if ui
                .add_enabled(
                    !panel.busy() && !panel.archive_busy(),
                    egui::Button::new("Archive").small(),
                )
                .clicked()
                && !preview
            {
                panel.archive_current(prefs, ui.ctx().clone());
            }
        });
    });
    ui.add_space(10.0);
    let width = ui.available_width();
    let side = (width * 0.29).clamp(155.0, 230.0);
    let body_width = if panel.sidebar_open {
        (width - side - 14.0).max(220.0)
    } else {
        width
    };
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(
            vec2(body_width, 430.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_width(body_width);
                egui::Frame::new()
                    .fill(Color32::from_gray(13))
                    .corner_radius(12)
                    .inner_margin(12)
                    .show(ui, |ui| {
                        ui.set_width((body_width - 24.0).max(196.0));
                        if let Some(view) = panel.local_view.clone() {
                            local_view(ui, panel, prefs, &view);
                        } else if panel.archive_view.is_some() {
                            crate::ai_saved_view::archives(ui, panel, prefs, preview);
                        } else {
                            chat(ui, panel, prefs, preview);
                        }
                    });
            },
        );
        if panel.sidebar_open {
            ui.add_space(4.0);
            ui.allocate_ui_with_layout(
                vec2(side, 430.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(side);
                    sidebar(ui, panel, prefs, preview);
                },
            );
        }
    });
}
fn sidebar(ui: &mut egui::Ui, panel: &mut Panel, prefs: &mut Preferences, preview: bool) {
    egui::Frame::new().fill(Color32::from_gray(18)).corner_radius(12).inner_margin(10).show(ui,|ui| {
        ui.set_width(ui.available_width().max(120.0));
        ui.horizontal(|ui|{ui.selectable_value(&mut panel.sidebar_pc,false,"Notch");ui.selectable_value(&mut panel.sidebar_pc,true,"This PC");});
        ui.add_space(8.0);
        ui.add(egui::TextEdit::singleline(&mut panel.sidebar_query).hint_text("Find a chat").desired_width(ui.available_width()));
        ui.add_space(8.0);let provider=prefs.provider;
        if panel.sidebar_pc && !preview && !panel.library_checked[provider.index()] && !panel.local_busy(){panel.scan_local(provider,ui.ctx().clone());}
        if panel.sidebar_pc {
            ui.horizontal(|ui|{ui.label(RichText::new(provider.label()).small().color(MUTED));
                if ui.add_enabled(!panel.local_busy(),egui::Button::new("Refresh").small()).clicked()&&!preview{panel.scan_local(provider,ui.ctx().clone());}
            });
            if ui.add_enabled(panel.archive_writable(),egui::Button::new("Import export…").small()).on_hover_text("Extract your provider export ZIP, then choose its conversations JSON. Imported text is encrypted locally.").clicked()&&!preview {
                if let Some(path)=rfd::FileDialog::new().add_filter("Conversation export",&["json"]).pick_file(){panel.import_export(path,ui.ctx().clone());panel.sidebar_pc=false;}
            }
        }
        if panel.sidebar_pc && provider==Provider::Claude {ui.hyperlink_to("Export help","https://support.claude.com/en/articles/9450526-export-your-claude-data");}
        let query=panel.sidebar_query.to_lowercase();
        egui::ScrollArea::vertical().id_salt("ai-chat-sidebar").max_height(340.0).auto_shrink([false,false]).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui,|ui|{
            if panel.sidebar_pc {
                let rows=panel.library[provider.index()].clone();
                if rows.is_empty(){ui.add_space(12.0);ui.add(egui::Label::new(RichText::new(if panel.local_busy(){"Reading local chats…"}else{"Local Code chats appear here. Import an export for web or desktop chat history."}).small().color(MUTED)).wrap());}
                for row in rows.iter().filter(|c|c.title.to_lowercase().contains(&query)||c.project.to_lowercase().contains(&query)){
                    let selected=panel.local_view.as_ref().is_some_and(|v|v.chat.id==row.id&&v.chat.provider==row.provider);
                    let date=chrono::DateTime::from_timestamp(row.modified,0).map(|d|d.with_timezone(&chrono::Local).format("Updated %d %b %Y %H:%M").to_string()).unwrap_or_default();
                    if chat_row(ui,&row.title,&row.project,selected).on_hover_text(date).clicked()&&!preview{panel.open_local(row.clone(),ui.ctx().clone());}
                }
            } else {
                if chat_row(ui,"Current chat",provider.label(),panel.local_view.is_none()&&panel.archive_view.is_none()).clicked(){panel.cancel_local();panel.local_view=None;panel.archive_view=None;}
                let rows:Vec<_>=panel.archives.iter().map(|a|(a.id,a.title.clone(),a.provider)).collect();
                for (id,title,provider) in rows.iter().filter(|(_,t,_)|t.to_lowercase().contains(&query)){
                    if chat_row(ui,title,provider.label(),panel.archive_view==Some(*id)).clicked(){panel.cancel_local();panel.archive_view=Some(*id);panel.local_view=None;}
                }
            }
        });
        if !panel.archive_error.is_empty(){ui.add(egui::Label::new(RichText::new(&panel.archive_error).small().color(MUTED)).wrap());}
        if !panel.library_error.is_empty(){ui.add(egui::Label::new(RichText::new(&panel.library_error).small().color(MUTED)).wrap());}
    });
}
fn chat_row(ui: &mut egui::Ui, title: &str, detail: &str, selected: bool) -> egui::Response {
    let (r, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), 49.0), egui::Sense::click());
    if selected || response.hovered() {
        ui.painter().rect_filled(
            r.shrink(1.0),
            7,
            Color32::from_gray(if response.is_pointer_button_down_on() {
                37
            } else if selected {
                32
            } else {
                25
            }),
        );
    }
    for (text, y, color, size) in [
        (title, 8.0, Color32::from_gray(224), 12.0),
        (detail, 28.0, MUTED, 11.0),
    ] {
        let mut job = egui::text::LayoutJob::simple_singleline(
            text.to_owned(),
            egui::FontId::proportional(size),
            color,
        );
        job.wrap.max_width = (r.width() - 16.0).max(1.0);
        job.wrap.max_rows = 1;
        let galley = ui.painter().layout_job(job);
        ui.painter()
            .with_clip_rect(r.intersect(ui.clip_rect()))
            .galley(r.min + vec2(8.0, y), galley, color);
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}
fn local_view(
    ui: &mut egui::Ui,
    panel: &mut Panel,
    prefs: &mut Preferences,
    view: &crate::ai_local::Loaded,
) {
    ui.add(egui::Label::new(RichText::new(&view.chat.title).size(18.0).strong()).wrap());
    ui.label(
        RichText::new(format!(
            "{} · {}",
            view.chat.provider.label(),
            view.chat.project
        ))
        .small()
        .color(MUTED),
    );
    ui.add_space(8.0);
    egui::ScrollArea::vertical()
        .id_salt(("pc-chat", view.chat.id.clone()))
        .max_height(350.0)
        .auto_shrink([false, false])
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .show(ui, |ui| {
            for m in &view.messages {
                ui.add_space(8.0);
                ui.label(
                    RichText::new(if m.role == "user" {
                        "You"
                    } else {
                        view.chat.provider.label()
                    })
                    .small()
                    .color(MUTED),
                );
                ui.add(egui::Label::new(&m.content).wrap().selectable(true));
            }
        });
    ui.add_space(8.0);
    ui.add(egui::Label::new(RichText::new(&view.note).small().color(MUTED)).wrap());
    let s = &panel.conversations[view.chat.provider.index()];
    let empty = s.messages.is_empty() && s.draft.is_empty();
    if ui
        .add_enabled(
            empty && !panel.busy() && !panel.archive_busy(),
            egui::Button::new("Continue in Notch"),
        )
        .on_disabled_hover_text("Save the current chat first to keep its draft.")
        .clicked()
    {
        prefs.provider = view.chat.provider;
        let s = &mut panel.conversations[prefs.provider.index()];
        s.messages = view.messages.clone();
        s.usage = Usage::default();
        panel.local_view = None;
        panel.archive_view = None;
        panel.focus_draft = true;
    }
}
