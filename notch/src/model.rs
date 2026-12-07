use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Debug, Hash)]
#[serde(rename_all = "snake_case")]
pub enum HomeWidget {
    Media,
    Clock,
    Capture,
    Quick,
    Clipboard,
    Timer,
    Ai,
    Files,
    Search,
    Battery,
    Notes,
    Calendar,
    Transfers,
}
impl HomeWidget {
    pub const ALL: [Self; 13] = [
        Self::Media,
        Self::Clock,
        Self::Capture,
        Self::Quick,
        Self::Clipboard,
        Self::Timer,
        Self::Ai,
        Self::Files,
        Self::Search,
        Self::Battery,
        Self::Notes,
        Self::Calendar,
        Self::Transfers,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Media => "Now playing",
            Self::Clock => "Clock & date",
            Self::Capture => "Latest capture",
            Self::Quick => "Quick actions",
            Self::Clipboard => "Recent clipboard",
            Self::Timer => "Timer",
            Self::Ai => "AI",
            Self::Files => "File shelf",
            Self::Search => "Search",
            Self::Battery => "Battery",
            Self::Notes => "Quick Notes",
            Self::Calendar => "Calendar",
            Self::Transfers => "Transfers",
        }
    }
    pub fn glance(self) -> bool {
        matches!(
            self,
            Self::Clock | Self::Capture | Self::Clipboard | Self::Timer
        )
    }
}
#[derive(Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum HomeLayout {
    #[default]
    Grid,
    Stack,
    Wide,
    Split,
}
impl HomeLayout {
    pub fn spatial(self) -> bool {
        true
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub auto_hide: bool,
    pub hide_delay: u64,
    pub capture_text: bool,
    pub capture_images: bool,
    pub image_limit: usize,
    pub floating: bool,
    pub reduce_motion: bool,
    pub hide_fullscreen: bool,
    pub clock_compact: bool,
    pub clock_expanded: bool,
    pub clock_24h: bool,
    pub clock_seconds: bool,
    pub clock_date: bool,
    pub compact_battery: bool,
    pub header_battery: bool,
    pub compact_title: bool,
    pub compact_artwork: bool,
    pub compact_previous: bool,
    pub compact_play_pause: bool,
    pub compact_next: bool,
    pub click_to_expand: bool,
    #[serde(default)]
    pub notification_version: u8,
    pub ai: crate::ai::Preferences,
    pub activity_popups: bool,
    pub popup_tracks: bool,
    pub popup_volume: bool,
    pub popup_charging: bool,
    pub popup_timer: bool,
    pub home_order: Vec<HomeWidget>,
    pub home_hidden: Vec<HomeWidget>,
    pub home_layout: HomeLayout,
    pub home_wide: Vec<HomeWidget>,
    pub home_split: Vec<HomeWidget>,
    pub home_stack: Vec<HomeWidget>,
    #[serde(default)]
    pub home_version: u8,
    pub hidden_tabs: Vec<String>,
    pub monitor_id: String,
    pub follow_cursor: bool,
    pub excluded_apps: Vec<String>,
    pub history_expiry_hours: u32,
    pub shortcuts: crate::hotkeys::Shortcuts,
    #[serde(default)]
    pub layout_version: u8,
    pub compact_width: u32,
    pub compact_title_width: u32,
    pub compact_height: u32,
    pub panel_width: u32,
    pub panel_height: u32,
    pub auto_panel_height: bool,
    pub reveal_width: u32,
    pub reveal_height: u32,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            auto_hide: true,
            hide_delay: 8,
            capture_text: true,
            capture_images: true,
            image_limit: 24,
            floating: false,
            reduce_motion: false,
            hide_fullscreen: true,
            clock_compact: true,
            clock_expanded: true,
            clock_24h: true,
            clock_seconds: false,
            clock_date: true,
            compact_battery: true,
            header_battery: true,
            compact_title: true,
            compact_artwork: true,
            compact_previous: false,
            compact_play_pause: false,
            compact_next: false,
            click_to_expand: false,
            notification_version: 1,
            ai: crate::ai::Preferences::default(),
            activity_popups: true,
            popup_tracks: false,
            popup_volume: true,
            popup_charging: true,
            popup_timer: true,
            home_order: HomeWidget::ALL.to_vec(),
            home_hidden: vec![
                HomeWidget::Clipboard,
                HomeWidget::Timer,
                HomeWidget::Ai,
                HomeWidget::Files,
                HomeWidget::Search,
                HomeWidget::Battery,
                HomeWidget::Notes,
                HomeWidget::Calendar,
                HomeWidget::Transfers,
            ],
            home_layout: HomeLayout::Grid,
            home_wide: HomeWidget::ALL.to_vec(),
            home_split: HomeWidget::ALL.to_vec(),
            home_stack: HomeWidget::ALL.to_vec(),
            home_version: 3,
            hidden_tabs: Vec::new(),
            monitor_id: String::new(),
            follow_cursor: false,
            excluded_apps: Vec::new(),
            history_expiry_hours: 0,
            shortcuts: crate::hotkeys::Shortcuts::default(),
            layout_version: 1,
            compact_width: 252,
            compact_title_width: 64,
            compact_height: 38,
            panel_width: 548,
            panel_height: 390,
            auto_panel_height: true,
            reveal_width: 272,
            reveal_height: 58,
        }
    }
}
impl Settings {
    pub fn normalize(&mut self) {
        if self.notification_version == 0 {
            self.popup_tracks = false;
            self.notification_version = 1;
        }
        self.ai.normalize();
        if self.shortcuts.validate().is_err() {
            self.shortcuts = crate::hotkeys::Shortcuts::default();
        }
        self.excluded_apps = std::mem::take(&mut self.excluded_apps)
            .iter()
            .filter_map(|s| crate::privacy::normalize_app(s))
            .collect();
        self.excluded_apps.sort();
        self.excluded_apps.dedup();
        self.excluded_apps.truncate(32);
        self.history_expiry_hours = self.history_expiry_hours.min(8760);
        if self.home_version == 0 {
            for widget in [HomeWidget::Clipboard, HomeWidget::Timer] {
                if !self.home_order.contains(&widget) {
                    self.home_hidden.push(widget);
                }
            }
            self.home_version = 1;
        }
        if self.home_version < 2 {
            if !self.clock_expanded && !self.home_hidden.contains(&HomeWidget::Clock) {
                self.home_hidden.push(HomeWidget::Clock);
            }
            self.home_version = 2;
        }
        if self.home_version < 3 {
            self.home_stack = self.home_order.clone();
            for w in [
                HomeWidget::Ai,
                HomeWidget::Files,
                HomeWidget::Search,
                HomeWidget::Battery,
            ] {
                if !self.home_order.contains(&w) {
                    self.home_hidden.push(w);
                }
            }
            self.home_version = 3;
        }
        let mut seen = Vec::new();
        self.home_order.retain(|widget| {
            if seen.contains(widget) {
                false
            } else {
                seen.push(*widget);
                true
            }
        });
        if !self.home_order.contains(&HomeWidget::Transfers) {self.home_hidden.push(HomeWidget::Transfers);}
        if !self.home_order.contains(&HomeWidget::Calendar) {self.home_hidden.push(HomeWidget::Calendar);}
        if !self.home_order.contains(&HomeWidget::Notes) {
            self.home_hidden.push(HomeWidget::Notes);
        }
        for widget in HomeWidget::ALL {
            if !self.home_order.contains(&widget) {
                self.home_order.push(widget);
            }
        }
        self.home_hidden.sort_by_key(|widget| *widget as u8);
        self.home_hidden.dedup();
        self.hidden_tabs.retain(|tab| {
            [
                "clipboard",
                "images",
                "files",
                "timer",
                "search",
                "ai",
                "notes",
                "calendar",
                "transfers",
            ]
            .contains(&tab.as_str())
        });
        self.hidden_tabs.sort();
        self.hidden_tabs.dedup();
        for slots in [
            &mut self.home_wide,
            &mut self.home_split,
            &mut self.home_stack,
        ] {
            let mut seen = Vec::new();
            slots.retain(|w| {
                if seen.contains(w) {
                    false
                } else {
                    seen.push(*w);
                    true
                }
            });
            for w in HomeWidget::ALL {
                if !slots.contains(&w) {
                    slots.push(w);
                }
            }
        }
        self.hide_delay = self.hide_delay.min(120);
        self.image_limit = self.image_limit.clamp(5, 100);
        if self.layout_version == 0 {
            self.floating = false;
            self.layout_version = 1;
        }
        self.compact_width = self.compact_width.clamp(180, 700);
        self.compact_title_width = self.compact_title_width.clamp(24, 160);
        self.compact_height = self.compact_height.clamp(28, 72);
        self.panel_width = self.panel_width.clamp(480, 1400);
        self.panel_height = self.panel_height.clamp(220, 700);
        self.reveal_width = self.reveal_width.clamp(180, 800).max(self.compact_width);
        self.reveal_height = self
            .reveal_height
            .clamp(12, 200)
            .max(self.compact_height + if self.floating { 8 } else { 0 });
    }
    pub fn home_widgets(&self) -> Vec<HomeWidget> {
        self.home_order
            .iter()
            .copied()
            .filter(|w| !self.home_hidden.contains(w))
            .collect()
    }
    pub fn home_slots(&self) -> &[HomeWidget] {
        match self.home_layout {
            HomeLayout::Wide => &self.home_wide,
            HomeLayout::Split => &self.home_split,
            HomeLayout::Stack => &self.home_stack,
            _ => &self.home_order,
        }
    }
    pub fn set_home_slots(&mut self, slots: Vec<HomeWidget>) {
        match self.home_layout {
            HomeLayout::Wide => self.home_wide = slots,
            HomeLayout::Split => self.home_split = slots,
            HomeLayout::Stack => self.home_stack = slots,
            _ => self.home_order = slots,
        }
    }
    #[cfg(test)]
    pub fn move_widget(&mut self, widget: HomeWidget, to: usize) {
        if let Some(from) = self.home_order.iter().position(|w| *w == widget) {
            self.home_order.remove(from);
            self.home_order
                .insert(to.min(self.home_order.len()), widget);
        }
    }
    pub fn home_rows(&self) -> Vec<Vec<HomeWidget>> {
        let mut rows: Vec<Vec<HomeWidget>> = Vec::new();
        for widget in self.home_widgets() {
            if self.home_layout == HomeLayout::Grid
                && widget.glance()
                && rows
                    .last()
                    .is_some_and(|row| row.len() == 1 && row[0].glance())
            {
                rows.last_mut().unwrap().push(widget);
            } else {
                rows.push(vec![widget]);
            }
        }
        rows
    }
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub enum Kind {
    Text,
    Image,
    File,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Entry {
    pub id: u64,
    pub kind: Kind,
    pub label: String,
    pub text: String,
    pub path: PathBuf,
    pub hash: u64,
    pub time: i64,
    #[serde(default)]
    pub pinned: bool,
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct History {
    pub clipboard: Vec<Entry>,
    pub images: Vec<Entry>,
    pub shelf: Vec<Entry>,
}

#[derive(Clone)]
pub struct Pixels {
    pub size: [usize; 2],
    pub rgba: Vec<u8>,
}
#[derive(Clone, Default)]
pub struct Media {
    pub source_id: String,
    pub title: String,
    pub artist: String,
    pub playing: bool,
    pub position: f64,
    pub duration: f64,
    pub toggle: bool,
    pub previous: bool,
    pub next: bool,
    pub seek: bool,
    pub artwork: Option<Pixels>,
}
#[derive(Clone, Debug)]
pub struct AppAudio {
    pub source_id: String,
    pub app_name: String,
    pub volume: f32,
    pub muted: bool,
    pub control: AudioControl,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioControl {
    Spotify,
    AppMixer,
    Unavailable(AudioUnavailable),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioUnavailable {
    NoLocalAudio,
    SpotifyControlMissing,
    SpotifyDisabled,
    AudioError,
}
impl AppAudio {
    pub fn controllable(&self) -> bool {
        !matches!(self.control, AudioControl::Unavailable(_))
    }
    pub fn hint(&self) -> &'static str {
        match self.control {
            AudioControl::Spotify => "Spotify's own volume · synced with its desktop slider",
            AudioControl::AppMixer => {
                "Windows app volume · independent of the app's internal slider"
            }
            AudioControl::Unavailable(AudioUnavailable::NoLocalAudio) => {
                "No local audio · check the playback device"
            }
            AudioControl::Unavailable(AudioUnavailable::SpotifyControlMissing) => {
                "Spotify volume unavailable · open its desktop window"
            }
            AudioControl::Unavailable(AudioUnavailable::SpotifyDisabled) => {
                "Volume disabled by Spotify · adjust it on the playing device"
            }
            AudioControl::Unavailable(AudioUnavailable::AudioError) => "App volume is unavailable",
        }
    }
}
#[derive(Clone, Copy, Default)]
pub struct Battery {
    pub percent: Option<u8>,
    pub charging: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Visibility {
    Visible,
    AutoHidden,
}
pub struct HideState {
    pub state: Visibility,
    last_activity: f64,
    reveal_until: f64,
}
impl HideState {
    pub fn new(now: f64) -> Self {
        Self {
            state: Visibility::Visible,
            last_activity: now,
            reveal_until: now,
        }
    }
    pub fn show(&mut self, now: f64) {
        self.state = Visibility::Visible;
        self.last_activity = now;
        self.reveal_until = now + 3.0;
    }
    pub fn can_hide_fullscreen(&self, now: f64) -> bool {
        now >= self.reveal_until
    }
    pub fn notify(&mut self, now: f64) {
        self.state = Visibility::Visible;
        self.last_activity = now;
    }
    pub fn update(
        &mut self,
        now: f64,
        hovered: bool,
        reveal: bool,
        settings: &Settings,
        busy: bool,
    ) {
        if self.state == Visibility::AutoHidden {
            if reveal {
                self.show(now);
            }
        } else if hovered || reveal || busy {
            self.last_activity = now;
        } else if settings.auto_hide && now - self.last_activity >= settings.hide_delay as f64 {
            self.state = Visibility::AutoHidden;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn instant_hiding_and_independent_spatial_presets_survive_normalization_and_roundtrip() {
        let mut s = Settings::default();
        s.hide_delay = 0;
        s.home_layout = HomeLayout::Wide;
        s.panel_width = 1300;
        s.home_wide = vec![HomeWidget::Clipboard, HomeWidget::Media, HomeWidget::Media];
        s.home_split.swap(0, 5);
        s.normalize();
        assert_eq!(s.hide_delay, 0);
        assert_eq!(s.panel_width, 1300);
        assert_eq!(s.home_wide.len(), HomeWidget::ALL.len());
        assert_eq!(s.home_wide[0], HomeWidget::Clipboard);
        assert_eq!(s.home_split[0], HomeWidget::Timer);
        let restored: Settings = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        assert_eq!(restored.home_wide, s.home_wide);
        assert_eq!(restored.home_split, s.home_split);
        assert_eq!(restored.home_layout, HomeLayout::Wide);
        let old: Settings =
            serde_json::from_str(r#"{"home_layout":"grid","layout_version":1}"#).unwrap();
        assert_eq!(old.home_wide, HomeWidget::ALL.to_vec());
        assert_eq!(old.home_layout, HomeLayout::Grid);
    }
    #[test]
    fn existing_copies_stop_showing_track_popups_once_and_new_island_choices_persist() {
        let mut settings: Settings =
            serde_json::from_str(r#"{"popup_tracks":true,"compact_width":310}"#).unwrap();
        settings.normalize();
        assert!(!settings.popup_tracks);
        assert_eq!(settings.compact_width, 310);
        settings.popup_tracks = true;
        settings.click_to_expand = true;
        settings.compact_next = true;
        settings.compact_play_pause = true;
        settings.compact_previous = true;
        settings.compact_battery = false;
        let mut reopened: Settings =
            serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
        reopened.normalize();
        assert!(
            reopened.popup_tracks
                && reopened.click_to_expand
                && reopened.compact_next
                && reopened.compact_play_pause
                && reopened.compact_previous
        );
        assert!(!reopened.compact_battery);
    }
    #[test]
    fn clock_header_and_home_clock_have_independent_visibility() {
        let mut settings = Settings::default();
        settings.clock_expanded = false;
        assert!(settings.home_widgets().contains(&HomeWidget::Clock));
        settings.home_hidden.push(HomeWidget::Clock);
        settings.clock_expanded = true;
        assert!(!settings.home_widgets().contains(&HomeWidget::Clock));
        assert!(settings.clock_expanded);
        let mut legacy: Settings =
            serde_json::from_str(r#"{"home_version":1,"clock_expanded":false}"#).unwrap();
        legacy.normalize();
        assert!(legacy.home_hidden.contains(&HomeWidget::Clock));
    }
    #[test]
    fn migrating_home_preserves_existing_blocks_and_keeps_new_blocks_optional() {
        let mut settings: Settings = serde_json::from_str(
            r#"{"home_order":["media","quick","clock","capture"],"home_hidden":["clock"]}"#,
        )
        .unwrap();
        settings.normalize();
        assert_eq!(
            settings.home_widgets(),
            vec![HomeWidget::Media, HomeWidget::Quick, HomeWidget::Capture]
        );
        settings.home_hidden.retain(|w| *w != HomeWidget::Clipboard);
        settings.move_widget(HomeWidget::Clipboard, 1);
        settings.home_layout = HomeLayout::Stack;
        let mut reopened: Settings =
            serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
        reopened.normalize();
        assert_eq!(reopened.home_widgets()[1], HomeWidget::Clipboard);
        assert_eq!(reopened.home_layout, HomeLayout::Stack);
        assert!(reopened.home_hidden.contains(&HomeWidget::Timer));
    }
    #[test]
    fn home_layout_only_pairs_adjacent_small_blocks_and_supports_empty_layouts() {
        let mut settings = Settings::default();
        settings.home_hidden.clear();
        settings.home_order = vec![
            HomeWidget::Media,
            HomeWidget::Clipboard,
            HomeWidget::Timer,
            HomeWidget::Quick,
            HomeWidget::Clock,
            HomeWidget::Capture,
        ];
        assert_eq!(
            settings.home_rows(),
            vec![
                vec![HomeWidget::Media],
                vec![HomeWidget::Clipboard, HomeWidget::Timer],
                vec![HomeWidget::Quick],
                vec![HomeWidget::Clock, HomeWidget::Capture]
            ]
        );
        settings.home_layout = HomeLayout::Stack;
        assert_eq!(settings.home_rows().len(), 6);
        settings.home_hidden = HomeWidget::ALL.to_vec();
        assert!(settings.home_rows().is_empty());
    }
    #[test]
    fn home_order_is_normalized_and_reordering_preserves_visibility() {
        let mut s = Settings::default();
        s.home_order = vec![HomeWidget::Clock, HomeWidget::Clock];
        s.home_hidden = vec![HomeWidget::Capture];
        s.hidden_tabs = vec!["home".into(), "settings".into(), "images".into()];
        s.normalize();
        assert_eq!(s.home_order.len(), HomeWidget::ALL.len());
        assert_eq!(s.hidden_tabs, vec!["images"]);
        s.move_widget(HomeWidget::Clock, 3);
        assert_eq!(s.home_order[3], HomeWidget::Clock);
        assert!(!s.home_widgets().contains(&HomeWidget::Capture));
        let roundtrip: Settings =
            serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(roundtrip.home_order, s.home_order);
        assert_eq!(roundtrip.home_hidden, s.home_hidden);
    }
    #[test]
    fn older_settings_gain_clock_defaults_without_resetting_preferences() {
        let settings: Settings =
            serde_json::from_str(r#"{"auto_hide":false,"panel_width":740,"layout_version":1}"#)
                .unwrap();
        assert!(
            settings.clock_compact
                && settings.clock_expanded
                && settings.clock_24h
                && settings.clock_date
                && settings.compact_battery
        );
        assert!(!settings.clock_seconds);
        assert!(!settings.auto_hide);
        assert_eq!(settings.panel_width, 740);
    }
    #[test]
    fn older_settings_migrate_to_attached_and_new_style_choices_persist() {
        let mut settings: Settings =
            serde_json::from_str(r#"{"floating":true,"hide_delay":12}"#).unwrap();
        settings.normalize();
        assert!(!settings.floating);
        assert_eq!(settings.hide_delay, 12);
        assert_eq!(settings.compact_width, 252);
        settings.floating = true;
        let encoded = serde_json::to_string(&settings).unwrap();
        let mut reopened: Settings = serde_json::from_str(&encoded).unwrap();
        reopened.normalize();
        assert!(reopened.floating);
    }
    #[test]
    fn invalid_saved_sizes_are_constrained_to_usable_ranges() {
        let mut settings = Settings::default();
        settings.compact_width = 0;
        settings.compact_title_width = 0;
        settings.compact_height = u32::MAX;
        settings.panel_width = u32::MAX;
        settings.panel_height = 0;
        settings.normalize();
        assert_eq!(settings.compact_width, 180);
        assert_eq!(settings.compact_title_width, 24);
        assert_eq!(settings.compact_height, 72);
        assert_eq!(settings.panel_width, 1400);
        assert_eq!(settings.panel_height, 220);
    }
    #[test]
    fn idle_hide_and_edge_reveal() {
        let s = Settings::default();
        let mut h = HideState::new(0.0);
        h.update(7.0, false, false, &s, false);
        assert_eq!(h.state, Visibility::Visible);
        h.update(8.1, false, false, &s, false);
        assert_eq!(h.state, Visibility::AutoHidden);
        h.update(9.0, false, true, &s, false);
        assert_eq!(h.state, Visibility::Visible);
    }
    #[test]
    fn hover_and_reveal_zone_keep_the_island_visible() {
        let s = Settings::default();
        let mut h = HideState::new(0.0);
        h.update(100.0, true, false, &s, false);
        assert_eq!(h.state, Visibility::Visible);
        h.update(107.0, false, true, &s, false);
        h.update(114.0, false, false, &s, false);
        assert_eq!(h.state, Visibility::Visible);
    }
    #[test]
    fn every_hidden_state_can_be_revealed_repeatedly() {
        let s = Settings::default();
        let mut h = HideState::new(0.0);
        for i in 1..=4 {
            let now = i as f64 * 20.0;
            h.update(now, false, false, &s, false);
            assert_eq!(h.state, Visibility::AutoHidden);
            h.update(now + 0.1, false, true, &s, false);
            assert_eq!(h.state, Visibility::Visible);
        }
    }
    #[test]
    fn disabled_hide_stays_visible() {
        let mut s = Settings::default();
        s.auto_hide = false;
        let mut h = HideState::new(0.0);
        h.update(1000.0, false, false, &s, false);
        assert_eq!(h.state, Visibility::Visible);
    }
    #[test]
    fn explicit_recovery_is_not_immediately_hidden_by_a_fullscreen_app() {
        let mut h = HideState::new(0.0);
        h.state = Visibility::AutoHidden;
        h.show(10.0);
        assert_eq!(h.state, Visibility::Visible);
        assert!(!h.can_hide_fullscreen(10.0));
        assert!(!h.can_hide_fullscreen(12.9));
        assert!(h.can_hide_fullscreen(13.1));
    }
}
