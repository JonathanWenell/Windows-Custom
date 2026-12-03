use crate::model::Settings;

pub struct NotchLayout {
    pub compact: [f32; 2],
    pub expanded: [f32; 2],
    pub viewport: [f32; 2],
    pub reveal: [f32; 2],
    pub y: f32,
}
impl NotchLayout {
    pub fn with_compact(
        settings: &Settings,
        natural_height: f32,
        screen: [f32; 2],
        needed: f32,
    ) -> Self {
        let mut layout = Self::new(settings, natural_height.min(700.0), screen);
        layout.compact[0] = (settings.compact_width as f32)
            .max(needed)
            .min((screen[0] - 24.0).max(1.0));
        layout.expanded[0] =
            layout.expanded[0].max((layout.compact[0] + 24.0).min((screen[0] - 24.0).max(1.0)));
        layout.reveal[0] = layout.reveal[0].max(layout.compact[0]);
        layout
    }
    /// Keep the native OpenGL surface and pointer origin fixed while the visible shell changes.
    pub fn viewport(screen: [f32; 2]) -> [f32; 2] {
        let width = 1400.0_f32.min((screen[0] - 24.0).max(1.0));
        let height = 700.0_f32.min((screen[1] - 28.0).max(1.0));
        [width + 20.0, height + 28.0]
    }
    pub fn new(settings: &Settings, natural_height: f32, screen: [f32; 2]) -> Self {
        let max_width = (screen[0] - 24.0).max(1.0);
        let max_height = (screen[1] - 28.0).max(1.0);
        let width = (settings.panel_width as f32).min(max_width);
        let height = if settings.auto_panel_height {
            natural_height
        } else {
            settings.panel_height as f32
        }
        .min(max_height);
        let compact = [
            (settings.compact_width as f32).min((width - 24.0).max(1.0)),
            (settings.compact_height as f32).min(max_height),
        ];
        let y = if settings.floating { 8.0 } else { 0.0 };
        Self {
            compact,
            expanded: [width, height],
            viewport: Self::viewport(screen),
            reveal: [
                (settings.reveal_width as f32)
                    .max(compact[0])
                    .min(screen[0]),
                (settings.reveal_height as f32)
                    .max(compact[1] + y)
                    .min(screen[1]),
            ],
            y,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compact_content_can_widen_beyond_saved_minimum_without_recreating_the_surface() {
        let mut s = Settings::default();
        s.compact_width = 180;
        for screen in [[1920., 1080.], [600., 720.]] {
            let l = NotchLayout::with_compact(&s, 470., screen, 620.);
            assert_eq!(l.compact[0], 620_f32.min(screen[0] - 24.));
            assert!(l.reveal[0] >= l.compact[0]);
            assert!(l.expanded[0] >= l.compact[0]);
            assert_eq!(l.viewport, NotchLayout::viewport(screen));
        }
    }
    #[test]
    fn width_changes_reflow_the_panel_without_changing_text_or_automatic_height() {
        let mut settings = Settings::default();
        for width in [480, 548, 615, 900] {
            settings.panel_width = width;
            let layout = NotchLayout::new(&settings, 470.0, [1920.0, 1080.0]);
            assert_eq!(layout.expanded, [width as f32, 470.0]);
            assert!(layout.expanded[1] + layout.y <= layout.viewport[1]);
        }
    }
    #[test]
    fn resizing_and_switching_views_never_resize_the_native_surface() {
        let mut settings = Settings::default();
        for screen in [[1280.0, 720.0], [800.0, 600.0], [2560.0, 1440.0]] {
            let viewport = NotchLayout::viewport(screen);
            for width in [480, 548, 740, 900] {
                for height in [220, 390, 700] {
                    for auto in [true, false] {
                        settings.panel_width = width;
                        settings.panel_height = height;
                        settings.auto_panel_height = auto;
                        for natural in [246.0, 330.0, 470.0] {
                            let layout = NotchLayout::new(&settings, natural, screen);
                            assert_eq!(layout.viewport, viewport);
                            assert!(layout.expanded[0] + 20.0 <= viewport[0]);
                            assert!(layout.expanded[1] + layout.y <= viewport[1]);
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn attached_compact_notch_is_flush_with_the_top() {
        let s = Settings::default();
        assert_eq!(NotchLayout::new(&s, 222.0, [1280.0, 720.0]).y, 0.0);
        let mut floating = s;
        floating.floating = true;
        assert_eq!(NotchLayout::new(&floating, 222.0, [1280.0, 720.0]).y, 8.0);
    }
    #[test]
    fn independent_sizes_and_hidden_reveal_area_remain_reachable() {
        let mut s = Settings::default();
        s.compact_width = 400;
        s.compact_height = 64;
        s.panel_width = 800;
        s.panel_height = 600;
        s.auto_panel_height = false;
        s.reveal_width = 180;
        s.reveal_height = 12;
        let l = NotchLayout::new(&s, 222.0, [1280.0, 720.0]);
        assert_eq!(l.compact, [400.0, 64.0]);
        assert_eq!(l.expanded, [800.0, 600.0]);
        assert!(l.reveal[0] >= l.compact[0] && l.reveal[1] >= l.compact[1]);
    }
    #[test]
    fn large_saved_sizes_fit_a_smaller_monitor() {
        let mut s = Settings::default();
        s.panel_width = 900;
        s.panel_height = 700;
        s.auto_panel_height = false;
        let l = NotchLayout::new(&s, 450.0, [800.0, 600.0]);
        assert!(l.viewport[0] <= 800.0 && l.viewport[1] <= 600.0);
        assert!(l.expanded[0] < 800.0 && l.expanded[1] < 600.0);
    }
}
