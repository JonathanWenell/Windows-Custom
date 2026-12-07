use crate::{
    transfers::{State, Transfers},
    utility_ui as look,
};
use egui::{Color32, Rect, RichText, pos2, vec2};
use std::path::PathBuf;
fn form(ui: &mut egui::Ui, t: &mut Transfers, preview: bool) {
    ui.add_space(8.);
    ui.add(
        egui::TextEdit::singleline(&mut t.url)
            .hint_text("Paste a download link")
            .char_limit(8192)
            .desired_width((ui.available_width() - 16.).max(40.))
            .margin(vec2(8., 7.)),
    );
    ui.horizontal_wrapped(|ui| {
        if look::icon_button(ui,look::Icon::Folder,true,false,"Choose destination folder").clicked() && !preview {
            if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                t.folder = Some(folder);
            }
        }
        if let Some(folder) = &t.folder {
            ui.add(
                egui::Label::new(
                    RichText::new(
                        folder
                            .file_name()
                            .unwrap_or(folder.as_os_str())
                            .to_string_lossy(),
                    )
                    .size(12.)
                    .color(look::MUTED),
                )
                .truncate(),
            )
            .on_hover_text(folder.display().to_string());
        }
        if ui
            .add_enabled(
                !t.url.trim().is_empty() && t.folder.is_some(),
                egui::Button::new("Download"),
            )
            .clicked()
            && !preview
        {
            t.download();
        }
        if look::icon_button(ui, look::Icon::Close, true, false, "Cancel download entry").clicked()
        {
            use zeroize::Zeroize;
            t.url.zeroize();
            t.adding = false;
        }
    });
    ui.add_space(10.);
    look::rule(ui);
}
pub fn show(ui: &mut egui::Ui, t: &mut Transfers, preview: bool) -> Option<PathBuf> {
    if ui.available_height() < 300. {
        return egui::ScrollArea::vertical()
            .id_salt("transfers-short-pane")
            .max_height(ui.available_height().max(0.))
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                let (r, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 430.), egui::Sense::hover());
                let mut child = crate::ai_chat_ui::child(ui, r, "transfers-short-body");
                show(&mut child, t, preview)
            })
            .inner;
    }
    let bounds = ui.available_rect_before_wrap();
    let mut shelf = None;
    ui.horizontal(|ui| {
        ui.label(RichText::new("Transfers").size(18.).strong());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let more = look::icon_button(ui, look::Icon::More, true, false, "Transfer options");
            egui::Popup::menu(&more).show(|ui| {
                if ui
                    .add_enabled(
                        !t.readonly && t.records.iter().any(|r| !r.active()),
                        egui::Button::new("Clear finished history"),
                    )
                    .on_hover_text("Files are kept")
                    .clicked()
                    && !preview
                {
                    t.clear_finished();
                    ui.close();
                }
            });
            let add = look::icon_button(ui, look::Icon::Plus, !t.readonly, false, "New transfer");
            egui::Popup::menu(&add).show(|ui| {
                if ui.button("Download a file…").clicked() {
                    t.adding = true;
                    ui.close();
                }
                if ui.button("Copy files…").clicked() && !preview {
                    ui.close();
                    if let Some(files) = rfd::FileDialog::new().pick_files() {
                        if let Some(folder) = rfd::FileDialog::new()
                            .set_title("Copy to folder")
                            .pick_folder()
                        {
                            t.folder = Some(folder.clone());
                            for file in files {
                                if !t.copy(file, folder.clone(), false) {
                                    break;
                                }
                            }
                        }
                    }
                }
            });
        });
    });
    if t.adding {
        form(ui, t, preview);
    }
    if !t.error.is_empty() {
        ui.add(
            egui::Label::new(
                RichText::new(&t.error)
                    .size(12.)
                    .color(Color32::from_rgb(220, 172, 111)),
            )
            .wrap(),
        );
    }
    ui.add_space(10.);
    if !t.records.is_empty() {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.;
            for (i, title) in ["All", "Active", "Finished"].into_iter().enumerate() {
                if ui
                    .add(
                        egui::Button::selectable(
                            t.filter == i as u8,
                            RichText::new(title).size(13.),
                        )
                        .corner_radius(12),
                    )
                    .clicked()
                {
                    t.filter = i as u8;
                }
            }
        });
        ui.add_space(12.);
    }
    let rect = ui.available_rect_before_wrap();
    let width = rect.width().min(900.);
    let list_rect = Rect::from_center_size(rect.center(), vec2(width, rect.height()));
    let mut list = crate::ai_chat_ui::child(ui, list_rect, "transfer-list");
    let mut records: Vec<_> = t
        .records
        .iter()
        .filter(|r| match t.filter {
            1 => r.active(),
            2 => !r.active(),
            _ => true,
        })
        .cloned()
        .collect();
    records.sort_by_key(|r| {
        (
            if r.state == State::Running {
                0
            } else if r.state == State::Queued {
                1
            } else {
                2
            },
            if r.active() { r.id } else { u64::MAX - r.id },
        )
    });
    if records.is_empty() {
        look::empty(
            &mut list,
            list_rect,
            look::Icon::Download,
            match t.filter {
                1 => "Nothing in motion",
                2 => "No finished transfers",
                _ => "No transfers yet",
            },
            "Start a download or copy from +",
        );
    }
    egui::ScrollArea::vertical().id_salt("transfer-scroll").max_height(list_rect.height().max(0.)).min_scrolled_height(0.).auto_shrink([false,false]).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(&mut list,|ui|{
        let mut group=None;
        for record in &records{
            if group!=Some(record.active()){if group.is_some(){ui.add_space(18.);}look::section(ui,if record.active(){"In progress"}else{"Recent"},records.iter().filter(|r|r.active()==record.active()).count());group=Some(record.active());}
            ui.push_id(record.id,|ui|{
                let height=if record.active(){90.}else if record.state==State::Failed{72.}else{66.};
                let(r,_)=ui.allocate_exact_size(vec2(ui.available_width(),height),egui::Sense::hover());
                let icon=Rect::from_min_size(r.min+vec2(0.,8.),vec2(36.,40.));ui.painter().rect_filled(icon,8,Color32::from_gray(18));look::draw(ui,icon,if record.active(){look::Icon::Download}else{look::Icon::Note},Color32::from_gray(177));
                if record.state==State::Complete{let check=Rect::from_center_size(icon.right_bottom()-vec2(4.,4.),vec2(18.,18.));ui.painter().circle_filled(check.center(),9.,Color32::BLACK);look::draw(ui,check,look::Icon::Check,look::ACCENT);}
                let action_width=if record.state==State::Complete{66.}else{30.};
                let title=Rect::from_min_max(r.min+vec2(50.,6.),pos2(r.right()-action_width-10.,r.top()+30.));look::label(ui,title,&record.name,15.,look::TEXT);
                let mut actions=crate::ai_chat_ui::child(ui,Rect::from_min_size(pos2(r.right()-action_width,r.top()+4.),vec2(action_width,30.)),"file-actions");
                actions.horizontal(|ui|{
                    ui.spacing_mut().item_spacing.x=6.;
                    if record.active(){let stopping=t.cancelling(record.id);if look::icon_button(ui,look::Icon::Close,!stopping,false,if stopping{"Cancelling…"}else{"Cancel transfer"}).clicked()&&!preview{t.cancel(record.id);}}
                    else{
                        if record.state==State::Complete{if look::icon_button(ui,look::Icon::Open,true,false,"Open file").clicked()&&!preview{if let Some(path)=record.path.as_ref(){t.error=if crate::platform::open_path(path){String::new()}else{"Couldn't open this file. It may have been moved or removed.".into()};}}}
                        let more=look::icon_button(ui,look::Icon::More,true,false,"File actions");egui::Popup::menu(&more).show(|ui|{
                            ui.set_max_width(320.);
                            if let Some(path)=record.path.as_ref(){
                                if ui.button("Show folder").clicked()&&!preview{if let Some(folder)=path.parent(){t.error=if crate::platform::open_path(folder){String::new()}else{"Couldn't open this folder.".into()};}ui.close();}
                                if ui.button("Move to…").clicked()&&!preview{ui.close();if let Some(folder)=rfd::FileDialog::new().set_title("Move file to folder").pick_folder(){t.copy(path.clone(),folder,true);}}
                                if ui.button("Add to file shelf").clicked()&&!preview{shelf=Some(path.clone());ui.close();}
                            }
                            if !record.error.is_empty(){ui.separator();ui.add(egui::Label::new(RichText::new(&record.error).size(13.).color(Color32::from_rgb(220,172,111))).wrap());}
                        });
                    }
                });
                if record.active(){
                    let bar=Rect::from_min_size(r.min+vec2(50.,42.),vec2((r.width()-50.).max(1.),3.));let reduced=ui.ctx().data(|d|d.get_temp::<bool>(egui::Id::new("reduce-motion")).unwrap_or(false));
                    ui.painter().rect_filled(bar,2,Color32::from_gray(30));
                    if let Some(f)=record.fraction(){let f=if reduced{f}else{ui.ctx().animate_value_with_time(ui.id().with("byte-progress"),f,0.12)};ui.painter().rect_filled(Rect::from_min_size(bar.min,vec2(bar.width()*f,bar.height())),2,look::ACCENT);}
                    else if record.state==State::Running{let f=if reduced{0.35}else{((ui.input(|i|i.time) as f32)*0.45).fract()};let w=(bar.width()*0.22).max(10.);let x=bar.left()+(bar.width()-w)*f;ui.painter().rect_filled(Rect::from_min_size(pos2(x,bar.top()),vec2(w,3.)),2,look::ACCENT);if !reduced{ui.ctx().request_repaint_after(std::time::Duration::from_millis(32));}}
                    let detail=record.detail();let rate=t.live_detail(record.id);let detail_rect=Rect::from_min_max(r.min+vec2(50.,54.),pos2(r.right(),r.top()+78.));
                    if let Some(rate)=rate{let half=detail_rect.width()*0.47;look::label(ui,Rect::from_min_size(detail_rect.min,vec2(half,24.)),&detail,12.,look::MUTED);look::label(ui,Rect::from_min_max(detail_rect.min+vec2(half+10.,0.),detail_rect.max),&rate,12.,look::MUTED);}else{look::label(ui,detail_rect,&detail,12.,look::MUTED);}
                }else{
                    let warning=!record.error.is_empty();let detail=if record.state==State::Complete&&warning{format!("{} · Source kept",record.detail())}else if record.state==State::Complete{format!("{} · {}",record.kind,record.detail())}else{record.detail()};
                    let detail_rect=Rect::from_min_max(r.min+vec2(50.,32.),pos2(r.right()-4.,r.top()+56.));look::label(ui,detail_rect,&detail,12.,if warning{Color32::from_rgb(220,172,111)}else{look::MUTED});
                    if warning{ui.interact(detail_rect,ui.id().with("transfer-explanation"),egui::Sense::hover()).on_hover_text(&record.error);}
                }
                ui.painter().line_segment([r.left_bottom()+vec2(50.,-1.),r.right_bottom()-vec2(0.,1.)],egui::Stroke::new(1_f32,Color32::from_gray(23)));
            });
        }
    });
    ui.advance_cursor_after_rect(bounds);
    shelf
}
