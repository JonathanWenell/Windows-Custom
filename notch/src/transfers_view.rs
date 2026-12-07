use crate::transfers::{State, Transfers};
use egui::{Color32, RichText, vec2};
use std::path::PathBuf;
pub fn show(ui: &mut egui::Ui, transfers: &mut Transfers, preview: bool) -> Option<PathBuf> {
    if ui.available_height() < 300. {
        return egui::ScrollArea::vertical()
            .id_salt("transfers-short-pane")
            .max_height(ui.available_height().max(0.))
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                let (r, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 430.), egui::Sense::hover());
                let mut body = crate::ai_chat_ui::child(ui, r, "transfers-short-body");
                show(&mut body, transfers, preview)
            })
            .inner;
    }
    let bounds = ui.available_rect_before_wrap();
    let mut shelf = None;
    ui.visuals_mut().widgets.inactive.corner_radius = egui::CornerRadius::same(7);
    ui.visuals_mut().widgets.hovered.corner_radius = egui::CornerRadius::same(7);
    ui.visuals_mut().widgets.active.corner_radius = egui::CornerRadius::same(7);
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Transfers").size(18.).strong());
        if ui
            .add_enabled(!transfers.readonly, egui::Button::new("Download…"))
            .clicked()
        {
            transfers.adding = !transfers.adding;
        }
        if ui
            .add_enabled(!transfers.readonly, egui::Button::new("Copy files…"))
            .clicked()
            && !preview
        {
            if let Some(files) = rfd::FileDialog::new().pick_files() {
                if let Some(folder) = rfd::FileDialog::new()
                    .set_title("Copy to folder")
                    .pick_folder()
                {
                    transfers.folder = Some(folder.clone());
                    for file in files {
                        if !transfers.copy(file, folder.clone(), false) {
                            break;
                        }
                    }
                }
            }
        }
        if ui
            .add_enabled(
                !transfers.readonly && transfers.records.iter().any(|r| !r.active()),
                egui::Button::new("Clear finished"),
            )
            .on_hover_text("Remove history; files are kept")
            .clicked()
            && !preview
        {
            transfers.clear_finished();
        }
    });
    ui.add_space(5.);
    if transfers.adding {
        ui.add(
            egui::TextEdit::singleline(&mut transfers.url)
                .hint_text("HTTP or HTTPS download link")
                .char_limit(8192)
                .desired_width((ui.available_width() - 12.).max(40.))
                .margin(vec2(6., 5.)),
        );
        ui.horizontal_wrapped(|ui| {
            if ui.button("Save to…").clicked() && !preview {
                if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                    transfers.folder = Some(folder)
                }
            }
            if let Some(folder) = &transfers.folder {
                ui.add(
                    egui::Label::new(
                        RichText::new(
                            folder
                                .file_name()
                                .unwrap_or(folder.as_os_str())
                                .to_string_lossy(),
                        )
                        .size(12.)
                        .color(Color32::from_gray(165)),
                    )
                    .truncate(),
                )
                .on_hover_text(folder.display().to_string());
            }
            if ui
                .add_enabled(
                    !transfers.url.trim().is_empty() && transfers.folder.is_some(),
                    egui::Button::new("Download"),
                )
                .clicked()
                && !preview
            {
                transfers.download();
            }
            if ui.button("Cancel").clicked() {
                use zeroize::Zeroize;
                transfers.url.zeroize();
                transfers.adding = false;
            }
        });
        ui.add_space(6.);
    }
    if !transfers.error.is_empty() {
        ui.add(
            egui::Label::new(
                RichText::new(&transfers.error)
                    .size(12.)
                    .color(Color32::from_rgb(220, 172, 111)),
            )
            .wrap(),
        );
    }
    let rect = ui.available_rect_before_wrap();
    let mut pane = crate::ai_chat_ui::child(ui, rect, "transfers-list");
    egui::ScrollArea::vertical()
        .id_salt("transfer-scroll")
        .max_height(rect.height().max(0.))
        .min_scrolled_height(0.)
        .auto_shrink([false, false])
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .show(&mut pane, |ui| {
            if transfers.records.is_empty() {
                ui.add_space(28.);
                ui.label(
                    RichText::new("Downloads and file copies you start in Notch appear here.")
                        .size(14.)
                        .color(Color32::from_gray(165)),
                );
            }
            let records = transfers.records.clone();
            for record in records {
                ui.push_id(record.id, |ui| {
                    ui.add_space(8.);
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::Label::new(RichText::new(&record.name).size(15.).strong())
                                .truncate(),
                        );
                    });
                    if record.active() {
                        let reduced=ui.ctx().data(|d|d.get_temp::<bool>(egui::Id::new("reduce-motion")).unwrap_or(false));
                        let fraction=record.fraction().map(|n|if reduced{n}else{ui.ctx().animate_value_with_time(ui.id().with("byte-progress"),n,0.12)}).unwrap_or(0.);
                        let bar = egui::ProgressBar::new(fraction)
                            .desired_height(3.)
                            .animate(!reduced && record.state == State::Running && record.total.is_none())
                            .fill(Color32::from_rgb(138, 220, 159));
                        ui.add(bar);
                    }
                    ui.horizontal_wrapped(|ui| {
                        let mut detail=format!("{} · {}",record.kind,record.detail());
                        if let Some(rate)=transfers.live_detail(record.id){detail.push_str(" · ");detail.push_str(&rate);}
                        ui.add(
                            egui::Label::new(
                                RichText::new(detail)
                                    .size(12.)
                                    .color(if record.state == State::Failed {
                                        Color32::from_rgb(220, 172, 111)
                                    } else {
                                        Color32::from_gray(160)
                                    }),
                            )
                            .wrap(),
                        );
                        if record.active() {
                            let cancelling = transfers.cancelling(record.id);
                            if ui
                                .add_enabled(
                                    !cancelling,
                                    egui::Button::new(if cancelling {
                                        "Cancelling…"
                                    } else {
                                        "Cancel"
                                    }),
                                )
                                .clicked()
                                && !preview
                            {
                                transfers.cancel(record.id);
                            }
                        } else if record.state == State::Complete {
                            if let Some(path) = record.path.as_ref() {
                                if ui.button("Open").clicked() && !preview {
                                    transfers.error=if crate::platform::open_path(&path){String::new()}else{"Couldn't open this file. It may have been moved or removed.".into()};
                                }
                                if ui.button("Folder").clicked() && !preview {
                                    if let Some(folder) = path.parent() {
                                        transfers.error=if crate::platform::open_path(folder){String::new()}else{"Couldn't open this folder.".into()};
                                    }
                                }
                                if ui.button("Move…").clicked() && !preview {
                                    if let Some(folder) = rfd::FileDialog::new()
                                        .set_title("Move finished file to folder")
                                        .pick_folder()
                                    {
                                        transfers.copy(path.clone(), folder, true);
                                    }
                                }
                                if ui.button("Add to shelf").clicked() && !preview {
                                    shelf = Some(path.clone());
                                }
                            }
                        }
                    });
                    if record.state==State::Complete && !record.error.is_empty(){ui.add(egui::Label::new(RichText::new(&record.error).size(12.).color(Color32::from_rgb(220,172,111))).wrap());}
                    ui.add_space(12.);
                    ui.separator();
                });
            }
        });
    ui.advance_cursor_after_rect(bounds);
    shelf
}
