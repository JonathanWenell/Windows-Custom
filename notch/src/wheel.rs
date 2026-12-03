//! Projection for a shallow cylindrical wheel. Geometry never transforms text.
#[derive(Clone, Copy)]
pub struct Geometry {
    radius: f32,
    step: f32,
}
#[derive(Clone, Copy, Debug)]
pub struct Tick {
    pub x: f32,
    pub top: f32,
    pub height: f32,
    pub width: f32,
    pub opacity: f32,
    pub label_y: f32,
}
const CUTOFF: f32 = 1.35;
pub const SPACING: f32 = 14.0;
impl Geometry {
    pub fn new(width: f32) -> Self {
        let radius = (width * 0.5).max(1.0) / CUTOFF.sin();
        Self {
            radius,
            step: SPACING / radius,
        }
    }
    pub fn visible_minutes(self) -> i32 {
        (CUTOFF / self.step).ceil() as i32 + 1
    }
    pub fn tick(self, minutes_from_center: f32) -> Option<Tick> {
        let angle = minutes_from_center * self.step;
        if angle.abs() > CUTOFF {
            return None;
        }
        let depth = angle.cos();
        let bend = 1.0 - depth;
        let height = 36.0 * (1.0 + 0.8 * bend.powf(1.2));
        let center_y = 49.0 - 8.0 * bend;
        let opacity = depth.powf(1.25) * ((CUTOFF - angle.abs()) / 0.22).clamp(0.0, 1.0);
        Some(Tick {
            x: self.radius * angle.sin(),
            top: center_y - height * 0.5,
            height,
            width: (4.0 * depth.powf(0.65)).max(1.0),
            opacity,
            label_y: 10.0 - 5.0 * bend,
        })
    }
    fn angle(self, x: f32) -> f32 {
        let edge = self.radius * CUTOFF.sin();
        if x.abs() <= edge {
            (x / self.radius).asin()
        } else {
            x.signum() * (CUTOFF + (x.abs() - edge) / (self.radius * CUTOFF.cos()))
        }
    }
    pub fn minutes_at(self, x: f32) -> f32 {
        self.angle(x) / self.step
    }
    pub fn drag_minutes(self, origin_x: f32, current_x: f32) -> f32 {
        self.minutes_at(origin_x) - self.minutes_at(current_x)
    }
}
/// A small visible give at the bounds; the actual duration is separately clamped.
pub fn resist(seconds: f32) -> f32 {
    let min = 1.0;
    let max = crate::timer::MAX_SECONDS as f32;
    let rubber = |distance: f32| 45.0 * distance * 0.55 / (45.0 + distance * 0.55);
    if seconds < min {
        min - rubber(min - seconds)
    } else if seconds > max {
        max + rubber(seconds - max)
    } else {
        seconds
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn curved_ticks_are_symmetric_and_edges_stretch_without_crowding_the_center() {
        for width in [240.0, 350.0, 410.0, 700.0] {
            let wheel = Geometry::new(width);
            let center = wheel.tick(0.0).unwrap();
            assert_eq!(center.height, 36.0);
            assert_eq!(center.width, 4.0);
            let n = wheel.visible_minutes() - 3;
            let left = wheel.tick(-n as f32).unwrap();
            let right = wheel.tick(n as f32).unwrap();
            assert!((left.x + right.x).abs() < 0.001);
            assert_eq!(left.height, right.height);
            assert!(right.height > center.height + 8.0);
            assert!(right.width < center.width);
            assert!(right.opacity < center.opacity);
            assert!((wheel.tick(1.0).unwrap().x - SPACING).abs() < 0.1);
        }
    }
    #[test]
    fn picking_and_dragging_roundtrip_the_curved_face_including_the_edges() {
        for width in [240.0, 350.0, 700.0] {
            let wheel = Geometry::new(width);
            for i in -10..=10 {
                if let Some(tick) = wheel.tick(i as f32) {
                    assert!((wheel.minutes_at(tick.x) - i as f32).abs() < 0.001);
                }
            }
            let origin = wheel.tick(5.0).unwrap().x;
            let current = wheel.tick(-3.0).unwrap().x;
            assert!((wheel.drag_minutes(origin, current) - 8.0).abs() < 0.001);
            assert!(wheel.minutes_at(width) > wheel.minutes_at(width * 0.5));
        }
    }
    #[test]
    fn end_resistance_is_bounded_continuous_and_does_not_change_valid_values() {
        assert_eq!(resist(900.0), 900.0);
        assert!((resist(1.0 - 0.001) - 1.0).abs() < 0.001);
        for outside in [10.0, 100.0, 10000.0] {
            assert!(resist(1.0 - outside) > 1.0 - 45.0);
            assert!(resist(1.0 - outside) < 1.0);
            assert!(
                resist(crate::timer::MAX_SECONDS as f32 + outside)
                    < crate::timer::MAX_SECONDS as f32 + 45.0
            );
        }
    }
}

#[derive(Clone, Copy)]
pub struct Scroll {
    start: u64,
    points: f32,
    pub last: f64,
    pub direct: bool,
}
impl Scroll {
    pub fn new(start: u64, now: f64) -> Self {
        Self {
            start,
            points: 0.0,
            last: now,
            direct: false,
        }
    }
    pub fn push(&mut self, points: f32, now: f64, direct: bool) -> u64 {
        self.points += points;
        self.last = now;
        self.direct |= direct;
        (self.start as i64 + (self.points / 32.0).round() as i64 * 60)
            .clamp(1, crate::timer::MAX_SECONDS as i64) as u64
    }
    pub fn position(self) -> f32 {
        resist(self.start as f32 + self.points / 32.0 * 60.0)
    }
}
#[cfg(test)]
mod scroll_tests {
    use super::*;
    #[test]
    fn fine_scroll_keeps_subminute_motion_and_preserves_custom_seconds() {
        let mut scroll = Scroll::new(903, 0.0);
        assert_eq!(scroll.push(4.0, 0.01, true), 903);
        assert!((scroll.position() - 910.5).abs() < 0.01);
        assert_eq!(scroll.push(13.0, 0.02, true), 963);
        assert_eq!(scroll.push(15.0, 0.03, true), 963);
        assert_eq!(scroll.position(), 963.0);
        assert_eq!(scroll.push(-32.0, 0.04, true), 903);
    }
}
