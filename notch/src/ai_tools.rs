use crate::ai::{Message, Panel, Preferences, Provider};
#[derive(Clone, Copy)]
pub enum Action {
    Edit(usize),
    Retry(usize),
    Compare(usize),
}
pub struct Edit {
    pub provider: Provider,
    pub index: usize,
    pub text: String,
}
pub struct Pending {
    pub prefs: Preferences,
    pub messages: Vec<Message>,
}
#[derive(Default)]
pub struct Tools {
    pub find: crate::ai_find::Find,
    pub edit: Option<Edit>,
    pub pending: Option<Pending>,
    pub compare: crate::ai_compare::Comparison,
}
pub fn action_menu(ui: &mut egui::Ui, response: &egui::Response) {
    let state = ui.ctx().data(|d| {
        (
            d.get_temp::<bool>(egui::Id::new("ai-message-editable"))
                .unwrap_or(false),
            d.get_temp::<usize>(egui::Id::new("ai-message-index")),
            d.get_temp::<bool>(egui::Id::new("ai-message-user"))
                .unwrap_or(false),
        )
    });
    if let (true, Some(index), user) = state {
        response.context_menu(|ui| {
            for (label, action) in if user {
                vec![
                    ("Edit and resend", Action::Edit(index)),
                    ("Compare models…", Action::Compare(index)),
                ]
            } else {
                vec![
                    ("Retry reply", Action::Retry(index)),
                    ("Compare models…", Action::Compare(index)),
                ]
            } {
                if ui.button(label).clicked() {
                    ui.ctx()
                        .data_mut(|d| d.insert_temp(egui::Id::new("ai-message-action"), action));
                    ui.close();
                }
            }
        });
    }
}
pub fn dispatch(
    panel: &mut Panel,
    prefs: &Preferences,
    action: Action,
    ctx: &egui::Context,
    preview: bool,
) {
    if panel.busy() || panel.archive_busy() {
        return;
    }
    let messages = &panel.conversations[prefs.provider.index()].messages;
    let index = match action {
        Action::Edit(i) | Action::Retry(i) | Action::Compare(i) => i,
    };
    let Some(index) = (0..messages.len().min(index + 1))
        .rev()
        .find(|i| messages[*i].role == "user")
    else {
        return;
    };
    match action {
        Action::Edit(_) => {
            panel.tools.edit = Some(Edit {
                provider: prefs.provider,
                index,
                text: messages[index].content.clone(),
            });
            panel.focus_draft = true;
        }
        Action::Retry(_) => {
            if !preview {
                panel.branch_reply(prefs, index, None, ctx.clone());
            }
        }
        Action::Compare(_) => {
            panel
                .tools
                .compare
                .prepare(prefs, messages[..=index].to_vec(), &panel.conversations)
        }
    }
}
pub fn find_bar(
    ui: &mut egui::Ui,
    panel: &mut Panel,
    prefs: &Preferences,
    rect: egui::Rect,
) -> f32 {
    if ui.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::F)) {
        panel.tools.find.open = true;
        panel.tools.find.focus = true;
    }
    if !panel.tools.find.open {
        panel.tools.find.publish(ui.ctx());
        return 0.;
    }
    let bar = egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), 30.));
    let mut row = crate::ai_chat_ui::child(ui, bar, "conversation-find");
    row.horizontal(|ui| {
        let response = ui.add(
            egui::TextEdit::singleline(&mut panel.tools.find.query)
                .hint_text("Find in conversation")
                .char_limit(128)
                .desired_width((bar.width() - 150.).max(60.))
                .margin(egui::vec2(8., 5.)),
        );
        if panel.tools.find.focus {
            response.request_focus();
            panel.tools.find.focus = false;
        }
        let f = &mut panel.tools.find;
        ui.label(
            egui::RichText::new(if f.hits.is_empty() {
                "0/0".into()
            } else {
                format!("{}/{}", f.selected + 1, f.hits.len())
            })
            .size(12.),
        );
        if ui
            .small_button("‹")
            .on_hover_text("Previous match · Shift+Enter")
            .clicked()
        {
            f.step(true);
        }
        if ui
            .small_button("›")
            .on_hover_text("Next match · Enter")
            .clicked()
        {
            f.step(false);
        }
        if ui
            .small_button("×")
            .on_hover_text("Close search · Esc")
            .clicked()
        {
            f.open = false;
        }
        if response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            f.step(ui.input(|i| i.modifiers.shift));
        }
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            f.open = false;
        }
    });
    let messages: Vec<_> = if let Some(view) = &panel.local_view {
        view.messages
            .iter()
            .enumerate()
            .map(|(i, m)| (i, crate::ai_content::readable(m.role, &m.content)))
            .collect()
    } else if let Some(chat) = panel
        .archives
        .iter()
        .find(|c| Some(c.id) == panel.archive_view)
    {
        chat.messages
            .iter()
            .enumerate()
            .map(|(i, m)| (i, crate::ai_content::readable(&m.role, &m.content)))
            .collect()
    } else {
        panel.conversations[prefs.provider.index()]
            .messages
            .iter()
            .enumerate()
            .map(|(i, m)| (i, crate::ai_content::readable(m.role, &m.content)))
            .collect()
    };
    panel.tools.find.refresh(
        &messages
            .iter()
            .map(|(i, t)| (*i, t.as_ref()))
            .collect::<Vec<_>>(),
    );
    panel.tools.find.publish(ui.ctx());
    panel.tools.find.jump = false;
    if panel.tools.find.open { 36. } else { 0. }
}
