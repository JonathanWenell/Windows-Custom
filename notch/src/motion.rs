/// A critically damped spring with an exact time-step solution.
/// Retargeting preserves the current position and velocity, including mid-flight reversals.
#[derive(Clone, Copy, Debug)]
pub struct Spring {
    pub value: f32,
    pub velocity: f32,
}
impl Spring {
    pub fn new(value: f32) -> Self {
        Self {
            value,
            velocity: 0.0,
        }
    }
    pub fn snap(&mut self, value: f32) {
        self.value = value;
        self.velocity = 0.0;
    }
    pub fn advance(&mut self, target: f32, dt: f32, omega: f32) {
        let dt = dt.clamp(0.0, 0.25);
        let distance = self.value - target;
        let decay = (-omega * dt).exp();
        let term = (self.velocity + omega * distance) * dt;
        self.value = target + (distance + term) * decay;
        self.velocity = (self.velocity - omega * term) * decay;
        if (self.value - target).abs() < 0.015 && self.velocity.abs() < 0.15 {
            self.snap(target);
        }
    }
    pub fn active(&self, target: f32) -> bool {
        (self.value - target).abs() > 0.001 || self.velocity.abs() > 0.001
    }
}

pub struct PanelMotion {
    pub width: Spring,
    pub height: Spring,
    pub reveal: Spring,
    pub expansion: Spring,
}
impl PanelMotion {
    pub fn new() -> Self {
        Self {
            width: Spring::new(252.0),
            height: Spring::new(38.0),
            reveal: Spring::new(0.0),
            expansion: Spring::new(0.0),
        }
    }
    pub fn step(
        &mut self,
        width: f32,
        height: f32,
        visible: bool,
        expanded: bool,
        dt: f32,
        instant: bool,
    ) -> bool {
        let reveal = if visible { 1.0 } else { 0.0 };
        let expansion = if expanded { 1.0 } else { 0.0 };
        if instant {
            self.width.snap(width);
            self.height.snap(height);
            self.reveal.snap(reveal);
            self.expansion.snap(expansion);
        } else {
            self.width.advance(width, dt, 38.0);
            self.height.advance(height, dt, 38.0);
            self.reveal
                .advance(reveal, dt, if visible { 35.0 } else { 48.0 });
            self.expansion.advance(expansion, dt, 32.0);
        }
        self.width.active(width)
            || self.height.active(height)
            || self.reveal.active(reveal)
            || self.expansion.active(expansion)
    }

    /// Hand off between native-size layouts without compositing two sets of text.
    /// The geometry still follows the interruptible spring; glyphs never scale.
    pub fn content_opacities(&self) -> (f32, f32) {
        let progress = self.expansion.value.clamp(0.0, 1.0);
        if progress < 0.72 {
            (1.0 - 0.15 * ((progress - 0.62) / 0.10).clamp(0.0, 1.0), 0.0)
        } else {
            (
                0.0,
                0.85 + 0.15 * ((progress - 0.72) / 0.18).clamp(0.0, 1.0),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn opening_converges_without_overshoot() {
        let mut spring = Spring::new(252.0);
        let mut last = spring.value;
        for _ in 0..60 {
            spring.advance(548.0, 1.0 / 120.0, 38.0);
            assert!(spring.value >= last - 0.001 && spring.value <= 548.001);
            last = spring.value;
        }
        assert!(!spring.active(548.0));
    }
    #[test]
    fn frame_rates_produce_the_same_motion() {
        let mut a = Spring::new(0.0);
        let mut b = a;
        for _ in 0..12 {
            a.advance(1.0, 1.0 / 60.0, 35.0);
        }
        for _ in 0..24 {
            b.advance(1.0, 1.0 / 120.0, 35.0);
        }
        assert!((a.value - b.value).abs() < 0.0001);
    }
    #[test]
    fn reversing_keeps_position_and_velocity_continuous() {
        let mut spring = Spring::new(252.0);
        spring.advance(548.0, 0.05, 38.0);
        let position = spring.value;
        let velocity = spring.velocity;
        spring.advance(252.0, 0.0, 38.0);
        assert_eq!(spring.value, position);
        assert_eq!(spring.velocity, velocity);
        for _ in 0..60 {
            spring.advance(252.0, 1.0 / 120.0, 38.0);
        }
        assert!(!spring.active(252.0));
    }
    #[test]
    fn reduced_motion_and_keyboard_paths_snap_and_stop() {
        let mut panel = PanelMotion::new();
        assert!(!panel.step(548.0, 180.0, true, true, 0.0, true));
        assert_eq!(panel.reveal.value, 1.0);
        assert_eq!(panel.width.value, 548.0);
        assert!(!panel.step(252.0, 38.0, false, false, 0.0, true));
        assert_eq!(panel.reveal.value, 0.0);
    }
    #[test]
    fn morph_never_overlaps_text_or_leaves_both_layouts_invisible() {
        let mut panel = PanelMotion::new();
        for i in 0..=1000 {
            panel.expansion.snap(i as f32 / 1000.0);
            let (compact, expanded) = panel.content_opacities();
            assert!(compact.max(expanded) >= 0.85);
            assert!(compact == 0.0 || expanded == 0.0);
            assert!((0.0..=1.0).contains(&compact));
            assert!((0.0..=1.0).contains(&expanded));
        }
    }
    #[test]
    fn settled_layouts_are_fully_visible_without_ghosting() {
        let mut panel = PanelMotion::new();
        assert_eq!(panel.content_opacities(), (1.0, 0.0));
        panel.expansion.snap(1.0);
        assert_eq!(panel.content_opacities(), (0.0, 1.0));
    }
}
