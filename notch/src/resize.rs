use crate::model::Settings;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Target {
    Compact,
    Panel,
}
#[derive(Clone, Copy, Debug)]
pub enum Edge {
    Left,
    Right,
    Bottom,
    BottomLeft,
    BottomRight,
}
pub fn hit_test(rect: egui::Rect, point: egui::Pos2) -> Option<Edge> {
    if !rect.expand(4.0).contains(point) || point.y < rect.top() + 10.0 {
        return None;
    }
    if point.y >= rect.bottom() - 13.0 {
        if point.x <= rect.left() + 18.0 {
            return Some(Edge::BottomLeft);
        }
        if point.x >= rect.right() - 18.0 {
            return Some(Edge::BottomRight);
        }
        if point.y >= rect.bottom() - 7.0 {
            return Some(Edge::Bottom);
        }
    }
    if point.x <= rect.left() + 6.0 {
        return Some(Edge::Left);
    }
    if point.x >= rect.right() - 6.0 {
        return Some(Edge::Right);
    }
    None
}
pub struct Drag {
    pub target: Target,
    pub edge: Edge,
    origin: [f32; 2],
    size: [f32; 2],
    before: Settings,
    manual_height: bool,
}
impl Drag {
    pub fn new(
        target: Target,
        edge: Edge,
        origin: [f32; 2],
        size: [f32; 2],
        settings: &Settings,
    ) -> Self {
        Self {
            target,
            edge,
            origin,
            size,
            before: settings.clone(),
            manual_height: false,
        }
    }
    pub fn update(&mut self, settings: &mut Settings, pointer: [f32; 2], screen: [f32; 2]) {
        if !pointer.iter().chain(screen.iter()).all(|n| n.is_finite()) {
            return;
        }
        let dx = pointer[0] - self.origin[0];
        let dy = pointer[1] - self.origin[1];
        let horizontal = !matches!(self.edge, Edge::Bottom);
        let vertical = !matches!(self.edge, Edge::Left | Edge::Right);
        let direction = if matches!(self.edge, Edge::Left | Edge::BottomLeft) {
            -1.0
        } else {
            1.0
        };
        let (min_w, max_w, min_h, max_h) = match self.target {
            Target::Compact => (180.0_f32, 420.0_f32, 28.0_f32, 72.0_f32),
            Target::Panel => (480.0, 1400.0, 220.0, 700.0),
        };
        let max_w = max_w.min((screen[0] - 24.0).max(1.0));
        let max_h = max_h.min((screen[1] - 28.0).max(1.0));
        let width = (self.size[0] + direction * dx * 2.0)
            .clamp(min_w.min(max_w), max_w)
            .round() as u32;
        let height = (self.size[1] + dy).clamp(min_h.min(max_h), max_h).round() as u32;
        self.manual_height |= vertical && dy.abs() >= 1.0;
        match self.target {
            Target::Compact => {
                if horizontal {
                    settings.compact_width = width;
                }
                if vertical {
                    settings.compact_height = height;
                }
            }
            Target::Panel => {
                if horizontal {
                    settings.panel_width = width;
                }
                if self.manual_height {
                    settings.auto_panel_height = false;
                    settings.panel_height = height;
                }
            }
        }
        settings.normalize();
    }
    pub fn cancel(self, settings: &mut Settings) {
        settings.compact_width = self.before.compact_width;
        settings.compact_height = self.before.compact_height;
        settings.panel_width = self.before.panel_width;
        settings.panel_height = self.before.panel_height;
        settings.auto_panel_height = self.before.auto_panel_height;
        settings.reveal_width = self.before.reveal_width;
        settings.reveal_height = self.before.reveal_height;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn centered_edges_follow_the_cursor_without_cumulative_drift() {
        let mut s = Settings::default();
        let mut drag = Drag::new(
            Target::Panel,
            Edge::Right,
            [800.0, 400.0],
            [548.0, 390.0],
            &s,
        );
        for _ in 0..100 {
            drag.update(&mut s, [850.0, 400.0], [1280.0, 720.0]);
        }
        assert_eq!(s.panel_width, 648);
        assert!(s.auto_panel_height);
        drag.update(&mut s, [800.0, 400.0], [1280.0, 720.0]);
        assert_eq!(s.panel_width, 548);
    }
    #[test]
    fn vertical_drag_starts_from_the_visible_height_and_can_be_cancelled() {
        let mut s = Settings::default();
        let mut drag = Drag::new(
            Target::Panel,
            Edge::BottomRight,
            [800.0, 450.0],
            [548.0, 450.0],
            &s,
        );
        drag.update(&mut s, [825.0, 480.0], [1280.0, 720.0]);
        assert_eq!((s.panel_width, s.panel_height), (598, 480));
        assert!(!s.auto_panel_height);
        s.clock_seconds = true;
        drag.cancel(&mut s);
        assert_eq!((s.panel_width, s.panel_height), (548, 390));
        assert!(s.auto_panel_height && s.clock_seconds);
    }
    #[test]
    fn compact_and_small_screen_limits_are_safe_for_extreme_drags() {
        let mut s = Settings::default();
        let mut drag = Drag::new(
            Target::Compact,
            Edge::BottomLeft,
            [400.0, 38.0],
            [252.0, 38.0],
            &s,
        );
        drag.update(&mut s, [-10000.0, 10000.0], [1280.0, 720.0]);
        assert_eq!((s.compact_width, s.compact_height), (420, 72));
        drag.update(&mut s, [10000.0, -10000.0], [1280.0, 720.0]);
        assert_eq!((s.compact_width, s.compact_height), (180, 28));
        let mut drag = Drag::new(
            Target::Panel,
            Edge::BottomRight,
            [0.0, 0.0],
            [300.0, 160.0],
            &s,
        );
        drag.update(&mut s, [-900.0, -900.0], [320.0, 180.0]);
        assert!(s.panel_width >= 480 && s.panel_height >= 220);
        drag.update(&mut s, [f32::NAN, 1.0], [320.0, 180.0]);
        assert!(s.panel_width >= 480);
    }
}
