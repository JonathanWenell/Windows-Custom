//! Small native-size motion details. No text scaling, blur or per-frame I/O.
use egui::{Align, Align2, Color32, FontId, Id, Pos2, Rect, Stroke, StrokeKind, Ui, pos2, vec2};
#[derive(Clone)]
struct Glyph {
    current: char,
    previous: char,
    started: f64,
}
#[derive(Clone, Default)]
struct Digits {
    text: String,
    glyphs: Vec<Glyph>,
    last_seen: f64,
}
impl Digits {
    fn update(&mut self, text: &str, now: f64, animate: bool, fast_tail: usize) {
        let reset = self.glyphs.len() != text.chars().count() || now - self.last_seen > 1.25;
        if reset {
            self.glyphs = text
                .chars()
                .map(|c| Glyph {
                    current: c,
                    previous: c,
                    started: now - 1.0,
                })
                .collect();
        } else if self.text != text {
            let count = self.glyphs.len();
            for (index, (glyph, c)) in self.glyphs.iter_mut().zip(text.chars()).enumerate() {
                if glyph.current != c {
                    glyph.previous = if animate && index + fast_tail < count && c.is_ascii_digit() {
                        glyph.current
                    } else {
                        c
                    };
                    glyph.current = c;
                    glyph.started = now;
                }
            }
        }
        if !animate {
            for glyph in &mut self.glyphs {
                glyph.previous = glyph.current;
            }
        }
        self.text = text.to_owned();
        self.last_seen = now;
    }
    fn progress(glyph: &Glyph, now: f64) -> f32 {
        if glyph.previous == glyph.current {
            1.0
        } else {
            let t = ((now - glyph.started) / 0.18).clamp(0.0, 1.0) as f32;
            1.0 - (1.0 - t).powi(3)
        }
    }
}
#[allow(clippy::too_many_arguments)]
pub fn time(
    ui: &Ui,
    id: Id,
    at: Pos2,
    align: Align,
    text: &str,
    font: FontId,
    color: Color32,
    animate: bool,
    fast_tail: usize,
) {
    let now = ui.input(|i| i.time);
    let mut state = ui
        .ctx()
        .data(|d| d.get_temp::<Digits>(id))
        .unwrap_or_default();
    state.update(text, now, animate, fast_tail);
    let zero = ui
        .painter()
        .layout_no_wrap("0".into(), font.clone(), color)
        .size();
    let advances: Vec<_> = state
        .glyphs
        .iter()
        .map(|g| {
            if g.current.is_ascii_digit() {
                zero.x
            } else if g.current == ':' {
                zero.x * 0.48
            } else if g.current == '.' {
                zero.x * 0.44
            } else {
                ui.painter()
                    .layout_no_wrap(g.current.to_string(), font.clone(), color)
                    .size()
                    .x
            }
        })
        .collect();
    let width: f32 = advances.iter().sum();
    let mut x = match align {
        Align::Min => at.x,
        Align::Center => at.x - width * 0.5,
        Align::Max => at.x - width,
    };
    let ppp = ui.ctx().pixels_per_point();
    let y = crate::render::snap(at.y, ppp);
    for (glyph, advance) in state.glyphs.iter().zip(advances) {
        let center = pos2(crate::render::snap(x + advance * 0.5, ppp), y);
        let progress = Digits::progress(glyph, now);
        if progress < 1.0 {
            let height = zero.y + 2.0;
            let clip = Rect::from_center_size(center, vec2(advance + 3.0, height))
                .intersect(ui.clip_rect());
            let painter = ui.painter().with_clip_rect(clip);
            painter.text(
                center - vec2(0.0, crate::render::snap(height * progress, ppp)),
                Align2::CENTER_CENTER,
                glyph.previous,
                font.clone(),
                color,
            );
            painter.text(
                center + vec2(0.0, crate::render::snap(height * (1.0 - progress), ppp)),
                Align2::CENTER_CENTER,
                glyph.current,
                font.clone(),
                color,
            );
            ui.ctx().request_repaint();
        } else {
            ui.painter().text(
                center,
                Align2::CENTER_CENTER,
                glyph.current,
                font.clone(),
                color,
            );
        }
        x += advance;
    }
    ui.ctx().data_mut(|d| d.insert_temp(id, state));
}
pub fn focus(ui: &Ui, response: &egui::Response, radius: f32) {
    if response.has_focus() && ui.is_enabled() {
        ui.painter().rect_stroke(
            response.rect.shrink(0.75),
            radius,
            Stroke::new(1.0_f32, Color32::from_white_alpha(100)),
            StrokeKind::Inside,
        );
    }
}
pub fn hover(ui: &Ui, response: &egui::Response, enabled: bool) -> f32 {
    let reduced = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(Id::new("reduce-motion")))
        .unwrap_or(false);
    ui.ctx().animate_bool_with_time(
        response.id.with("polish-hover"),
        enabled && response.hovered(),
        if reduced { 0.0 } else { 0.11 },
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ticking_only_rolls_changed_digits_and_never_resizes_or_moves_punctuation() {
        let mut state = Digits::default();
        state.update("15:00", 0.0, true, 0);
        state.update("15:00", 0.99, true, 0);
        state.update("14:59", 1.0, true, 0);
        assert_eq!(Digits::progress(&state.glyphs[0], 1.0), 1.0);
        assert_eq!(state.glyphs[2].current, ':');
        assert_eq!(Digits::progress(&state.glyphs[2], 1.0), 1.0);
        assert_eq!(Digits::progress(&state.glyphs[4], 1.0), 0.0);
        assert!(Digits::progress(&state.glyphs[4], 1.09) > 0.5);
        assert_eq!(Digits::progress(&state.glyphs[4], 1.2), 1.0);
    }
    #[test]
    fn reduced_motion_hidden_updates_and_stopwatch_hundredths_stay_quiet() {
        let mut state = Digits::default();
        state.update("15:00", 0.0, true, 0);
        state.update("14:59", 3.0, true, 0);
        assert!(state.glyphs.iter().all(|g| Digits::progress(g, 3.0) == 1.0));
        state.update("14:58", 3.1, false, 0);
        assert!(state.glyphs.iter().all(|g| Digits::progress(g, 3.1) == 1.0));
        state.update("0:01.12", 3.2, true, 2);
        state.update("0:01.15", 3.23, true, 2);
        assert_eq!(Digits::progress(state.glyphs.last().unwrap(), 3.23), 1.0);
    }
}
