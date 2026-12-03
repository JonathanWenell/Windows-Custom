/// Pointer-driven compact/expanded behavior, independent of rendering and idle hiding.
pub struct Island {
    pub expanded: bool,
    pub click_to_expand: bool,
    pub instant_leave: bool,
    hover_since: Option<f64>,
    away_since: Option<f64>,
    hover_armed: bool,
    hold_until: f64,
}

impl Island {
    pub fn new() -> Self {
        Self {
            expanded: false,
            click_to_expand: false,
            instant_leave: false,
            hover_since: None,
            away_since: None,
            hover_armed: true,
            hold_until: 0.0,
        }
    }

    pub fn open(&mut self, now: f64) {
        self.expanded = true;
        self.hover_since = None;
        self.away_since = None;
        self.hold_until = now + 0.8;
    }

    pub fn collapse(&mut self) {
        self.expanded = false;
        self.hover_since = None;
        self.away_since = None;
        // An explicit collapse stays compact until the pointer leaves and returns.
        self.hover_armed = false;
    }

    pub fn reveal(&mut self) {
        self.collapse();
        self.hover_armed = true;
    }

    pub fn awaiting_hover(&self) -> bool {
        self.hover_since.is_some()
    }

    pub fn update(&mut self, now: f64, hovered: bool, busy: bool) {
        if self.click_to_expand {
            self.hover_since = None;
        }
        if !hovered {
            self.hover_armed = true;
            self.hover_since = None;
        }
        if self.expanded {
            if hovered || busy {
                self.away_since = None;
            } else if self.instant_leave || now >= self.hold_until {
                let away = self.away_since.get_or_insert(now);
                if self.instant_leave || now - *away >= 0.65 {
                    self.reveal();
                }
            }
        } else if hovered && self.hover_armed && !self.click_to_expand {
            let since = self.hover_since.get_or_insert(now);
            if now - *since >= 0.14 {
                self.open(now);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn zero_delay_closes_on_the_first_leave_but_preserves_active_interactions() {
        let mut island = Island::new();
        island.instant_leave = true;
        island.open(1.0);
        island.update(1.01, false, true);
        assert!(island.expanded);
        island.update(1.02, true, false);
        assert!(island.expanded);
        island.update(1.03, false, false);
        assert!(!island.expanded);
        island.update(2.0, true, false);
        island.update(2.2, true, false);
        assert!(island.expanded);
    }
    #[test]
    fn click_mode_never_opens_on_hover_and_can_still_reveal_and_collapse() {
        let mut island = Island::new();
        island.click_to_expand = true;
        island.update(0.0, true, false);
        island.update(10.0, true, false);
        assert!(!island.expanded);
        assert!(!island.awaiting_hover());
        island.open(10.0);
        assert!(island.expanded);
        island.update(11.0, false, false);
        island.update(11.7, false, false);
        assert!(!island.expanded);
        island.reveal();
        island.update(12.0, true, false);
        island.update(20.0, true, false);
        assert!(!island.expanded);
    }

    #[test]
    fn launches_as_an_island_and_expands_on_hover() {
        let mut island = Island::new();
        assert!(!island.expanded);
        island.update(1.0, true, false);
        island.update(1.1, true, false);
        assert!(!island.expanded);
        island.update(1.15, true, false);
        assert!(island.expanded);
    }

    #[test]
    fn leaving_the_panel_returns_to_compact() {
        let mut island = Island::new();
        island.open(0.0);
        island.update(1.0, false, false);
        island.update(1.5, false, false);
        assert!(island.expanded);
        island.update(1.66, false, false);
        assert!(!island.expanded);
        island.update(2.0, true, false);
        island.update(2.15, true, false);
        assert!(island.expanded);
    }

    #[test]
    fn returning_before_the_leave_delay_cancels_collapse() {
        let mut island = Island::new();
        island.open(0.0);
        island.update(1.0, false, false);
        island.update(1.5, true, false);
        island.update(2.0, true, false);
        assert!(island.expanded);
    }

    #[test]
    fn typing_or_dragging_keeps_controls_open() {
        let mut island = Island::new();
        island.open(0.0);
        island.update(1.0, false, false);
        island.update(1.6, false, true);
        island.update(2.2, false, true);
        assert!(island.expanded);
        island.update(2.3, false, false);
        island.update(2.96, false, false);
        assert!(!island.expanded);
    }

    #[test]
    fn explicit_collapse_requires_leaving_before_hover_can_reopen() {
        let mut island = Island::new();
        island.open(0.0);
        island.collapse();
        island.update(1.0, true, false);
        island.update(2.0, true, false);
        assert!(!island.expanded);
        island.update(2.1, false, false);
        island.update(2.2, true, false);
        island.update(2.35, true, false);
        assert!(island.expanded);
    }

    #[test]
    fn reveal_never_restores_a_large_panel_or_disables_hover() {
        let mut island = Island::new();
        island.open(0.0);
        island.reveal();
        assert!(!island.expanded);
        island.update(1.0, true, false);
        island.update(1.15, true, false);
        assert!(island.expanded);
    }

    #[test]
    fn full_cycle_compacts_hides_reveals_and_expands_again() {
        use crate::model::{HideState, Settings, Visibility};
        let settings = Settings::default();
        let mut hide = HideState::new(0.0);
        let mut island = Island::new();
        for frame in 0..=1150 {
            let now = frame as f64 / 100.0;
            let hovered = (0.3..1.5).contains(&now) || (10.2..11.5).contains(&now);
            let reveal = (10.0..10.2).contains(&now);
            let was_visible = hide.state == Visibility::Visible;
            hide.update(now, hovered, reveal, &settings, false);
            if hide.state == Visibility::Visible {
                if !was_visible {
                    island.reveal();
                }
                island.update(now, hovered, false);
            } else {
                island.reveal();
            }
            match frame {
                0 | 300 | 1000 => assert!(!island.expanded),
                60 | 1060 => assert!(island.expanded),
                970 => assert_eq!(hide.state, Visibility::AutoHidden),
                _ => {}
            }
            if frame == 1000 {
                assert_eq!(hide.state, Visibility::Visible);
            }
        }
    }
}
