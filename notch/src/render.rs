use egui::{Pos2, Rect, Vec2, emath::TSTransform};

pub fn snap(value: f32, pixels_per_point: f32) -> f32 {
    let ppp = if pixels_per_point.is_finite() && pixels_per_point > 0.0 {
        pixels_per_point
    } else {
        1.0
    };
    (value * ppp).round() / ppp
}
pub fn rect(rect: Rect, ppp: f32) -> Rect {
    Rect::from_min_max(
        Pos2::new(snap(rect.left(), ppp), snap(rect.top(), ppp)),
        Pos2::new(snap(rect.right(), ppp), snap(rect.bottom(), ppp)),
    )
}
/// Move the shell and contents together, preserving native font atlas resolution.
pub fn reveal(shown: f32, ppp: f32) -> TSTransform {
    TSTransform::from_translation(Vec2::new(
        0.0,
        snap(-12.0 * (1.0 - shown.clamp(0.0, 1.0)), ppp),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shell_and_reveal_are_pixel_aligned_at_fractional_windows_dpi() {
        for ppp in [1.0, 1.25, 1.5, 1.75, 2.0, 2.5] {
            let bounds = rect(
                Rect::from_min_max(Pos2::new(152.5, 8.0), Pos2::new(767.5, 476.3)),
                ppp,
            );
            for value in [bounds.left(), bounds.top(), bounds.right(), bounds.bottom()] {
                assert!((value * ppp - (value * ppp).round()).abs() < 0.001);
            }
            for i in 0..=100 {
                let transform = reveal(i as f32 / 100.0, ppp);
                assert_eq!(transform.scaling, 1.0);
                assert!(
                    (transform.translation.y * ppp - (transform.translation.y * ppp).round()).abs()
                        < 0.001
                );
            }
        }
    }
}
