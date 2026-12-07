//! Quiet, native controls shared by the small utility pages.
use egui::{Color32, FontId, Rect, Response, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
pub const TEXT: Color32 = Color32::from_rgb(234, 234, 238);
pub const MUTED: Color32 = Color32::from_rgb(154, 154, 162);
pub const ACCENT: Color32 = Color32::from_rgb(138, 220, 159);
#[derive(Clone, Copy)]
pub enum Icon {
    Plus,
    More,
    Back,
    Pin,
    Close,
    Folder,
    Open,
    Download,
    Refresh,
    Note,
    Check,
    Calendar,
}
pub fn draw(ui: &Ui, r: Rect, icon: Icon, color: Color32) {
    let c = r.center();
    let p = ui.painter();
    let s = Stroke::new(1.45_f32, color);
    let line = |a: egui::Vec2, b: egui::Vec2| {
        p.line_segment([c + a, c + b], s);
    };
    match icon {
        Icon::Plus => {
            line(vec2(-5., 0.), vec2(5., 0.));
            line(vec2(0., -5.), vec2(0., 5.));
        }
        Icon::More => {
            for x in [-5., 0., 5.] {
                p.circle_filled(c + vec2(x, 0.), 1.35, color);
            }
        }
        Icon::Back => {
            line(vec2(4., 0.), vec2(-4., 0.));
            line(vec2(0., -4.), vec2(-4., 0.));
            line(vec2(-4., 0.), vec2(0., 4.));
        }
        Icon::Close => {
            line(vec2(-4., -4.), vec2(4., 4.));
            line(vec2(-4., 4.), vec2(4., -4.));
        }
        Icon::Pin => {
            line(vec2(-3., -6.), vec2(4., -6.));
            line(vec2(-2., -6.), vec2(-2., 0.));
            line(vec2(3., -6.), vec2(3., 0.));
            line(vec2(-2., 0.), vec2(-5., 3.));
            line(vec2(-5., 3.), vec2(6., 3.));
            line(vec2(3., 0.), vec2(6., 3.));
            line(vec2(0.5, 3.), vec2(0.5, 8.));
        }
        Icon::Folder => {
            p.rect_stroke(
                Rect::from_center_size(c + vec2(0., 1.), vec2(16., 11.)),
                2,
                s,
                StrokeKind::Inside,
            );
            line(vec2(-7., -4.), vec2(-7., -7.));
            line(vec2(-7., -7.), vec2(-1., -7.));
            line(vec2(-1., -7.), vec2(2., -4.));
        }
        Icon::Open => {
            line(vec2(-2., -4.), vec2(-8., -4.));
            line(vec2(-8., -4.), vec2(-8., 8.));
            line(vec2(-8., 8.), vec2(4., 8.));
            line(vec2(4., 8.), vec2(4., 3.));
            line(vec2(-1., 1.), vec2(7., -7.));
            line(vec2(1., -7.), vec2(7., -7.));
            line(vec2(7., -7.), vec2(7., -1.));
        }
        Icon::Download => {
            line(vec2(0., -7.), vec2(0., 4.));
            line(vec2(-4., 0.), vec2(0., 4.));
            line(vec2(0., 4.), vec2(4., 0.));
            line(vec2(-7., 4.), vec2(-7., 8.));
            line(vec2(-7., 8.), vec2(7., 8.));
            line(vec2(7., 8.), vec2(7., 4.));
        }
        Icon::Refresh => {
            let points = (0..=24)
                .map(|i| {
                    let a = 0.4 + i as f32 * 0.23;
                    c + vec2(a.cos(), a.sin()) * 6.
                })
                .collect();
            p.add(egui::Shape::line(points, s));
            line(vec2(6., -2.), vec2(6., 3.));
            line(vec2(6., 3.), vec2(1., 3.));
        }
        Icon::Note => {
            p.rect_stroke(
                Rect::from_center_size(c, vec2(14., 17.)),
                2,
                s,
                StrokeKind::Inside,
            );
            for y in [-3., 1., 5.] {
                line(vec2(-3., y), vec2(3., y));
            }
        }
        Icon::Check => {
            line(vec2(-5., 0.), vec2(-1., 4.));
            line(vec2(-1., 4.), vec2(6., -5.));
        }
        Icon::Calendar => {
            p.rect_stroke(
                Rect::from_center_size(c + vec2(0., 1.), vec2(16., 15.)),
                3,
                s,
                StrokeKind::Inside,
            );
            line(vec2(-7., -2.), vec2(7., -2.));
            for x in [-4., 4.] {
                line(vec2(x, -8.), vec2(x, -4.));
            }
            for x in [-4., 0., 4.] {
                p.circle_filled(c + vec2(x, 3.), 1., color);
            }
        }
    }
}
pub fn icon_button(ui: &mut Ui, icon: Icon, enabled: bool, selected: bool, hint: &str) -> Response {
    let (r, response) = ui.allocate_exact_size(
        vec2(30., 30.),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    if selected || (enabled && response.hovered()) {
        ui.painter().rect_filled(
            r.shrink(1.),
            7,
            Color32::from_gray(if response.is_pointer_button_down_on() {
                37
            } else {
                23
            }),
        );
    }
    draw(
        ui,
        r,
        icon,
        if !enabled {
            Color32::from_gray(72)
        } else if selected {
            ACCENT
        } else {
            TEXT
        },
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, hint));
    crate::polish::focus(ui, &response, 7.);
    response.on_hover_text(hint)
}
pub fn rule(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.), Sense::hover());
    ui.painter().rect_filled(r, 0, Color32::from_gray(27));
}
pub fn label(ui: &Ui, r: Rect, text: &str, size: f32, color: Color32) {
    let mut job =
        egui::text::LayoutJob::simple_singleline(text.into(), FontId::proportional(size), color);
    job.wrap.max_width = r.width().max(1.);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(
        pos2(r.left(), r.center().y - galley.size().y * 0.5),
        galley,
        color,
    );
}
pub fn section(ui: &mut Ui, title: &str, count: usize) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(title).size(12.).color(MUTED));
        if count > 0 {
            ui.label(
                egui::RichText::new(count.to_string())
                    .size(12.)
                    .color(Color32::from_gray(113)),
            );
        }
    });
    ui.add_space(5.);
}
pub fn empty(ui: &mut Ui, r: Rect, icon: Icon, title: &str, hint: &str) {
    let c = pos2(r.center().x, r.top() + r.height().min(260.) * 0.42);
    draw(
        ui,
        Rect::from_center_size(c - vec2(0., 22.), vec2(30., 30.)),
        icon,
        Color32::from_gray(100),
    );
    ui.painter().text(
        c + vec2(0., 10.),
        egui::Align2::CENTER_CENTER,
        title,
        FontId::proportional(17.),
        TEXT,
    );
    ui.painter().text(
        c + vec2(0., 36.),
        egui::Align2::CENTER_CENTER,
        hint,
        FontId::proportional(12.),
        MUTED,
    );
}
