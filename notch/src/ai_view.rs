use crate::ai::*;
use egui::{self, Color32, RichText, vec2};
const MUTED: Color32 = Color32::from_rgb(170, 170, 176);
pub fn show(ui: &mut egui::Ui, panel: &mut Panel, prefs: &mut Preferences, preview: bool) {
    let bounds = ui.available_rect_before_wrap();
    ui.ctx().data_mut(|d| {
        d.insert_temp(egui::Id::new("ai-render-preview"), preview);
        d.insert_temp(egui::Id::new("ai-message-editable"), false);
        d.insert_temp(egui::Id::new("ai-text-size"), prefs.chat_text_size as f32);
        d.insert_temp(egui::Id::new("ai-syntax-pending"), false);
        d.insert_temp(egui::Id::new("ai-attachment-pending"), false);
        d.insert_temp(egui::Id::new("ai-attachment-visible"), false);
        d.insert_temp(egui::Id::new("ai-progress-groups"), 0_usize);
        d.insert_temp(egui::Id::new("ai-pane-rect"), bounds);
        d.remove::<bool>(egui::Id::new("ai-nav-hover-inside"));
        d.remove::<bool>(egui::Id::new("ai-nav-pressed"));
        d.remove::<egui::Rect>(egui::Id::new("ai-transcript-rect"));
        d.remove::<egui::Rect>(egui::Id::new("ai-composer-rect"));
        d.remove::<egui::Rect>(egui::Id::new("ai-reading-column"));
        d.remove::<egui::Rect>(egui::Id::new("ai-composer-controls"));
        d.remove::<egui::Rect>(egui::Id::new("ai-jump-button"));
    });
    if !preview
        && !panel.busy()
        && !panel.checked[prefs.provider.index()]
        && (prefs.provider != Provider::OpenRouter || panel.key_saved)
    {
        panel.refresh(prefs, ui.ctx().clone());
    }
    ui.spacing_mut().item_spacing = vec2(6., 6.);
    let widgets = &mut ui.visuals_mut().widgets;
    widgets.inactive.corner_radius = egui::CornerRadius::same(7);
    widgets.hovered.corner_radius = egui::CornerRadius::same(7);
    widgets.active.corner_radius = egui::CornerRadius::same(7);
    let row = egui::Rect::from_min_size(bounds.min, vec2(bounds.width(), 30.));
    let widths = [58., 82., 96., 60.];
    let width = widths.iter().sum::<f32>() + 18.;
    let tabs = egui::Rect::from_center_size(row.center(), vec2(width.min(row.width()), 30.));
    let mut nav = crate::ai_chat_ui::child(ui, tabs, "ai-main-navigation");
    let actual = nav
        .horizontal(|ui| navigation(ui, panel, &widths))
        .response
        .rect;
    ui.ctx().data_mut(|d| {
        d.insert_temp(egui::Id::new("ai-navigation-rect"), actual);
    });
    ui.advance_cursor_after_rect(row);
    crate::ai_chat_ui::rule(ui);
    ui.add_space(2.);
    let pane = ui.available_rect_before_wrap();
    if panel.page == Page::Chat {
        chat(ui, panel, prefs, preview);
    } else if panel.page == Page::Archives && panel.archive_view.is_some() {
        crate::ai_saved_view::reader(ui, panel, prefs, preview);
    } else {
        egui::ScrollArea::vertical()
            .id_salt(("ai-page", panel.page as u8, prefs.provider.index()))
            .max_height(pane.height())
            .min_scrolled_height(0.)
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| match panel.page {
                Page::Usage => usage(ui, panel, prefs, preview),
                Page::Connections => connections(ui, panel, prefs, preview),
                Page::Archives => crate::ai_saved_view::archives(ui, panel, prefs, preview),
                Page::Chat => {}
            });
    }
}
fn navigation(ui: &mut egui::Ui, panel: &mut Panel, widths: &[f32; 4]) {
    for ((page, label), width) in [
        (Page::Chat, "Chat"),
        (Page::Usage, "Overview"),
        (Page::Connections, "Connection"),
        (Page::Archives, "Saved"),
    ]
    .into_iter()
    .zip(widths)
    {
        let selected = panel.page == page;
        let response = ui.add_sized(
            vec2(*width, 28.),
            egui::Button::new(RichText::new(label).size(13.))
                .selected(selected)
                .frame(selected),
        );
        if ui
            .ctx()
            .data(|d| d.get_temp::<bool>(egui::Id::new("ai-render-preview")))
            .unwrap_or(false)
        {
            let visuals = ui.style().interact_selectable(&response, selected);
            let inside = ui
                .clip_rect()
                .contains_rect(response.rect.expand(visuals.expansion));
            ui.ctx().data_mut(|d| {
                d.insert_temp(egui::Id::new(("ai-nav-target", label)), response.rect);
                if response.hovered() || response.is_pointer_button_down_on() {
                    d.insert_temp(egui::Id::new("ai-nav-hover-inside"), inside);
                    d.insert_temp(
                        egui::Id::new("ai-nav-pressed"),
                        response.is_pointer_button_down_on(),
                    );
                }
            });
        }
        if response.clicked() {
            panel.page = page;
        }
        crate::polish::focus(ui, &response, 7.);
    }
}
pub fn height(_ctx: &egui::Context, _prefs: &Preferences, _page: Page) -> f32 {
    640.
}
fn chat(ui: &mut egui::Ui, panel: &mut Panel, prefs: &mut Preferences, preview: bool) {
    crate::ai_workspace::show(ui, panel, prefs, preview, chat_contents);
}
fn chat_contents(ui: &mut egui::Ui, panel: &mut Panel, prefs: &mut Preferences, preview: bool) {
    if panel.tools.edit.as_ref().is_some_and(|e|e.provider==prefs.provider) && !panel.tools.find.open && ui.input_mut(|i|i.consume_key(egui::Modifiers::NONE,egui::Key::Escape)) {panel.tools.edit=None;panel.focus_draft=true;}
    use crate::ai_chat_ui::{self as chat_ui, Icon};
    let index = prefs.provider.index();
    ui.ctx().data_mut(|d| {
        d.insert_temp(
            egui::Id::new("ai-message-editable"),
            !panel.busy() && !panel.archive_busy(),
        )
    });
    let rect = ui.available_rect_before_wrap();
    let session = &panel.conversations[index];
    let error = if !session.error.is_empty() {
        session.error.clone()
    } else {
        panel.archive_error.clone()
    };
    let column = chat_ui::column(rect);
    let edit = panel
        .tools
        .edit
        .as_ref()
        .filter(|e| e.provider == prefs.provider);
    let editing = edit.is_some();
    let composer_height = (chat_ui::composer_height(
        ui,
        edit.map_or(session.draft.as_str(), |e| e.text.as_str()),
        column.width(),
    ) + if editing { 26. } else { 0. })
    .min((rect.height() * 0.34).max(if editing {
        chat_ui::text_size(ui.ctx()) * 1.5 + 70.
    } else {
        60.
    }))
    .min(rect.height());
    let transcript = chat_ui::reading_rect(rect, composer_height, !error.is_empty());
    let viewport = chat_ui::transcript(
        ui,
        transcript,
        ("ai-messages", index),
        session
            .messages
            .iter()
            .map(|m| (m.role, m.content.as_str())),
        true,
        prefs.provider,
    );
    ui.ctx()
        .data_mut(|d| d.insert_temp(egui::Id::new("ai-transcript-rect"), viewport));
    if session.messages.is_empty() {
        chat_ui::empty(ui, transcript, prefs.provider.label());
    }
    let busy = panel.busy();
    let stopping = panel.stopping();
    if panel.generating()
        && session
            .messages
            .last()
            .is_some_and(|m| m.role != "user" && m.content.is_empty())
    {
        ui.painter().text(
            transcript.left_bottom() - vec2(0., 12.),
            egui::Align2::LEFT_BOTTOM,
            "Responding…",
            egui::FontId::proportional(13.),
            MUTED,
        );
    }
    if !error.is_empty() {
        let error_rect = egui::Rect::from_min_size(
            egui::pos2(column.left(), transcript.bottom() + 4.),
            vec2(column.width(), 20.),
        );
        ui.put(
            error_rect,
            egui::Label::new(
                RichText::new(&error)
                    .size(12.)
                    .color(Color32::from_rgb(211, 166, 111)),
            )
            .truncate(),
        )
        .on_hover_text(&error);
    }
    let composer = egui::Rect::from_min_max(
        egui::pos2(column.left(), rect.bottom() - composer_height),
        column.max,
    );
    ui.ctx()
        .data_mut(|d| d.insert_temp(egui::Id::new("ai-composer-rect"), composer));
    let focused = ui.ctx().data(|d| {
        d.get_temp::<bool>(egui::Id::new("ai-composer-focused"))
            .unwrap_or(false)
    });
    ui.painter()
        .rect_filled(composer, 12, Color32::from_gray(19));
    ui.painter().rect_stroke(
        composer,
        12,
        egui::Stroke::new(1_f32, Color32::from_gray(if focused { 66 } else { 39 })),
        egui::StrokeKind::Inside,
    );
    let text = egui::Rect::from_min_max(
        composer.min + vec2(14., 10. + if editing { 26. } else { 0. }),
        egui::pos2(composer.right() - 14., composer.bottom() - 34.),
    );
    if editing {
        let mut banner = chat_ui::child(
            ui,
            egui::Rect::from_min_size(
                composer.min + vec2(12., 4.),
                vec2(composer.width() - 24., 24.),
            ),
            "edit-banner",
        );
        banner.horizontal(|ui|{ui.label(RichText::new("Editing · keeps the original").size(12.).color(MUTED)).on_hover_text("Resending branches from this message. The previous conversation and draft are saved first.");if ui.small_button("Cancel").on_hover_text("Cancel editing · Esc").clicked(){panel.tools.edit=None;panel.focus_draft=true;}});
    }
    let mut input = chat_ui::child(ui, text, "chat-composer-input");
    let archive_busy = panel.archive_busy();
    let response = egui::ScrollArea::vertical()
        .id_salt(("draft-scroll", index))
        .max_height(text.height())
        .min_scrolled_height(0.)
        .auto_shrink([false, false])
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .show(&mut input, |ui| {
            let draft = if editing
                && panel
                    .tools
                    .edit
                    .as_ref()
                    .is_some_and(|e| e.provider == prefs.provider)
            {
                &mut panel.tools.edit.as_mut().unwrap().text
            } else {
                &mut panel.conversations[index].draft
            };
            ui.add_enabled(
                !archive_busy,
                egui::TextEdit::multiline(draft)
                    .id_salt(("chat-draft", index, editing))
                    .desired_width(text.width())
                    .desired_rows(1)
                    .char_limit(64 * 1024)
                    .font(egui::FontId::proportional(chat_ui::text_size(ui.ctx())))
                    .hint_text(format!("Message {}…", prefs.provider.label()))
                    .frame(false)
                    .margin(vec2(0., 0.))
                    .return_key(egui::KeyboardShortcut::new(
                        egui::Modifiers::SHIFT,
                        egui::Key::Enter,
                    )),
            )
        })
        .inner;
    if panel.focus_draft {
        response.request_focus();
        panel.focus_draft = false;
    }
    let has_focus = response.has_focus();
    ui.ctx()
        .data_mut(|d| d.insert_temp(egui::Id::new("ai-composer-focused"), has_focus));
    let enter = response.has_focus()
        && ui.input(|i| i.key_pressed(egui::Key::Enter) && !i.modifiers.shift && !i.modifiers.ctrl);
    let options = egui::Rect::from_min_max(
        egui::pos2(composer.left() + 8., composer.bottom() - 32.),
        egui::pos2(composer.right() - 46., composer.bottom() - 4.),
    );
    let mut controls = chat_ui::child(ui, options, "composer-model-controls");
    controls.horizontal(|ui| {
        crate::ai_workspace::model_picker(ui, panel, prefs);
        crate::ai_saved_view::effort(ui, panel, prefs);
    });
    ui.ctx()
        .data_mut(|d| d.insert_temp(egui::Id::new("ai-composer-controls"), options));
    let button = egui::Rect::from_center_size(
        egui::pos2(composer.right() - 22., composer.bottom() - 18.),
        vec2(28., 28.),
    );
    let mut action = chat_ui::child(ui, button, "chat-composer-action");
    let ready = !panel
        .tools
        .edit
        .as_ref()
        .filter(|e| e.provider == prefs.provider)
        .map_or(panel.conversations[index].draft.as_str(), |e| {
            e.text.as_str()
        })
        .trim()
        .is_empty()
        && !archive_busy;
    let response = chat_ui::icon_button(
        &mut action,
        if busy { Icon::Stop } else { Icon::Send },
        if busy { !stopping } else { ready },
        false,
        if busy {
            "Stop response"
        } else if editing {
            "Save original and resend · Enter"
        } else {
            "Send · Enter\nNew line · Shift+Enter"
        },
    );
    if busy && response.clicked() {
        panel.cancel();
    }
    if !busy && (response.clicked() || enter) && ready && !preview {
        if let Some(edit) = panel
            .tools
            .edit
            .as_ref()
            .filter(|e| e.provider == prefs.provider)
        {
            panel.branch_reply(prefs, edit.index, Some(edit.text.clone()), ui.ctx().clone());
        } else {
            panel.send_chat(prefs, ui.ctx().clone());
        }
    }
    if let Some(action) = ui.ctx().data_mut(|d| {
        let a = d.get_temp::<crate::ai_tools::Action>(egui::Id::new("ai-message-action"));
        d.remove::<crate::ai_tools::Action>(egui::Id::new("ai-message-action"));
        a
    }) {
        crate::ai_tools::dispatch(panel, prefs, action, ui.ctx(), preview);
    }
}
fn usage(ui: &mut egui::Ui, panel: &mut Panel, prefs: &mut Preferences, preview: bool) {
    crate::ai_overview::show(ui, panel, prefs, preview);
}
fn connections(ui: &mut egui::Ui, panel: &mut Panel, prefs: &mut Preferences, preview: bool) {
    crate::ai_connections::show(ui, panel, prefs, preview);
}
