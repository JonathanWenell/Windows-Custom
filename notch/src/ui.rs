use crate::{
    clock,
    hotkeys::{self, Action as ShortcutAction, Binding, Shortcuts},
    island::Island,
    layout::NotchLayout,
    model::*,
    monitors::{self, Monitor},
    motion::{PanelMotion, Spring},
    platform,
    popups::{Kind as PopupKind, Notice, Popups},
    power::SleepControl,
    resize::{self, Drag as ResizeDrag, Edge as ResizeEdge, Target as ResizeTarget},
    worker::{Command, Event, MediaCommand, PowerCommand, Workers},
};
use egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Layout, Pos2, Rect, RichText, Sense,
    Stroke, StrokeKind, TextureHandle, pos2, vec2,
};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant},
};

include!("ui_spatial.rs");

include!("ui_home_extras.rs");
include!("ui_details.rs");
include!("ui_seek.rs");

const WHITE: Color32 = Color32::from_rgb(236, 236, 239);
const MUTED: Color32 = Color32::from_rgb(170, 170, 176);
const GREEN: Color32 = Color32::from_rgb(138, 220, 159);
const SURFACE: Color32 = Color32::from_rgb(19, 19, 21);
#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Media,
    Clipboard,
    Images,
    Files,
    Timer,
    Search,
    Settings,
    Ai,
    Notes,
    Calendar,
    Transfers,
    All,
}
#[derive(Clone, Copy, PartialEq)]
enum SettingsSection {
    Layout,
    Home,
    Clock,
    Behaviour,
    History,
    System,
    About,
}
#[derive(Clone)]
enum SleepFeedback {
    Pending,
    Accepted,
    Failed(String),
}
#[derive(Default)]
struct ResizeTest {
    frame: usize,
    viewport_baseline: usize,
    write_baseline: usize,
    origin: Pos2,
    last: Pos2,
    before: Option<Settings>,
    failures: Vec<String>,
}
#[derive(Default)]
struct PolishPreview {
    wheel: bool,
    clock_epoch: Option<chrono::DateTime<chrono::Local>>,
    frame: usize,
    timer: bool,
    baseline: usize,
    viewport: usize,
    origin: Pos2,
    target: Pos2,
    before: Vec<HomeWidget>,
    committed: Vec<HomeWidget>,
    pending: std::collections::VecDeque<String>,
    captured: usize,
    failures: Vec<String>,
}

#[derive(Clone, Copy)]
enum Icon {
    Home,
    Clipboard,
    Copy,
    Check,
    Trash,
    Camera,
    Shelf,
    Clock,
    Search,
    Settings,
    Moon,
    Coffee,
    Collapse,
    Play,
    Pause,
    Previous,
    Next,
    Volume,
    Muted,
    File,
    Bolt,
    Pin,
    ChevronRight,
    Grid,
    Chat,
    Mic,
    Lock,
    Calendar,
    Transfer,
}

pub struct Notch {
    ui_ctx: egui::Context,
    workers: Workers,
    settings: Settings,
    local_time: chrono::DateTime<chrono::Local>,
    history: History,
    media: Media,
    playback_feedback: crate::playback::Feedback,
    scrub: crate::seek::Scrub,
    waveform: crate::waveform::Waveform,
    waveform_loader: crate::waveform_file::Loader,
    battery: Battery,
    audio: Option<AppAudio>,
    volume_edit: crate::volume::Edit,
    volume_error: String,
    canvas: egui::Vec2,
    body_height: f32,
    tab: Tab,
    island: Island,
    hide: HideState,
    started: Instant,
    textures: HashMap<u64, TextureHandle>,
    requested: HashSet<u64>,
    artwork: Option<TextureHandle>,
    art_key: String,
    selected: Option<u64>,
    status: String,
    query: String,
    clipboard_query: String,
    clipboard_copied: Option<(u64, Instant)>,
    copy_notice: Option<Instant>,
    results: Vec<(String, PathBuf)>,
    result_index: usize,
    focus_search: bool,
    keys: Receiver<u8>,
    _tray: Option<tray_icon::TrayIcon>,
    rect: Rect,
    passthrough: bool,
    position: Pos2,
    initialized_position: bool,
    timer: crate::timer::Timer,
    timer_page: crate::timer_view::Page,
    confirm_clear: Option<Kind>,
    clear_include_pinned: bool,
    preview: Option<PathBuf>,
    preview_view: Option<String>,
    preview_stage: usize,
    preview_frames: usize,
    preview_pending: bool,
    data_root: PathBuf,
    installed_copy: bool,
    updates: crate::releases::Updates,
    ai: crate::ai::Panel,
    notes: crate::notes::Notes,
    calendar: crate::calendar::Calendar,
    transfers: crate::transfers::Transfers,
    pending_drag: Option<Entry>,
    drag_icon: Vec<u8>,
    motion: PanelMotion,
    nav_motion: Spring,
    last_frame: Instant,
    last_tab: Tab,
    tab_opacity: Spring,
    instant_transition: bool,
    hide_immediately: bool,
    sleep: SleepControl,
    awake_on: bool,
    awake_pending: bool,
    awake_error: String,
    sleep_feedback: Option<SleepFeedback>,
    sleep_feedback_until: Option<f64>,
    sleep_feedback_rect: Rect,
    lock: SleepControl,
    mic_muted: Option<bool>,
    mic_pending: bool,
    settings_section: SettingsSection,
    resize_edit: Option<ResizeTarget>,
    resize_drag: Option<ResizeDrag>,
    resize_toolbar: Rect,
    settings_save_due: Option<Instant>,
    resize_test: Option<ResizeTest>,
    polish_preview: Option<PolishPreview>,
    seek_preview: Option<SeekPreview>,
    viewport_updates: usize,
    settings_write_requests: std::cell::Cell<usize>,
    popups: Popups,
    popup_display: Option<Notice>,
    popup_blend: Spring,
    capture_quiet_until: f64,
    home_content_height: f32,
    monitors: Vec<Monitor>,
    active_monitor: Monitor,
    monitor_refresh: Instant,
    monitor_candidate: Option<(String, Instant)>,
    monitor_transition_until: f64,
    privacy_app_input: String,
    privacy_error: String,
    hotkeys: Option<hotkeys::Controller>,
    shortcut_recording: Option<ShortcutAction>,
    pending_shortcuts: Option<Shortcuts>,
    shortcut_release: Option<Binding>,
    shortcut_registering: bool,
    shortcut_error: String,
    startup_state: Option<crate::startup::State>,
    startup_pending: bool,
    startup_error: String,
}
impl Notch {
    pub fn new(cc: &eframe::CreationContext<'_>, root: PathBuf, preview: Option<PathBuf>) -> Self {
        configure(&cc.egui_ctx);
        if preview.is_some() {
            let args: Vec<_> = std::env::args().collect();
            if let Some(ppp) = args
                .windows(2)
                .find(|a| a[0] == "--preview-dpi")
                .and_then(|a| a[1].parse::<f32>().ok())
                .filter(|v| v.is_finite() && (0.75..=3.0).contains(v))
            {
                cc.egui_ctx
                    .data_mut(|d| d.insert_temp(egui::Id::new("preview-dpi"), ppp));
            }
        }
        let data_root = root.clone();
        let notes_root=preview.as_ref().map(|p|p.join("notes-fixture")).unwrap_or_else(||data_root.clone());
        let calendar_root=preview.as_ref().map(|p|p.join("calendar-fixture")).unwrap_or_else(||data_root.clone());
        let transfers_root=preview.as_ref().map(|p|p.join("transfers-fixture")).unwrap_or_else(||data_root.clone());
        let installed_copy =
            preview.is_none() && crate::storage::mode() == crate::storage::Mode::Installed;
        let icon = image::RgbaImage::from_fn(32, 32, |x, y| {
            if (4..28).contains(&x) && (7..25).contains(&y) {
                image::Rgba([210, 210, 220, 255])
            } else {
                image::Rgba([0, 0, 0, 0])
            }
        });
        let mut icon_bytes = std::io::Cursor::new(Vec::new());
        let _ = image::DynamicImage::ImageRgba8(icon)
            .write_to(&mut icon_bytes, image::ImageFormat::Png);
        let (workers, settings, history, read_only) = if preview.is_none() {
            Workers::spawn(root, cc.egui_ctx.clone())
        } else {
            let (tx, _) = mpsc::channel();
            let (media, _) = mpsc::channel();
            let (playback, _) = mpsc::channel();
            let (power, _) = mpsc::channel();
            let (search, _) = mpsc::channel();
            let (_, rx) = mpsc::channel();
            (
                Workers {
                    tx,
                    media,
                    playback,
                    power,
                    search,
                    rx,
                },
                preview_settings(),
                History::default(),
                false,
            )
        };
        let (key_tx, keys) = mpsc::channel();
        let tray = if preview.is_none() {
            platform::activation(key_tx.clone(), cc.egui_ctx.clone());
            create_tray(key_tx, cc.egui_ctx.clone())
        } else {
            None
        };
        let displays = monitors::list();
        let hotkeys = preview
            .is_none()
            .then(|| hotkeys::Controller::spawn(cc.egui_ctx.clone(), settings.shortcuts))
            .flatten();
        let (cx, cy) = platform::cursor();
        let active_monitor = monitors::choose(
            &displays,
            &settings.monitor_id,
            settings.follow_cursor,
            [cx, cy],
        );
        let mut app = Self {
            workers,
            settings,
            history,
            ui_ctx: cc.egui_ctx.clone(),
            media: Media::default(),
            playback_feedback: crate::playback::Feedback::default(),
            scrub: crate::seek::Scrub::default(),
            waveform: crate::waveform::Waveform::default(),
            waveform_loader: crate::waveform_file::Loader::default(),
            battery: Battery::default(),
            audio: None,
            volume_edit: crate::volume::Edit::default(),
            volume_error: String::new(),
            canvas: egui::Vec2::ZERO,
            body_height: 154.0,
            local_time: chrono::Local::now(),
            tab: Tab::Media,
            island: Island::new(),
            hide: HideState::new(0.0),
            started: Instant::now(),
            textures: HashMap::new(),
            requested: HashSet::new(),
            artwork: None,
            art_key: String::new(),
            selected: None,
            status: if read_only {
                "History couldn't be opened; existing data is preserved.".into()
            } else {
                String::new()
            },
            query: String::new(),
            clipboard_query: String::new(),
            clipboard_copied: None,
            copy_notice: None,
            results: Vec::new(),
            result_index: 0,
            focus_search: false,
            keys,
            _tray: tray,
            rect: Rect::NOTHING,
            passthrough: false,
            position: Pos2::ZERO,
            initialized_position: false,
            timer: crate::timer::Timer::default(),
            timer_page: crate::timer_view::Page::default(),
            confirm_clear: None,
            clear_include_pinned: false,
            preview,
            preview_view: None,
            preview_stage: 0,
            preview_frames: 0,
            preview_pending: false,
            data_root: data_root.clone(),
            installed_copy,
            updates: crate::releases::Updates::default(),
            ai: crate::ai::Panel::new(data_root.clone()),
            notes: crate::notes::Notes::new(notes_root,cc.egui_ctx.clone()),
            calendar: crate::calendar::Calendar::new(calendar_root,cc.egui_ctx.clone()),
            transfers: crate::transfers::Transfers::new(transfers_root,cc.egui_ctx.clone()),
            pending_drag: None,
            drag_icon: icon_bytes.into_inner(),
            motion: PanelMotion::new(),
            nav_motion: Spring::new(0.0),
            last_frame: Instant::now(),
            last_tab: Tab::Media,
            tab_opacity: Spring::new(1.0),
            instant_transition: false,
            hide_immediately: false,
            sleep: SleepControl::default(),
            awake_on: false,
            awake_pending: false,
            awake_error: String::new(),
            sleep_feedback: None,
            sleep_feedback_until: None,
            sleep_feedback_rect: Rect::NOTHING,
            lock: SleepControl::default(),
            mic_muted: None,
            mic_pending: false,
            settings_section: SettingsSection::Layout,
            resize_edit: None,
            resize_drag: None,
            resize_toolbar: Rect::NOTHING,
            settings_save_due: None,
            resize_test: None,
            polish_preview: None,
            seek_preview: None,
            viewport_updates: 0,
            settings_write_requests: std::cell::Cell::new(0),
            popups: Popups::default(),
            popup_display: None,
            popup_blend: Spring::new(0.0),
            capture_quiet_until: 0.0,
            home_content_height: 0.0,
            monitors: displays,
            active_monitor,
            monitor_refresh: Instant::now(),
            monitor_candidate: None,
            monitor_transition_until: 0.0,
            privacy_app_input: String::new(),
            privacy_error: String::new(),
            hotkeys,
            shortcut_recording: None,
            pending_shortcuts: None,
            shortcut_release: None,
            shortcut_registering: false,
            shortcut_error: String::new(),
            startup_state: None,
            startup_pending: false,
            startup_error: String::new(),
        };
        if app.preview.is_some() {
            app.island.open(0.0);
            app.battery = Battery {
                percent: Some(100),
                charging: true,
            };
            app.mic_muted = Some(false);
            app.startup_state = Some(crate::startup::State::default());
            app.audio = Some(AppAudio {
                source_id: "Spotify.exe".into(),
                app_name: "Spotify".into(),
                volume: 0.45,
                muted: false,
                control: AudioControl::Spotify,
            });
            app.media = Media {
                source_id: "Spotify.exe".into(),
                title: "Light Switch".into(),
                artist: "Charlie Puth".into(),
                playing: true,
                position: 36.0,
                duration: 187.0,
                toggle: true,
                previous: true,
                next: true,
                seek: true,
                ..Default::default()
            };
        }
        if app.preview.is_some() {
            let args: Vec<_> = std::env::args().collect();
            app.preview_view = args
                .windows(2)
                .find(|a| a[0] == "--preview-view")
                .map(|a| a[1].clone());
            if app.preview_view.as_deref() == Some("all-tools") {
                app.tab = Tab::All;
            } else if app
                .preview_view
                .as_deref()
                .is_some_and(|v| v.starts_with("ai-"))
            {
                app.tab = Tab::Ai;
                let view = app.preview_view.as_deref().unwrap_or("");
                app.settings.ai.provider = if view.contains("local") {
                    crate::ai::Provider::Local
                } else if view.contains("openrouter") {
                    crate::ai::Provider::OpenRouter
                } else if view.contains("claude") {
                    crate::ai::Provider::Claude
                } else {
                    crate::ai::Provider::Codex
                };
                app.ai.page = if view.contains("connections") {
                    crate::ai::Page::Connections
                } else if view.contains("usage") {
                    crate::ai::Page::Usage
                } else {
                    crate::ai::Page::Chat
                };
                let session = &mut app.ai.conversations[app.settings.ai.provider.index()];
                if view.contains("chat") {
                    session.messages=vec![crate::ai::Message{role:"user",content:"Help me make a little room for focused work.".into()},crate::ai::Message{role:"assistant",content:"Choose one task, clear what you don't need, and set a short timer. Keep the next step small enough to start now.\n\nWhat are you working on?".into()}];
                }
                if view.contains("long") {
                    session.messages=vec![crate::ai::Message{role:"user",content:"Can you help me make this workspace easier to read?".into()},crate::ai::Message{role:"assistant",content:"Give the conversation room to breathe. The transcript should use the available window height, with the input staying at the bottom.\n\nStart with the parts you use most. Keep your model and reasoning effort close together, and put secondary actions in a small menu. You can still change them without covering the conversation.\n\nUse the full reading surface for replies. A quiet background, clear text and consistent line spacing make a longer answer easier to follow. There is no need to repeat the provider name or a copy button above every message.\n\nYour chats stay in the sidebar on a wider notch. When the window gets narrow, open the chat list when you need it and return to the conversation after choosing one.\n\nThe composer grows for a few lines, then scrolls within its own area. That keeps a pasted paragraph from pushing the conversation out of view. Select any text to copy it.\n\nResize the notch whenever you need more space; the transcript should grow with it.".into()}];
                }
                if view.contains("markdown") {
                    session.messages=vec![crate::ai::Message{role:"user",content:"Show me a clear example with code and links.".into()},crate::ai::Message{role:"assistant",content:r##"## A clearer answer

The chat now supports **structured text**, *emphasis* and `inline code`.

1. Read the result first.
2. Follow the [documentation](https://example.com/docs) or open the [source file](C:/Example/project/main.rs).

```rust
fn main() {
    let message = "Hello from Notch";
    println!("{message}");
}
```

> Code stays selectable, with syntax colours and a separate surface.

| Feature | Status |
| --- | --- |
| Speaker labels | **Visible** |
| Links | Clickable |
| Code blocks | Highlighted |

Visit https://example.com for more.
"##.into()}];
                }
                if view.contains("polished") {
                    session.messages = vec![
                        crate::ai::Message { role: "user", content: "Help me plan a focused afternoon. I have 90 minutes and a draft to finish.".into() },
                        crate::ai::Message { role: "assistant", content: "Aim for **one finished draft**, with enough time left to read it once.\n\n### A simple plan\n\n1. **10 minutes — outline.** Write the three points the reader needs.\n2. **60 minutes — write.** Work through the outline without polishing each sentence.\n3. **20 minutes — review.** Cut repetition and make the next step clear.\n\nKeep notes in a separate file so small ideas don’t interrupt the draft.".into() },
                        crate::ai::Message { role: "user", content: "What should I do when I get stuck?".into() },
                        crate::ai::Message { role: "assistant", content: "Write the rough version of the next sentence. You can make it better during the review.\n\n- Leave a `TODO` for any fact you need to check.\n- Turn a difficult paragraph into three short points.\n- If you’re still stuck, move to the next part of the outline.\n\n**Keep going for five minutes**, then decide whether a short break would help.".into() },
                    ];
                }
                if view.contains("large-type") { app.settings.ai.chat_text_size = 18; }
                if view.contains("small-type") { app.settings.ai.chat_text_size = 13; }
                if view.contains("attachments") {
                    let path = app.ai.root.join(if view.contains("unavailable") {
                        "missing-attachment.png"
                    } else {
                        "attachment-fixture.png"
                    });
                    if !view.contains("unavailable") {
                        let _ = std::fs::create_dir_all(&app.ai.root);
                        let image = image::RgbaImage::from_fn(720, 400, |x, y| {
                            if (x / 90 + y / 80) % 2 == 0 {
                                image::Rgba([50, 95, 115, 255])
                            } else {
                                image::Rgba([90, 135, 150, 255])
                            }
                        });
                        let _ = image.save(&path);
                    }
                    session.messages=vec![
                        crate::ai::Message{role:"user",content:format!("Can you help me improve this layout?\n\n\\<image name=[Image #1] path=\"{}\"> \\</image>\n\nKeep the controls compact.",path.display())},
                        crate::ai::Message{role:"assistant",content:"Keep related controls together, with the conversation using the remaining space.\n\n**Next step:** simplify the header.".into()}
                    ];
                }
                if view.contains("activity") {
                    session.messages=vec![
                        crate::ai::Message{role:"user",content:"Please keep this chat current and easy to read.".into()},
                        crate::ai::Message{role:"assistant",content:"Reading the latest messages from this PC.".into()},
                        crate::ai::Message{role:"assistant",content:"Checking the final reply and its formatting.".into()},
                        crate::ai::Message{role:"assistant",content:"## Up to date\n\n**The latest reply is ready.**\n\n- Messages update while this conversation is open.\n- Your reading position stays put.\n- Progress updates are grouped above the answer.\n\nUse the [documentation](https://example.com/docs) for details.".into()}
                    ];
                }
                if view.contains("protocol") {
                    session.messages=vec![
                        crate::ai::Message{role:"user",content:"<environment_context>fixture metadata</environment_context>".into()},
                        crate::ai::Message{role:"user",content:r#"<send_user_message_question_reply>[{"questionItemId":"internal-fixture","question":"Which AI connections should be available?","answer":"Let the user choose ChatGPT, Claude, OpenRouter or local models."}]</send_user_message_question_reply>"#.into()},
                        crate::ai::Message{role:"assistant",content:"All four connections are available. Choose a provider on the left to continue.\n\n- Your chats stay with their provider.\n- Copy the conversation from its options menu.".into()}
                    ];
                }
                if view.contains("draft") {
                    session.draft = "A long draft should stay inside the composer. ".repeat(90);
                }
                if view.contains("empty") {
                    session.messages.clear();
                }
                if view.contains("usage") {
                    session.usage = crate::ai::Usage {
                        input: 12480,
                        output: 2160,
                        cached: 8400,
                        cost: None,
                    };
                    session.account = crate::ai::Account {
                        status: "Codex limit snapshot".into(),
                        source: "Preview fixture · sample provider data".into(),
                        observed: Some(chrono::Utc::now().timestamp()),
                        limits: vec![
                            crate::ai::Limit {
                                label: "5-hour window".into(),
                                used: Some(34.0),
                                resets: Some(chrono::Utc::now().timestamp() + 7200),
                                ..Default::default()
                            },
                            crate::ai::Limit {
                                label: "Weekly window".into(),
                                used: Some(61.0),
                                resets: Some(chrono::Utc::now().timestamp() + 172800),
                                ..Default::default()
                            },
                        ],
                        ready: Some(true),
                        plan: "pro".into(),
                        ..Default::default()
                    };
                    session.metrics.models = vec![crate::ai::ModelUsage {
                        model: if app.settings.ai.provider == crate::ai::Provider::Claude {
                            "Sonnet"
                        } else {
                            "Provider default"
                        }
                        .into(),
                        tokens: 14640,
                        requests: 12,
                        cost: None,
                    }];
                    session.metrics.reports = 12;
                    let today = chrono::Local::now().date_naive();
                    let days: Vec<_> = (0..91)
                        .map(|i| crate::ai::Daily {
                            date: (today - chrono::Days::new(i))
                                .format("%Y-%m-%d")
                                .to_string(),
                            tokens: if i % 7 == 0 {
                                0
                            } else {
                                (i * 791 + 1081) % 45000
                            },
                        })
                        .collect();
                    if app.settings.ai.provider == crate::ai::Provider::Codex {
                        session.account.status = "ChatGPT connected".into();
                        session.account.days = days;
                        session.account.streak = Some(12);
                        session.account.lifetime_tokens = Some(2930000);
                        session.account.reset_credits = Some(2);
                        session.account.reset_expiry =
                            Some(chrono::Utc::now().timestamp() + 6 * 86400);
                    } else {
                        session.account.plan.clear();
                        session.metrics.days = vec![crate::ai::Daily {
                            date: today.format("%Y-%m-%d").to_string(),
                            tokens: 14640,
                        }];
                        if app.settings.ai.provider == crate::ai::Provider::Local {
                            session.account.status = "Local server connected".into();
                            session.account.limits.clear();
                            session.models = vec!["local-model".into()];
                        }
                        if app.settings.ai.provider == crate::ai::Provider::Claude {
                            session.account.status = "Claude Code connected".into();
                            session.account.limits.truncate(1);
                        }
                        if app.settings.ai.provider == crate::ai::Provider::OpenRouter {
                            session.account.status = "OpenRouter connected".into();
                            session.account.limits = vec![crate::ai::Limit {
                                label: "Key budget".into(),
                                remaining: Some(40.0),
                                total: Some(100.0),
                                used: Some(60.0),
                                ..Default::default()
                            }];
                            session.usage.cost = Some(0.084);
                        }
                    }
                }
                session.capabilities = vec![crate::ai::ModelOption {
                    id: "gpt-6.2-sol".into(),
                    default: true,
                    efforts: vec!["low".into(), "medium".into(), "high".into(), "xhigh".into()],
                }];
                session.models = session.capabilities.iter().map(|m| m.id.clone()).collect();
                if view.contains("usage") && app.settings.ai.provider == crate::ai::Provider::Codex
                {
                    session.account.lifetime_tokens = Some(28_697_300_000);
                    session.account.chats = vec![
                        crate::ai::ChatUsage {
                            id: "demo-one".into(),
                            title: "Notch layout".into(),
                            project: "Windows Custom".into(),
                            model: "gpt-6.2-sol".into(),
                            estimated_usd: Some(12.54),
                            groups: vec![crate::ai::UsageGroup {
                                model: "gpt-6.2-sol".into(),
                                input: 3_100_000,
                                cached: 1_900_000,
                                output: 110_000,
                                ..Default::default()
                            }],
                            ..Default::default()
                        },
                        crate::ai::ChatUsage {
                            id: "demo-two".into(),
                            title: "Dashboard research".into(),
                            project: "Notes".into(),
                            model: "gpt-6.2-astra".into(),
                            groups: vec![crate::ai::UsageGroup {
                                model: "gpt-6.2-astra".into(),
                                input: 2_000_000,
                                cached: 1_500_000,
                                output: 40_000,
                                ..Default::default()
                            }],
                            ..Default::default()
                        },
                        crate::ai::ChatUsage {
                            id: "demo-three".into(),
                            title: "Earlier chat".into(),
                            project: "Notes".into(),
                            ..Default::default()
                        },
                    ];
                    if view.contains("selected") {
                        app.settings.ai.scope_thread = Some("demo-one".into());
                        session.account.selected_chat = Some(session.account.chats[0].clone());
                    }
                    if view.contains("current") {
                        app.ai.overview_notch = true;
                    }
                    if view.contains("reset") {
                        app.ai.reset_review = true;
                    }
                }
                if view.contains("archives") {
                    app.ai.page = crate::ai::Page::Archives;
                    app.ai.archives=vec![crate::ai_archive::ArchivedChat{id:7,provider:app.settings.ai.provider,title:"A quieter workspace".into(),model:"gpt-6.2-sol".into(),effort:"high".into(),created:chrono::Utc::now().timestamp(),messages:vec![crate::ai_archive::SavedMessage{role:"user".into(),content:"Help me plan my afternoon.".into()},crate::ai_archive::SavedMessage{role:"assistant".into(),content:"Start with one focused block. Leave a little space between tasks.".into()}],draft:"My next task is…".into(),usage:crate::ai::Usage{input:12480,output:2160,cached:8400,cost:None}}];
                    if view.contains("detail") {
                        app.ai.archive_view = Some(7);
                    }
                }
                if app.settings.ai.provider == crate::ai::Provider::Claude {
                    session.capabilities = crate::ai_claude::models(
                        &serde_json::json!({"models":[{"value":"default","supportedEffortLevels":["low","medium","high","max"]},{"value":"opus","supportedEffortLevels":["low","medium","high","xhigh","max"]},{"value":"sonnet","supportedEffortLevels":["low","medium","high"]},{"value":"haiku"}]}),
                    );
                    session.models = session.capabilities.iter().map(|m| m.id.clone()).collect();
                    if view.contains("usage") {
                        session.account.days = (0..35)
                            .map(|i| crate::ai::Daily {
                                date: (chrono::Local::now().date_naive() - chrono::Days::new(i))
                                    .format("%Y-%m-%d")
                                    .to_string(),
                                tokens: if i % 3 == 0 { 0 } else { (i + 1) * 1300 },
                            })
                            .collect();
                        session.account.chats = vec![crate::ai::ChatUsage {
                            id: "claude-one".into(),
                            title: "Local research".into(),
                            project: "Notes".into(),
                            groups: vec![crate::ai::UsageGroup {
                                model: "claude-opus-4-8".into(),
                                input: 1_200_000,
                                cached: 800_000,
                                cache_write: 100_000,
                                output: 40_000,
                                ..Default::default()
                            }],
                            ..Default::default()
                        }];
                    }
                }
                if view.contains("chat") {
                    app.ai.archives = vec![crate::ai_archive::ArchivedChat {
                        id: 7,
                        provider: app.settings.ai.provider,
                        title: "A quieter workspace".into(),
                        model: String::new(),
                        effort: "high".into(),
                        created: chrono::Utc::now().timestamp(),
                        messages: vec![],
                        draft: String::new(),
                        usage: Default::default(),
                    }];
                    let provider = app.settings.ai.provider;
                    app.ai.library[provider.index()] = vec![
                        crate::ai_local::preview_chat(provider, "pc-one", "Design notes"),
                        crate::ai_local::preview_chat(provider, "pc-two", "A project on this PC"),
                    ];
                    if view.contains("pc") {
                        app.ai.sidebar_pc = true;
                    }
                    if view.contains("reader") {
                        app.ai.local_view =
                            Some(std::sync::Arc::new(crate::ai_local::Loaded::preview(
                                app.ai.library[provider.index()][0].clone(),
                                session.messages.clone(),
                            )));
                    }
                    if view.contains("activity") {
                        if let Some(view) = &mut app.ai.local_view {
                            std::sync::Arc::make_mut(view).progress =
                                vec![false, true, true, false];
                        }
                    }
                    if view.contains("pending") {
                        if let Some(view) = app.ai.local_view.clone() {
                            let mut next = (*view).clone();
                            next.messages.push(crate::ai::Message {
                                role: "assistant",
                                content: "**A newer reply is available.**".into(),
                            });
                            next.progress.push(false);
                            app.ai.local_pending = Some(std::sync::Arc::new(next));
                        }
                    }
                    if view.contains("no-sidebar") {
                        app.ai.sidebar_open = false;
                    }
                }
                if view.contains("drawer") {
                    app.ai.sidebar_narrow_open = true;
                }
                if view.contains("saved") {
                    if let Some(chat) = app.ai.archives.first_mut() {
                        chat.messages = session
                            .messages
                            .iter()
                            .map(|m| crate::ai_archive::SavedMessage {
                                role: m.role.into(),
                                content: m.content.clone(),
                            })
                            .collect();
                    }
                    app.ai.archive_view = Some(7);
                    if view.contains("saved-page") {
                        app.ai.page = crate::ai::Page::Archives;
                    }
                }
                if view.contains("missing") {
                    session.error =
                        "Couldn’t find the Codex engine. Install the CLI or browse to codex.exe."
                            .into();
                    session.account.ready = Some(false);
                }
                if view.contains("signedout") {
                    session.account.status = "Sign in to ChatGPT".into();
                    session.account.ready = Some(false);
                    session.account.limits.clear();
                    session.account.days.clear();
                    session.account.reset_credits = None;
                }
            } else if app
                .preview_view
                .as_deref()
                .is_some_and(|v| v.starts_with("compact-controls"))
            {
                app.settings.compact_previous = true;
                app.settings.compact_play_pause = true;
                app.settings.compact_next = true;
                app.settings.click_to_expand = true;
                if app.preview_view.as_deref() == Some("compact-controls-all") {
                    app.settings.clock_24h = false;
                    app.settings.clock_seconds = true;
                    app.settings.compact_width = 180;
                }
                if app.preview_view.as_deref() == Some("compact-controls-clean") {
                    app.settings.compact_battery = false;
                    app.settings.clock_compact = false;
                    app.settings.compact_title = false;
                }
                app.island.collapse();
            } else if app
                .preview_view
                .as_ref()
                .is_some_and(|view| view.starts_with("clipboard"))
            {
                app.tab = Tab::Clipboard;
                app.seed_preview(&cc.egui_ctx);
                match app.preview_view.as_deref() {
                    Some("clipboard-filtered") => app.clipboard_query = "focus".into(),
                    Some("clipboard-copied") => app.clipboard_copied = Some((40, Instant::now())),
                    Some("clipboard-confirm") => app.confirm_clear = Some(Kind::Text),
                    Some("clipboard-empty") => app.history.clipboard.clear(),
                    Some("clipboard-pinned") | Some("clipboard-pinned-confirm") => {
                        app.history.clipboard[0].pinned = true;
                        app.history.clipboard[4].pinned = true;
                        crate::store::sort_entries(&mut app.history.clipboard);
                        if app.preview_view.as_deref() == Some("clipboard-pinned-confirm") {
                            app.confirm_clear = Some(Kind::Text);
                        }
                    }
                    _ => {}
                }
            } else if app
                .preview_view
                .as_deref()
                .is_some_and(|v| v.starts_with("popup-"))
            {
                let kind = match app.preview_view.as_deref() {
                    Some("popup-volume") => PopupKind::Volume,
                    Some("popup-charging") => PopupKind::Charging,
                    Some("popup-timer") => PopupKind::Timer,
                    _ => PopupKind::Track,
                };
                let (title, detail, level) = match kind {
                    PopupKind::Volume => ("Volume 45%", "Spotify", Some(0.45)),
                    PopupKind::Charging => ("Charging", "87% battery", Some(0.87)),
                    PopupKind::Timer => ("Time’s up", "Timer complete", None),
                    PopupKind::Track => ("Light Switch", "Charlie Puth", None),
                };
                app.popups.push(
                    Notice {
                        kind,
                        title: title.into(),
                        detail: detail.into(),
                        level,
                    },
                    3600.0,
                );
                app.island.collapse();
            } else if app
                .preview_view
                .as_deref()
                .is_some_and(|s| s.contains("sleep-"))
            {
                app.tab = Tab::Media;
                app.sleep_feedback = Some(match app.preview_view.as_deref() {
                    Some("media-sleep-pending") => {
                        let _ = app.sleep.request(0.0, false);
                        SleepFeedback::Pending
                    }
                    Some("media-sleep-accepted") => SleepFeedback::Accepted,
                    _ => SleepFeedback::Failed(
                        "Windows denied the screen-off request (error 5).".into(),
                    ),
                });
                if app.preview_view.as_deref() == Some("compact-sleep-error") {
                    app.island.collapse();
                }
            } else if app
                .preview_view
                .as_deref()
                .is_some_and(|s| s.contains("awake"))
            {
                app.tab = Tab::Media;
                match app.preview_view.as_deref() {
                    Some("media-awake-pending") => app.awake_pending = true,
                    Some("media-awake-error") => {
                        app.awake_error = "Windows didn't accept the Keep awake change.".into()
                    }
                    _ => app.awake_on = true,
                }
                if app.preview_view.as_deref() == Some("compact-awake") {
                    app.island.collapse();
                }
            } else if app.preview_view.as_deref() == Some("media-mic-muted") {
                app.tab = Tab::Media;
                app.mic_muted = Some(true);
            } else if app
                .preview_view
                .as_deref()
                .is_some_and(|s| s.starts_with("media-spotify"))
            {
                app.tab = Tab::Media;
                let view = app.preview_view.as_deref().unwrap();
                if let Some(audio) = app.audio.as_mut() {
                    audio.volume = 0.26;
                    audio.control = match view {
                        "media-spotify-remote" => {
                            AudioControl::Unavailable(AudioUnavailable::NoLocalAudio)
                        }
                        "media-spotify-disabled" => {
                            AudioControl::Unavailable(AudioUnavailable::SpotifyDisabled)
                        }
                        "media-spotify-unavailable" => {
                            AudioControl::Unavailable(AudioUnavailable::SpotifyControlMissing)
                        }
                        _ => AudioControl::Spotify,
                    };
                }
                if view == "media-spotify-failed" {
                    app.volume_error = "Spotify didn't confirm the volume change.".into();
                }
            } else if app.preview_view.as_deref() == Some("media-mixer") {
                app.tab = Tab::Media;
                app.media.source_id = "VLC.exe".into();
                if let Some(audio) = app.audio.as_mut() {
                    audio.source_id = "VLC.exe".into();
                    audio.app_name = "VLC".into();
                    audio.control = AudioControl::AppMixer;
                }
            } else if matches!(
                app.preview_view.as_deref(),
                Some("home-spatial") | Some("seek-test")
            ) {
                app.tab = Tab::Media;
                app.seed_preview(&cc.egui_ctx);
                app.artwork = app.textures.get(&1).cloned();
                if app.preview_view.as_deref() == Some("seek-test") {
                    app.seek_preview = Some(SeekPreview::default());
                }
            } else if app.preview_view.as_deref() == Some("media") {
                app.tab = Tab::Media;
            } else if matches!(
                app.preview_view.as_deref(),
                Some("shelf-pinned") | Some("images-pinned") | Some("images-many")
            ) {
                app.seed_preview(&cc.egui_ctx);
                app.tab = if app.preview_view.as_deref() == Some("shelf-pinned") {
                    Tab::Files
                } else {
                    Tab::Images
                };
                app.history.shelf[0].pinned = true;
                app.history.images[0].pinned = true;
                if app.preview_view.as_deref() == Some("images-many") {
                    let samples = app.history.images.clone();
                    app.history.images = (0..18)
                        .map(|i| {
                            let mut e = samples[i % 4].clone();
                            let old = e.id;
                            e.id = 100 + i as u64;
                            e.label = format!("Capture 03 Dec 11:{i:02}");
                            if let Some(t) = app.textures.get(&old).cloned() {
                                app.textures.insert(e.id, t);
                            }
                            e
                        })
                        .collect();
                }
            } else if app
                .preview_view
                .as_deref()
                .is_some_and(|view| view.starts_with("home-"))
            {
                app.tab = Tab::Media;
                if app.preview_view.as_deref() != Some("home-empty") {
                    app.seed_preview(&cc.egui_ctx);
                }
                if app.preview_view.as_deref() == Some("home-editor") {
                    app.tab = Tab::Settings;
                    app.settings_section = SettingsSection::Home;
                }
                if app.preview_view.as_deref() == Some("home-copy") {
                    app.clipboard_copied = Some((69, Instant::now()));
                }
            } else if app.preview_view.as_deref() == Some("media-capture") {
                app.tab = Tab::Media;
                app.seed_preview(&cc.egui_ctx);
            } else if app.preview_view.as_deref() == Some("resize-test") {
                app.tab = Tab::Settings;
                app.resize_test = Some(ResizeTest::default());
            } else if app.preview_view.as_deref() == Some("resize-compact") {
                app.resize_edit = Some(ResizeTarget::Compact);
                app.island.collapse();
            } else if app
                .preview_view
                .as_deref()
                .is_some_and(|v| v.starts_with("settings"))
            {
                app.tab = Tab::Settings;
                app.settings_section = match app.preview_view.as_deref() {
                    Some("settings-clock") => SettingsSection::Clock,
                    Some("settings-home") => SettingsSection::Home,
                    Some("settings-behaviour") => SettingsSection::Behaviour,
                    Some("settings-history") => SettingsSection::History,
                    Some("settings-system") => SettingsSection::System,
                    Some("settings-about") => SettingsSection::About,
                    Some("settings-about-import") => {
                        app.updates.import_candidate =
                            Some(PathBuf::from("C:\\NotchBackups\\Notch-0.27.0-20261203"));
                        SettingsSection::About
                    }
                    Some("settings-about-installed") => {
                        app.installed_copy = true;
                        app.data_root =
                            PathBuf::from("C:\\Users\\You\\AppData\\Local\\Notch\\UserData");
                        SettingsSection::About
                    }
                    Some("settings-about-notes") => {
                        app.updates.notes_open = true;
                        SettingsSection::About
                    }
                    Some("settings-about-available") => {
                        app.updates.state = crate::releases::Check::Available {
                            version: "0.28.0".into(),
                            notes: "Example release notes for the preview fixture.".into(),
                            bytes: 8_100_000,
                        };
                        app.updates.checked_at = Some("15:42".into());
                        app.updates.source = "Local release folder".into();
                        SettingsSection::About
                    }
                    Some("settings-about-error") => {
                        app.updates.state=crate::releases::Check::Failed("Couldn't reach the release server. Check your connection and try again.".into());
                        SettingsSection::About
                    }
                    Some("settings-startup-error") => {
                        app.startup_state = None;
                        app.startup_error =
                            "Couldn't read Windows startup settings: access is denied.".into();
                        SettingsSection::System
                    }
                    Some("settings-shortcuts-recording") => {
                        app.shortcut_recording = Some(ShortcutAction::Clipboard);
                        SettingsSection::System
                    }
                    Some("settings-privacy") => {
                        app.settings.excluded_apps =
                            vec!["keepassxc.exe".into(), "1password.exe".into()];
                        app.settings.history_expiry_hours = 24;
                        SettingsSection::History
                    }
                    Some("settings-resize") => {
                        app.resize_edit = Some(ResizeTarget::Panel);
                        SettingsSection::Layout
                    }
                    _ => SettingsSection::Layout,
                };
            } else if app.preview_view.as_deref() == Some("compact-clock") {
                app.tab = Tab::Media;
                app.media = Media::default();
                app.island.reveal();
            } else if app.preview_view.as_deref() == Some("compact-artwork") {
                app.tab = Tab::Media;
                app.seed_preview(&cc.egui_ctx);
                app.artwork = app.textures.get(&1).cloned();
                app.island.reveal();
            } else if app.preview_view.as_deref() == Some("search") {
                app.tab = Tab::Search;
                app.query = "notes".into();
                app.results = vec![
                    ("Notes.txt".into(), PathBuf::from("C:/Demo/Notes.txt")),
                    (
                        "Project notes.md".into(),
                        PathBuf::from("C:/Demo/Project notes.md"),
                    ),
                ];
            } else if let Some(view) = app.preview_view.as_deref() {
                app.tab = Tab::Timer;
                app.timer.length =
                    Duration::from_secs(if view == "timer-ready" { 900 } else { 1500 });
                app.timer.left = match view {
                    "timer-running" => Duration::from_secs(18 * 60 + 42),
                    "timer-paused" => Duration::from_secs(12 * 60 + 34),
                    "timer-complete" => Duration::ZERO,
                    "timer-hours" => Duration::from_secs(3723),
                    _ => app.timer.length,
                };
                if view == "timer-min" {
                    app.timer.configure(1);
                }
                if view == "timer-max" {
                    app.timer.configure(crate::timer::MAX_SECONDS);
                }
                if view == "timer-pomodoro" {
                    app.timer_page.mode = crate::timer_view::Mode::Pomodoro;
                }
                if view == "timer-stopwatch" {
                    app.timer_page.mode = crate::timer_view::Mode::Stopwatch;
                }
                if view == "timer-custom" {
                    app.timer_page.custom_open = true;
                }
                if view == "timer-hours" {
                    app.timer.length = Duration::from_secs(7200);
                }
                if view == "timer-running" || view == "timer-hours" {
                    app.timer.end = Some(Instant::now() + app.timer.left);
                }
            }
        }
        if app
            .preview_view
            .as_deref()
            .is_some_and(|v| v.contains("all-usage"))
        {
            app.ai.page = crate::ai::Page::Usage;
            app.ai.overview_checked = true;
            for provider in crate::ai::Provider::ALL {
                let session = &mut app.ai.conversations[provider.index()];
                let today = chrono::Local::now().date_naive();
                session.account = crate::ai::Account {
                    ready: Some(true),
                    source: if provider == crate::ai::Provider::Claude {
                        "Local Claude Code transcripts · bounded history".into()
                    } else {
                        "Provider-reported usage · available records".into()
                    },
                    observed: Some(chrono::Utc::now().timestamp()),
                    ..Default::default()
                };
                if provider != crate::ai::Provider::Local {
                    session.account.limits = vec![crate::ai::Limit {
                        label: if provider == crate::ai::Provider::OpenRouter {
                            "Key budget".into()
                        } else {
                            "Weekly".into()
                        },
                        used: Some(22. + provider.index() as f32 * 11.),
                        resets: Some(chrono::Utc::now().timestamp() + 7200),
                        ..Default::default()
                    }];
                }
                if provider == crate::ai::Provider::OpenRouter {
                    session.account.reported_spend = Some(18.75);
                    session.account.spend_scope =
                        "API key · all time · excludes external BYOK".into();
                }
                if matches!(
                    provider,
                    crate::ai::Provider::Codex | crate::ai::Provider::Claude
                ) {
                    session.account.chats = vec![crate::ai::ChatUsage {
                        id: format!("fixture-{}", provider.index()),
                        title: "Readable project history".into(),
                        project: "Notch".into(),
                        groups: vec![crate::ai::UsageGroup {
                            model: if provider == crate::ai::Provider::Codex {
                                "gpt-6.2-sol".into()
                            } else {
                                "claude-opus-5-5".into()
                            },
                            input: 2_000_000,
                            cached: 1_600_000,
                            output: 120_000,
                            long_context: Some(false),
                            ..Default::default()
                        }],
                        ..Default::default()
                    }];
                }
                session.account.days = (0..91)
                    .filter(|i| i % 3 != provider.index() as u64 % 3)
                    .map(|i| crate::ai::Daily {
                        date: (today - chrono::Days::new(i)).to_string(),
                        tokens: if i % 9 == 0 {
                            0
                        } else {
                            (i + 1) * 791 * (provider.index() as u64 + 1)
                        },
                    })
                    .collect();
            }
        }
        if app
            .preview_view
            .as_deref()
            .is_some_and(|v| v.contains("all-usage-details"))
        {
            app.ai.overview_provider = Some(crate::ai::Provider::Codex);
            if app
                .preview_view
                .as_deref()
                .is_some_and(|v| v.contains("selected"))
            {
                app.settings.ai.scope_thread = Some("fixture-0".into());
            }
            if app
                .preview_view
                .as_deref()
                .is_some_and(|v| v.contains("notch"))
            {
                app.ai.overview_notch = true;
            }
        }
        if app.preview.is_some() {
            let view=app.preview_view.as_deref().unwrap_or("");
            if view.contains("ai-chat") && view.contains("find-tool") {
                app.ai.tools.find.open=true;
                app.ai.tools.find.query="TODO".into();
            }
            if view.contains("ai-chat") && view.contains("edit-tool") {
                app.ai.tools.edit=Some(crate::ai_tools::Edit{provider:app.settings.ai.provider,index:0,text:"Please revise this plan into three clear steps.".into()});
            }
            if view.contains("ai-chat") && view.contains("compare-tool") {
                let context=vec![crate::ai::Message{role:"user",content:"Help me plan 90 minutes of focused writing.".into()}];
                app.ai.tools.compare.prepare(&app.settings.ai,context,&app.ai.conversations);
                if !view.contains("configure") {
                    let c=&mut app.ai.tools.compare;c.configure=false;
                    for i in 0..2 {
                        c.replies[i].prefs.set_model(format!("Model {}",if i==0{"A"}else{"B"}));
                        c.replies[i].finished=true;
                    }
                    c.replies[0].text="Start with **one clear outcome**.\n\n1. Outline the draft for 10 minutes.\n2. Write for 60 minutes.\n3. Review for 20 minutes.\n\nKeep a short list of facts to check afterwards.".into();
                    c.replies[1].text="Use three focused stages:\n\n- **Prepare:** pick the reader and the main point.\n- **Write:** follow the outline without polishing.\n- **Review:** cut repetition and check the next step.\n\nLeave a `TODO` when a detail needs research.".into();
                }
            }
        }
        if app.preview.is_some() && app.preview_view.as_deref().is_some_and(|v|v.starts_with("calendar")||v.starts_with("home-tools")) {
            app.tab=if app.preview_view.as_deref().is_some_and(|v|v.starts_with("home-tools")){Tab::Media}else{Tab::Calendar};app.calendar.busy=false;let now=chrono::Utc::now().timestamp();
            app.calendar.view.sources=vec![crate::calendar::Source{id:1,name:"Work".into(),subscription:false,updated:now,connected:true,error:String::new()}];
            app.calendar.view.events=vec![crate::calendar_parse::Event{uid:"meeting".into(),title:"Design review".into(),location:"Studio".into(),start:now+780,end:now+2580,all_day:false,join:Some("https://meet.google.com/example-room".into()),source:1},crate::calendar_parse::Event{uid:"planning".into(),title:"Plan the next release".into(),location:String::new(),start:now+7200,end:now+9000,all_day:false,join:None,source:1}];
            if app.preview_view.as_deref().is_some_and(|v|v.contains("subscribe")){app.calendar.adding=true;}
            if app.preview_view.as_deref().is_some_and(|v|v.contains("12h")){app.settings.clock_24h=false;}
            if app.preview_view.as_deref()==Some("calendar-empty"){app.calendar.view=crate::calendar::View::default();}
        }
        if app.preview.is_some() && app.preview_view.as_deref().is_some_and(|v|v.starts_with("transfers")||v=="compact-transfer"||v.starts_with("home-tools")) {
            app.tab=if app.preview_view.as_deref().is_some_and(|v|v.starts_with("home-tools")){Tab::Media}else{Tab::Transfers};
            app.transfers.records=vec![crate::transfers::Record{id:1,name:"Session recordings.zip".into(),kind:"Download".into(),state:crate::transfers::State::Running,done:28*1024*1024,total:Some(80*1024*1024),path:None,error:String::new(),at:0},crate::transfers::Record{id:2,name:"Project notes.pdf".into(),kind:"Copy".into(),state:crate::transfers::State::Complete,done:2350000,total:Some(2350000),path:Some(PathBuf::from("C:/Demo/Project notes.pdf")),error:String::new(),at:0}];
            if app.preview_view.as_deref()==Some("transfers-add"){app.transfers.adding=true;app.transfers.folder=Some(PathBuf::from("C:/Demo/Downloads"));}
            if app.preview_view.as_deref()==Some("compact-transfer"){app.island.collapse();app.motion=PanelMotion::new();}
            app.transfers.preview_rate(1);
            if app.preview_view.as_deref()==Some("transfers-empty"){app.transfers.records.clear();}
            if app.preview_view.as_deref()==Some("transfers-many"){let source=app.transfers.records[1].clone();app.transfers.records=(0..20).map(|i|{let mut r=source.clone();r.id=100+i;r.name=format!("Project notes {:02}.pdf",i+1);r}).collect();}
            if app.preview_view.as_deref().is_some_and(|v|v.contains("warning")){app.transfers.records[1].error="Copy saved. The source changed or couldn't be removed; both files were kept.".into();app.transfers.records[1].kind="Move".into();}
        }
        if app.preview.is_some() && app.preview_view.as_deref().is_some_and(|v|v.starts_with("notes")||v.starts_with("home-tools")) {
            app.tab=if app.preview_view.as_deref().is_some_and(|v|v.starts_with("home-tools")){Tab::Media}else{Tab::Notes};
            app.notes.book.notes=vec![crate::notes::Note{id:1,title:"A quieter workspace".into(),text:"One task at a time.\n\nKeep the next step small enough to start now.".into(),pinned:true,updated:1,items:vec![crate::notes::Item{text:"Finish the draft".into(),done:false},crate::notes::Item{text:"Clear the desk".into(),done:true}],deleted:false},crate::notes::Note{id:2,title:"Ideas for later".into(),text:"Leave useful thoughts here without losing your focus.".into(),pinned:false,updated:0,items:vec![],deleted:false}];
            app.notes.selected=Some(1);
            app.notes.browse=!app.preview_view.as_deref().is_some_and(|v|v.contains("editor"));
            if app.preview_view.as_deref().is_some_and(|v|v.contains("notes-find")){app.notes.search="later".into();app.notes.selected=None;}
            if app.preview_view.as_deref()==Some("notes-empty"){app.notes.book.notes.clear();app.notes.selected=None;}
        }
        if app.preview.is_some()
            && matches!(
                app.preview_view.as_deref(),
                Some("home-polish-test") | Some("timer-polish-test") | Some("wheel-polish-test")
            )
        {
            let wheel = app.preview_view.as_deref() == Some("wheel-polish-test");
            let timer = wheel || app.preview_view.as_deref() == Some("timer-polish-test");
            if wheel {
                app.timer.configure(900);
            }
            app.polish_preview = Some(PolishPreview {
                timer,
                wheel,
                ..Default::default()
            });
            app.tab = if timer { Tab::Timer } else { Tab::Settings };
            app.settings_section = SettingsSection::Home;
        }
        if app.preview.is_some() && std::env::args().any(|arg| arg == "--preview-collapsed") {
            app.island.reveal();
        }
        if app.preview.is_some() {
            if app
                .preview_view
                .as_deref()
                .is_some_and(|v| v.ends_with("-top"))
            {
                cc.egui_ctx
                    .data_mut(|d| d.insert_temp(egui::Id::new("ai-preview-transcript-top"), true));
            }
            if std::env::args().any(|arg| arg == "--preview-copy-feedback") {
                app.copy_notice = Some(Instant::now());
                app.selected = app.history.images.first().map(|e| e.id);
            }
            if std::env::args().any(|arg| arg == "--preview-short-title") {
                app.media.title = "Sky".into();
            }
            if std::env::args().any(|arg| arg == "--preview-awake") {
                app.awake_on = true;
            }
            if std::env::args().any(|arg| arg == "--preview-live-stream") {
                app.media.duration = 0.0;
            }
            if std::env::args().any(|arg| arg == "--preview-long-track") {
                app.media.duration = 3600.;
            }
            if std::env::args().any(|arg| arg == "--preview-no-seek") {
                app.media.seek = false;
            }
            app.waveform.select(&app.media);
            if std::env::args().any(|arg| arg == "--preview-waveform")
                && crate::waveform::eligible(app.media.duration)
            {
                app.waveform.peaks = (0..crate::waveform::BINS)
                    .map(|i| {
                        let t = i as f64 / crate::waveform::BINS as f64 * app.media.duration;
                        if std::env::args().any(|arg| arg == "--preview-partial-waveform")
                            && t > app.media.position
                        {
                            None
                        } else {
                            Some(if t < 30. {
                                0.
                            } else {
                                0.12 + ((i as f32 * 0.19).sin() * (i as f32 * 0.67).cos()).abs()
                                    * 0.7
                            })
                        }
                    })
                    .collect();
                app.waveform.complete =
                    !std::env::args().any(|arg| arg == "--preview-partial-waveform");
            }
        }
        if app.preview.is_none() && std::env::args().any(|arg| arg == "--import-data") {
            app.tab = Tab::Settings;
            app.settings_section = SettingsSection::About;
            app.island.open(0.0);
            app.updates.data_message =
                "Data imported. The source folder was kept untouched.".into();
        }
        app
    }
    fn send(&self, command: Command) {
        if matches!(&command, Command::Settings(_)) {
            self.settings_write_requests
                .set(self.settings_write_requests.get() + 1);
        }
        let _ = self.workers.tx.send(command);
    }
    fn media_command(&mut self, command: MediaCommand) {
        self.ui_ctx.request_repaint();
        if let MediaCommand::Action(action, position) = command {
            let (id, native) = self.playback_feedback.begin(
                &self.media.source_id,
                self.media.playing,
                action,
                Instant::now(),
            );
            if action == "play" {
                let position = self.scrub.value(&self.media, Instant::now());
                self.media.position = position;
                self.media.playing = !self.media.playing;
                self.scrub.playback_changed(&self.media, Instant::now());
            }
            if action == "seek" {
                self.scrub
                    .submitted(id, position, &self.media, Instant::now());
                if let Some(test) = self.seek_preview.as_mut() {
                    test.commands.push(position);
                }
            }
            if self.preview.is_none()
                && self
                    .workers
                    .playback
                    .send(crate::playback::Request {
                        id,
                        source: self.media.source_id.clone(),
                        action: native,
                        position,
                    })
                    .is_err()
            {
                self.playback_feedback.finish(id, false, &mut self.media);
                self.scrub.finish(id, false);
                self.status = "Playback controls are unavailable.".into();
            }
        } else {
            let _ = self.workers.media.send(command);
        }
    }
    fn show(&mut self, tab: Tab, ctx: &egui::Context) {
        self.shortcut_recording = None;
        self.popups.dismiss();
        self.resize_edit = None;
        if let Some(drag) = self.resize_drag.take() {
            drag.cancel(&mut self.settings);
            self.queue_settings_save();
        }
        self.hide.show(self.started.elapsed().as_secs_f64());
        self.island.open(self.started.elapsed().as_secs_f64());
        self.tab = tab;
        if tab == Tab::Search {
            self.instant_transition = true;
            self.focus_search = true;
            let _ = self.workers.search.send(self.query.clone());
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
    }
    fn audio_snapshot(&mut self, audio: Option<AppAudio>) {
        if audio.as_ref().is_none_or(|a| !a.controllable()) {
            self.volume_edit.cancel();
        }
        self.audio = audio;
    }
    fn events(&mut self, ctx: &egui::Context) {
        self.ai.poll(ctx);
        let import_was_pending = self.updates.import_candidate.is_some();
        self.updates.poll();
        if !import_was_pending && self.updates.import_candidate.is_some() {
            self.tab = Tab::Settings;
            self.settings_section = SettingsSection::About;
            self.island.open(self.started.elapsed().as_secs_f64());
        }
        while let Ok(event) = self.workers.rx.try_recv() {
            match event {
                Event::Backup(result) => {
                    self.updates.data_busy = false;
                    match result {
                        Ok(path) => {
                            self.updates.last_backup = Some(path);
                            self.updates.data_message="Backup saved. Your encrypted history, settings and images are included.".into();
                        }
                        Err(error) => self.updates.data_message = error,
                    }
                }
                Event::History(history) => {
                    let ids: HashSet<_> = history
                        .images
                        .iter()
                        .chain(&history.shelf)
                        .map(|e| e.id)
                        .collect();
                    self.textures.retain(|id, _| ids.contains(id));
                    self.requested.retain(|id| ids.contains(id));
                    self.history = history;
                }
                Event::Picture(id, pixels) => {
                    self.textures
                        .insert(id, texture(ctx, format!("capture-{id}"), pixels));
                }
                Event::Status(status) => self.status = status,
                Event::KeepAwake(result) => {
                    self.awake_pending = false;
                    match result {
                        Ok(active) => {
                            self.awake_on = active;
                            if !self.awake_error.is_empty() && self.status == self.awake_error {
                                self.status.clear();
                            }
                            self.awake_error.clear();
                        }
                        Err(error) => {
                            self.status = error.clone();
                            self.awake_error = error;
                        }
                    }
                    self.update_tray_tooltip();
                }
                Event::Startup(result) => {
                    self.startup_pending = false;
                    match result {
                        Ok(state) => {
                            self.startup_state = Some(state);
                            self.startup_error.clear();
                        }
                        Err(error) => self.startup_error = error,
                    }
                }
                Event::LockFinished(result) => {
                    self.lock.finish();
                    if let Err(message) = result {
                        self.status = message;
                    }
                }
                Event::Microphone(muted) => {
                    if !self.mic_pending {
                        self.mic_muted = muted;
                    }
                }
                Event::MicApplied(result) => {
                    self.mic_pending = false;
                    match result {
                        Ok(muted) => self.mic_muted = Some(muted),
                        Err(error) => self.status = error,
                    }
                }
                Event::ScreenOffFinished(result) => {
                    self.sleep.finish();
                    let now = self.started.elapsed().as_secs_f64();
                    self.sleep_feedback_until = if result.is_ok() {
                        Some(now + 5.0)
                    } else {
                        None
                    };
                    self.sleep_feedback = Some(match result {
                        Ok(()) => SleepFeedback::Accepted,
                        Err(message) => SleepFeedback::Failed(message),
                    });
                    self.hide.show(now);
                    ctx.request_repaint_after(Duration::from_secs(2));
                }
                Event::Copied(kind, id) => {
                    if kind == Kind::Text {
                        self.clipboard_copied = Some((id, Instant::now()));
                    }
                    self.copy_notice = Some(Instant::now());
                    ctx.request_repaint_after(Duration::from_secs(2));
                }
                Event::Audio(source, audio) => {
                    if source == self.media.source_id {
                        self.popups.observe_audio(
                            audio.as_ref(),
                            self.started.elapsed().as_secs_f64(),
                            &self.settings,
                        );
                        self.audio_snapshot(audio);
                    }
                }
                Event::AudioApplied(source, request, audio, result) => {
                    if source == self.media.source_id && self.volume_edit.finish(&source, request) {
                        self.volume_error = result.err().unwrap_or_default();
                        self.audio_snapshot(audio);
                    }
                }
                Event::PlaybackApplied(id, ok) => {
                    self.scrub.finish(id, ok);
                    let latest = self.playback_feedback.finish(id, ok, &mut self.media);
                    if !ok && latest {
                        self.status = "The media app didn’t accept that command.".into();
                    }
                }
                Event::Media(mut media, battery, audio) => {
                    self.playback_feedback.reconcile(&mut media, Instant::now());
                    self.scrub.observe(&media, Instant::now());
                    self.waveform.select(&media);
                    self.waveform_loader.select(&crate::seek::Track::of(&media));
                    if self.media.source_id != media.source_id {
                        self.volume_error.clear();
                        self.volume_edit.cancel();
                    }
                    self.popups.observe(
                        &media,
                        battery,
                        audio.as_ref(),
                        self.started.elapsed().as_secs_f64(),
                        &self.settings,
                    );
                    let key = format!("{}|{}", media.title, media.artist);
                    if key != self.art_key {
                        self.art_key = key;
                        self.artwork = media
                            .artwork
                            .clone()
                            .map(|p| texture(ctx, "media-art".into(), p));
                    }
                    self.media = media;
                    self.battery = battery;
                    self.audio_snapshot(audio);
                }
                Event::Search(results) => {
                    self.results = results;
                    self.result_index = self.result_index.min(self.results.len().saturating_sub(1));
                }
                Event::WaveSample(track, duration, position, peak) => {
                    self.waveform.sample(&track, duration, position, peak);
                }
            }
        }
        while let Ok(event) = self
            .hotkeys
            .as_ref()
            .and_then(|h| h.events.try_recv().ok())
            .ok_or(())
        {
            match event {
                hotkeys::Event::Error(error) => self.shortcut_error = error,
                hotkeys::Event::Applied(config, result) => {
                    let requested = self.shortcut_registering;
                    self.shortcut_registering = false;
                    match result {
                        Ok(()) if requested => {
                            self.settings.shortcuts = config;
                            self.shortcut_error.clear();
                            self.queue_settings_save();
                        }
                        Err(error) => self.shortcut_error = error,
                        _ => {}
                    }
                }
                hotkeys::Event::Triggered(action, binding) => {
                    if binding == hotkeys::RECOVERY {
                        self.apply_key(1, ctx);
                    } else if let Some(recording) = self.shortcut_recording {
                        self.record_shortcut(recording, binding);
                    } else {
                        self.apply_key(action.command(), ctx);
                    }
                }
            }
        }
        while let Ok(key) = self.keys.try_recv() {
            self.apply_key(key, ctx);
        }
        if self.preview.is_none() && self.timer_page.pomodoro.tick(Instant::now()) {
            self.popups
                .timer(self.started.elapsed().as_secs_f64(), &self.settings);
            self.status = "Pomodoro finished.".into();
        }
        if self.preview.is_none() && self.timer.tick(Instant::now()) {
            self.popups
                .timer(self.started.elapsed().as_secs_f64(), &self.settings);
            self.status = "Timer finished.".into();
            self.update_tray_tooltip();
        }
    }
    fn apply_key(&mut self, key: u8, ctx: &egui::Context) {
        match key {
            1 => {
                self.shortcut_recording = None;
                self.resize_edit = None;
                if let Some(drag) = self.resize_drag.take() {
                    drag.cancel(&mut self.settings);
                    self.queue_settings_save();
                }
                self.hide.show(self.started.elapsed().as_secs_f64());
                self.island.reveal();
            }
            2 => self.show(Tab::Search, ctx),
            3 => self.show(Tab::Media, ctx),
            4 => {
                self.request_capture(false);
            }
            5 => {
                self.shortcut_recording = None;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            6 => self.show(Tab::Clipboard, ctx),
            7 => self.show(Tab::Timer, ctx),
            9 => {
                self.status =
                    "A keyboard shortcut is in use. The tray menu is still available.".into()
            }
            _ => {}
        }
    }
    fn topbar(&mut self, ui: &mut egui::Ui) {
        let narrow = ui.available_width() < 500.0;
        let nav_step = if narrow { 24.0 } else { 26.0 };
        let dock_step = if narrow { 26.0 } else { 28.0 };
        let tabs: Vec<_> = [
            (Tab::Media, Icon::Home, "Home", "home"),
            (Tab::Clipboard, Icon::Clipboard, "Clipboard", "clipboard"),
            (Tab::Images, Icon::Camera, "Images & screenshots", "images"),
            (Tab::Files, Icon::Shelf, "File shelf", "files"),
            (Tab::Timer, Icon::Clock, "Focus timer", "timer"),
            (Tab::Search, Icon::Search, "Search", "search"),
            (Tab::Ai, Icon::Chat, "AI chat & usage", "ai"),
            (Tab::Notes, Icon::File, "Quick Notes", "notes"),
            (Tab::Calendar, Icon::Calendar, "Calendar", "calendar"),
            (Tab::Transfers, Icon::Transfer, "Transfers", "transfers"),
        ]
        .into_iter()
        .filter(|(_, _, _, key)| !self.settings.hidden_tabs.iter().any(|tab| tab == key))
        .collect();
        let battery_space = if self.settings.header_battery {
            if narrow { 76.0 } else { 81.0 }
        } else {
            0.0
        };
        let reserved = dock_step * 4.0
            + 12.0
            + battery_space
            + if self.settings.clock_expanded {
                if narrow { 88.0 } else { 96.0 }
            } else {
                0.0
            };
        let slots = ((ui.available_width() - reserved - 8.0) / nav_step)
            .floor()
            .max(2.0) as usize;
        let mut tabs: Vec<_> = tabs.into_iter().take(slots.saturating_sub(1)).collect();
        tabs.push((Tab::All, Icon::Grid, "All tools", "all"));
        ui.horizontal(|ui| {
            let (rail, _) = ui.allocate_exact_size(
                vec2(tabs.len() as f32 * nav_step + 4.0, 28.0),
                Sense::hover(),
            );
            ui.painter()
                .rect_filled(rail, 10, Color32::from_rgb(16, 16, 18));
            let index = tabs
                .iter()
                .position(|(tab, _, _, _)| *tab == self.tab)
                .unwrap_or(0);
            let dt = ui.input(|i| i.stable_dt).clamp(0.001, 0.06);
            if self.settings.reduce_motion || self.instant_transition || self.tab == Tab::Search {
                self.nav_motion.snap(index as f32 * nav_step);
            } else {
                self.nav_motion.advance(index as f32 * nav_step, dt, 38.0);
            }
            if self.nav_motion.active(index as f32 * nav_step) {
                ui.ctx().request_repaint();
            }
            if tabs.iter().any(|(tab, _, _, _)| *tab == self.tab) {
                let pill = Rect::from_min_size(
                    rail.min + vec2(2.0 + self.nav_motion.value, 2.0),
                    vec2(nav_step - 2.0, 24.0),
                );
                ui.painter()
                    .rect_filled(pill, 8, Color32::from_rgb(33, 33, 36));
                ui.painter().rect_stroke(
                    pill,
                    8,
                    Stroke::new(0.7_f32, Color32::from_white_alpha(15)),
                    StrokeKind::Inside,
                );
            }
            for (i, (tab, icon, name, _)) in tabs.iter().copied().enumerate() {
                let r = Rect::from_min_size(
                    rail.min + vec2(2.0 + i as f32 * nav_step, 2.0),
                    vec2(nav_step - 2.0, 24.0),
                );
                let response = ui.interact(r, ui.id().with(("tab", i)), Sense::click());
                let hover = ui.ctx().animate_bool_with_time(
                    response.id.with("hover"),
                    response.hovered(),
                    motion_time(ui, 0.10),
                );
                if hover > 0.001 {
                    ui.painter()
                        .rect_filled(r, 8, Color32::from_white_alpha((hover * 10.0) as u8));
                }
                let scale = if response.is_pointer_button_down_on() {
                    0.9
                } else {
                    1.0
                };
                let icon_rect = Rect::from_center_size(r.center(), vec2(14.5, 14.5) * scale);
                draw_icon(
                    ui.painter(),
                    icon_rect,
                    icon,
                    if self.tab == tab {
                        WHITE
                    } else {
                        MUTED.lerp_to_gamma(WHITE, hover * 0.8)
                    },
                );
                if response.clicked() {
                    self.tab = tab;
                    self.selected = None;
                    self.confirm_clear = None;
                    if tab == Tab::Search {
                        self.instant_transition = true;
                        self.focus_search = true;
                        let _ = self.workers.search.send(self.query.clone());
                    }
                }
                response.on_hover_text(name);
            }
            let copy_visible = copy_feedback(
                ui,
                Rect::from_min_max(
                    pos2(rail.right() + 8.0, rail.top()),
                    pos2(ui.max_rect().right() - reserved - 8.0, rail.bottom()),
                ),
                self.copy_notice
                    .is_some_and(|t| t.elapsed() < Duration::from_secs(2)),
            );
            ui.ctx()
                .data_mut(|d| d.insert_temp(egui::Id::new("header-copy-feedback"), copy_visible));
            ui.add_space(5.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (dock, _) =
                    ui.allocate_exact_size(vec2(dock_step * 4.0 + 6.0, 28.0), Sense::hover());
                ui.painter().rect_filled(dock, 6, Color32::TRANSPARENT);
                ui.painter().rect_stroke(
                    dock,
                    10,
                    Stroke::new(0.7_f32, Color32::TRANSPARENT),
                    StrokeKind::Inside,
                );
                let slot = |index: f32| {
                    Rect::from_min_size(
                        dock.min + vec2(3.0 + index * dock_step, 2.0),
                        vec2(dock_step, 24.0),
                    )
                };
                let now = self.started.elapsed().as_secs_f64();
                if utility_button(
                    ui,
                    slot(0.0),
                    Icon::Moon,
                    self.sleep.pending(),
                    self.sleep.available(now),
                    if self.sleep.pending() {
                        "Locking & turning screen off…"
                    } else {
                        "Lock Windows & turn off the screen"
                    },
                ) {
                    self.request_sleep(ui.ctx());
                }
                if utility_button(
                    ui,
                    slot(1.0),
                    Icon::Coffee,
                    self.awake_on,
                    !self.awake_pending && !self.sleep.pending(),
                    &self.awake_hint(),
                ) {
                    self.request_keep_awake(ui.ctx());
                }
                if self.awake_on {
                    ui.painter().circle_filled(
                        slot(1.0).right_bottom() - vec2(4.0, 4.0),
                        2.0,
                        GREEN,
                    );
                }
                if utility_button(
                    ui,
                    slot(2.0),
                    Icon::Settings,
                    self.tab == Tab::Settings,
                    true,
                    "Settings",
                ) {
                    self.tab = Tab::Settings;
                }
                if utility_button(
                    ui,
                    slot(3.0),
                    Icon::Collapse,
                    false,
                    self.resize_edit.is_none(),
                    "Back to notch · Esc",
                ) {
                    self.island.collapse();
                }
                ui.add_space(6.0);
                if self.settings.header_battery {
                    self.battery_ui(ui, if narrow { 70.0 } else { 75.0 });
                    ui.add_space(6.0);
                }
                if self.settings.clock_expanded {
                    self.expanded_clock_ui(ui, if narrow { 82.0 } else { 90.0 });
                }
            });
        });
    }

    fn expanded_clock_ui(&self, ui: &mut egui::Ui, width: f32) {
        let (r, response) = ui.allocate_exact_size(vec2(width, 34.0), Sense::hover());
        let time = clock::time(self.local_time.time(), &self.settings);
        if self.settings.clock_date {
            crate::polish::time(
                ui,
                ui.id().with("header-clock-time"),
                r.center() - vec2(0.0, 7.0),
                Align::Center,
                &time,
                heading(12.0),
                WHITE,
                !self.settings.reduce_motion,
                0,
            );
            ui.painter().text(
                r.center() + vec2(0.0, 9.0),
                Align2::CENTER_CENTER,
                clock::date(self.local_time.date_naive()),
                body_font(8.0),
                MUTED,
            );
        } else {
            crate::polish::time(
                ui,
                ui.id().with("header-clock-time"),
                r.center(),
                Align::Center,
                &time,
                heading(12.0),
                WHITE,
                !self.settings.reduce_motion,
                0,
            );
        }
        response.on_hover_text(self.local_time.format("%A, %d %B %Y").to_string());
    }

    fn all_tools_ui(&mut self, ui: &mut egui::Ui) {
        ui.add_space(10.0);
        ui.label(RichText::new("All tools").font(heading(19.0)));
        ui.add_space(14.0);
        let tools = [
            (Tab::Media, Icon::Home, "Home", "Music and your widgets"),
            (
                Tab::Clipboard,
                Icon::Clipboard,
                "Clipboard",
                "Text and image history",
            ),
            (
                Tab::Images,
                Icon::Camera,
                "Captures",
                "Saved screenshots and pictures",
            ),
            (
                Tab::Files,
                Icon::Shelf,
                "File shelf",
                "Files kept within reach",
            ),
            (
                Tab::Timer,
                Icon::Clock,
                "Timer",
                "Timer, focus and stopwatch",
            ),
            (Tab::Search, Icon::Search, "Search", "Apps and local files"),
            (Tab::Ai, Icon::Chat, "AI", "Chat, connections and usage"),
            (Tab::Notes, Icon::File, "Quick Notes", "Notes, checklists and pins"),
            (Tab::Calendar, Icon::Calendar, "Calendar", "Upcoming meetings and events"),
            (Tab::Transfers, Icon::Transfer, "Transfers", "Downloads and file copies"),
            (
                Tab::Settings,
                Icon::Settings,
                "Settings",
                "Make the notch yours",
            ),
        ];
        let mut selected = None;
        ui.columns(2, |columns| {
            for (index, (tab, icon, name, description)) in tools.into_iter().enumerate() {
                let ui = &mut columns[index % 2];
                let (r, response) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 65.0), Sense::click());
                ui.painter().rect_filled(
                    r,
                    10,
                    if response.is_pointer_button_down_on() {
                        Color32::from_rgb(35, 35, 38)
                    } else if response.hovered() {
                        Color32::from_rgb(27, 27, 30)
                    } else {
                        SURFACE
                    },
                );
                if response.has_focus() {
                    ui.painter().rect_stroke(
                        r,
                        10,
                        Stroke::new(1.0_f32, WHITE),
                        StrokeKind::Inside,
                    );
                }
                draw_icon(
                    ui.painter(),
                    Rect::from_center_size(pos2(r.left() + 23.0, r.center().y), vec2(18.0, 18.0)),
                    icon,
                    WHITE,
                );
                paint_single_line(
                    ui,
                    Rect::from_min_max(
                        pos2(r.left() + 45.0, r.top() + 10.0),
                        pos2(r.right() - 8.0, r.top() + 31.0),
                    ),
                    name,
                    heading(12.0),
                    WHITE,
                );
                paint_single_line(
                    ui,
                    Rect::from_min_max(
                        pos2(r.left() + 45.0, r.top() + 32.0),
                        pos2(r.right() - 8.0, r.bottom() - 8.0),
                    ),
                    description,
                    body_font(10.5),
                    MUTED,
                );
                if response.clicked() {
                    selected = Some(tab);
                }
                ui.add_space(8.0);
            }
        });
        if let Some(tab) = selected {
            self.show(tab, ui.ctx());
        }
    }

    fn compact_content(&self) -> (String, bool, Option<String>) {
        let activity = self.active_timer().end.is_some() || self.transfers.glance().is_some() || !self.media.title.is_empty();
        let main_is_clock = (!activity || !self.settings.compact_title)
            && self.settings.clock_compact
            && !self.settings.clock_date;
        let label = if self.active_timer().end.is_some() {
            format!("{} · Timer", countdown(self.active_timer().left))
        } else if let Some(transfer)=self.transfers.glance() {
            if transfer.state==crate::transfers::State::Complete{format!("Done · {}",transfer.name)}else{transfer.fraction().map(|n|format!("{:.0}% · {}",n*100.,transfer.name)).unwrap_or_else(||transfer.name.clone())}
        } else if !self.media.title.is_empty() && self.settings.compact_title {
            self.media.title.clone()
        } else if main_is_clock {
            clock::time(self.local_time.time(), &self.settings)
        } else if self.settings.clock_compact && self.settings.clock_date {
            clock::date(self.local_time.date_naive())
        } else if self.settings.compact_title {
            "Notch".into()
        } else {
            String::new()
        };
        let clock = (self.settings.clock_compact && !main_is_clock)
            .then(|| clock::time(self.local_time.time(), &self.settings));
        (label, main_is_clock, clock)
    }
    fn compact_needed(&self, ctx: &egui::Context) -> f32 {
        let painter = ctx.debug_painter();
        let (label, main_is_clock, clock) = self.compact_content();
        let label_width = painter
            .layout_no_wrap(
                label,
                if main_is_clock {
                    heading(12.0)
                } else {
                    body_font(10.5)
                },
                WHITE,
            )
            .size()
            .x
            .min(if main_is_clock {
                120.0
            } else {
                self.settings.compact_title_width as f32
            });
        let clock = clock.map_or(0.0, |time| {
            painter.layout_no_wrap(time, heading(10.5), WHITE).size().x + 11.0
        });
        let battery = if self.settings.compact_battery {
            painter
                .layout_no_wrap("100%".into(), body_font(9.5), WHITE)
                .size()
                .x
                + 14.0
        } else {
            0.0
        };
        24.0 + if self.settings.compact_artwork {
            28.0
        } else {
            0.0
        } + label_width
            + 6.0
            + clock
            + battery
            + COMPACT_CONTROL_STEP
                * [
                    self.settings.compact_previous,
                    self.settings.compact_play_pause,
                    self.settings.compact_next,
                ]
                .into_iter()
                .filter(|v| *v)
                .count() as f32
            + if self.awake_on {
                COMPACT_AWAKE_WIDTH
            } else {
                0.0
            }
    }
    fn compact_labels(&mut self, ui: &mut egui::Ui, r: Rect) {
        let (label, main_is_clock, clock) = self.compact_content();
        let clock_font = heading(10.5);
        let battery_font = body_font(9.5);
        let battery = self
            .battery
            .percent
            .map(|p| format!("{p}%"))
            .unwrap_or("AC".into());
        let clock_width = clock.as_ref().map_or(0.0, |time| {
            ui.painter()
                .layout_no_wrap(time.clone(), clock_font.clone(), WHITE)
                .size()
                .x
                + 11.0
        });
        let battery_width = ui
            .painter()
            .layout_no_wrap(battery.clone(), battery_font.clone(), MUTED)
            .size()
            .x
            + 11.0;
        let indicator_width = if self.awake_on {
            COMPACT_AWAKE_WIDTH
        } else {
            0.0
        };
        if self.awake_on
            && compact_awake_control(
                ui,
                compact_awake_rect(r),
                !self.awake_pending && !self.sleep.pending(),
                &self.awake_hint(),
            )
        {
            self.request_keep_awake(ui.ctx());
        }
        let mut right = r.right() - indicator_width;
        for (show, icon, enabled, action, hint) in [
            (
                self.settings.compact_next,
                Icon::Next,
                self.media.next,
                "next",
                "Next track",
            ),
            (
                self.settings.compact_play_pause,
                if self.media.playing {
                    Icon::Pause
                } else {
                    Icon::Play
                },
                self.media.toggle,
                "play",
                if self.media.playing { "Pause" } else { "Play" },
            ),
            (
                self.settings.compact_previous,
                Icon::Previous,
                self.media.previous,
                "previous",
                "Previous track",
            ),
        ] {
            if show {
                let button =
                    Rect::from_center_size(pos2(right - 10.0, r.center().y), vec2(25.0, 26.0));
                if utility_button(ui, button, icon, false, enabled, hint) && self.preview.is_none()
                {
                    self.media_command(MediaCommand::Action(action, 0.0));
                }
                right -= COMPACT_CONTROL_STEP;
            }
        }
        let leading = if self.settings.compact_artwork {
            28.0
        } else {
            0.0
        };
        if self.settings.compact_battery {
            ui.painter().text(
                pos2(right, r.center().y),
                Align2::RIGHT_CENTER,
                battery,
                battery_font,
                MUTED,
            );
            right -= battery_width;
        }
        if let Some(time) = clock {
            ui.painter().text(
                pos2(right, r.center().y),
                Align2::RIGHT_CENTER,
                time,
                clock_font,
                WHITE.gamma_multiply(0.9),
            );
            right -= clock_width;
        }
        paint_single_line(
            ui,
            Rect::from_min_max(
                pos2(r.left() + leading, r.top()),
                pos2(right.max(r.left() + leading), r.bottom()),
            ),
            &label,
            if main_is_clock {
                heading(12.0)
            } else {
                body_font(10.5)
            },
            WHITE,
        );
    }

    fn battery_ui(&self, ui: &mut egui::Ui, width: f32) {
        let (r, response) = ui.allocate_exact_size(vec2(width, 26.0), Sense::hover());
        ui.painter()
            .rect_filled(r.shrink2(vec2(0.0, 2.0)), 7, Color32::from_white_alpha(4));
        let label = self
            .battery
            .percent
            .map(|p| format!("{p}%"))
            .unwrap_or("AC".into());
        ui.painter().text(
            r.left_center() + vec2(6.0, 0.0),
            Align2::LEFT_CENTER,
            label,
            heading(10.5),
            Color32::from_rgb(199, 207, 218),
        );
        let b = Rect::from_min_size(r.right_center() - vec2(27.0, 5.0), vec2(21.0, 10.0));
        ui.painter().rect_stroke(
            b,
            3,
            Stroke::new(1.0_f32, MUTED.gamma_multiply(0.8)),
            StrokeKind::Inside,
        );
        let f = self.battery.percent.unwrap_or(100) as f32 / 100.0;
        let color = if self.battery.charging {
            GREEN
        } else if self.battery.percent.is_some_and(|p| p <= 20) {
            Color32::from_rgb(239, 182, 108)
        } else {
            WHITE.gamma_multiply(0.8)
        };
        ui.painter().rect_filled(
            Rect::from_min_size(b.min + vec2(2.0, 2.0), vec2(17.0 * f, 6.0)),
            1,
            color,
        );
        ui.painter().rect_filled(
            Rect::from_min_size(b.right_center() + vec2(1.0, -2.0), vec2(2.0, 4.0)),
            1,
            MUTED,
        );
        response.on_hover_text(if self.battery.charging {
            "Connected to power"
        } else {
            "Battery"
        });
    }

    fn home_height(&self) -> f32 {
        if self.settings.home_layout.spatial() {
            return crate::home_board::height(
                &self.settings,
                self.settings.panel_width as f32 - 28.0,
            ) + 82.0;
        }
        let widgets = self.settings.home_widgets();
        let content = if self.home_content_height > 0.0 {
            self.home_content_height
        } else {
            44.0 + self
                .settings
                .home_rows()
                .iter()
                .map(|row| {
                    row.iter()
                        .map(|w| home_widget_height(*w))
                        .fold(0.0_f32, f32::max)
                        + 8.0
                })
                .sum::<f32>()
        };
        content
            + 74.0
            + if widgets.contains(&HomeWidget::Media) {
                36.0
            } else {
                0.0
            }
    }
    fn media_ui(&mut self, ui: &mut egui::Ui) {
        if self.settings.home_layout.spatial() {
            self.spatial_home_ui(ui);
            return;
        }
        let start = ui.cursor().min.y;
        ui.add_space(7.0);
        let rows = self.settings.home_rows();
        if rows.is_empty() {
            ui.add_space(20.0);
            ui.label(RichText::new("Home is empty").font(heading(17.0)));
            ui.label(
                RichText::new("Choose blocks in Settings → Home.")
                    .size(12.0)
                    .color(MUTED),
            );
            ui.add_space(25.0);
        }
        for row in rows {
            let height = row
                .iter()
                .map(|w| home_widget_height(*w))
                .fold(0.0_f32, f32::max);
            if row.len() == 2 {
                ui.columns(2, |columns| {
                    self.home_widget_ui(&mut columns[0], row[0], height);
                    self.home_widget_ui(&mut columns[1], row[1], height);
                });
            } else {
                self.home_widget_ui(ui, row[0], height);
            }
            ui.add_space(8.0);
        }
        let measured = (ui.cursor().min.y - start).ceil() + 4.0;
        if (self.home_content_height - measured).abs() > 0.5 {
            self.home_content_height = measured;
            ui.ctx().request_repaint();
        }
    }
    fn home_widget_ui(&mut self, ui: &mut egui::Ui, widget: HomeWidget, height: f32) {
        match widget {
            HomeWidget::Media => self.now_playing_widget(ui),
            HomeWidget::Quick => self.quick_widget(ui),
            HomeWidget::Clipboard => self.clipboard_widget(ui, height),
            HomeWidget::Timer => self.timer_widget(ui, height),
            HomeWidget::Clock | HomeWidget::Capture => self.glance_widget(ui, widget, height),
            _ => {let(r,_)=ui.allocate_exact_size(vec2(ui.available_width(),height),Sense::hover());ui.painter().rect_filled(r,8,SURFACE);self.spatial_extra(ui,r,widget);},
        }
    }
    fn clipboard_widget(&mut self, ui: &mut egui::Ui, height: f32) {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        ui.painter().rect_filled(r, 8, SURFACE);
        let header = Rect::from_min_max(
            r.min + vec2(12.0, 7.0),
            pos2(r.right() - 12.0, r.top() + 30.0),
        );
        let open = ui.interact(header, ui.id().with("home-clipboard-open"), Sense::click());
        draw_icon(
            ui.painter(),
            Rect::from_center_size(header.left_center() + vec2(7.0, 0.0), vec2(14.0, 14.0)),
            Icon::Clipboard,
            MUTED,
        );
        paint_single_line(
            ui,
            Rect::from_min_max(header.min + vec2(23.0, 0.0), header.max - vec2(20.0, 0.0)),
            "Clipboard",
            heading(12.0),
            WHITE,
        );
        draw_icon(
            ui.painter(),
            Rect::from_center_size(header.right_center() - vec2(5.0, 0.0), vec2(10.0, 10.0)),
            Icon::ChevronRight,
            MUTED,
        );
        if open
            .on_hover_text("Open clipboard history")
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            self.tab = Tab::Clipboard;
        }
        let mut entries: Vec<_> = self.history.clipboard.iter().collect();
        entries.sort_by_key(|e| std::cmp::Reverse((e.time, e.id)));
        if entries.is_empty() {
            paint_single_line(
                ui,
                Rect::from_min_max(r.min + vec2(14.0, 39.0), r.max - vec2(12.0, 44.0)),
                "Your next copy appears here",
                body_font(12.0),
                MUTED,
            );
            paint_single_line(
                ui,
                Rect::from_min_max(r.min + vec2(14.0, 66.0), r.max - vec2(12.0, 17.0)),
                if self.settings.capture_text {
                    "Text stays on this PC"
                } else {
                    "Clipboard capture is paused"
                },
                body_font(12.0),
                MUTED,
            );
        }
        let mut copy = None;
        for (index, entry) in entries.into_iter().take(3).enumerate() {
            let rect = Rect::from_min_size(
                r.min + vec2(8.0, 35.0 + index as f32 * 25.0),
                vec2(r.width() - 16.0, 24.0),
            );
            let response = ui.interact(rect, ui.id().with(("home-copy", entry.id)), Sense::click());
            let copied = self
                .clipboard_copied
                .is_some_and(|(id, at)| id == entry.id && at.elapsed() < Duration::from_secs(2));
            if response.hovered() || copied {
                ui.painter().rect_filled(
                    rect,
                    6,
                    if copied {
                        Color32::from_rgb(28, 48, 36)
                    } else {
                        Color32::from_rgb(30, 30, 33)
                    },
                );
            }
            let preview: String = entry
                .text
                .chars()
                .take(140)
                .map(|c| if c.is_whitespace() { ' ' } else { c })
                .collect();
            paint_single_line(
                ui,
                rect.shrink2(vec2(7.0, 0.0)).with_max_x(rect.right() - 25.0),
                &preview,
                body_font(12.0),
                if copied { GREEN } else { WHITE },
            );
            draw_icon(
                ui.painter(),
                Rect::from_center_size(rect.right_center() - vec2(13.0, 0.0), vec2(12.0, 12.0)),
                if copied { Icon::Check } else { Icon::Copy },
                if copied { GREEN } else { MUTED },
            );
            if response
                .on_hover_text("Copy this text")
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                copy = Some(entry.clone());
            }
        }
        if let Some(entry) = copy {
            if self.preview.is_some() {
                self.clipboard_copied = Some((entry.id, Instant::now()));
            } else {
                self.send(Command::Copy(entry));
            }
        }
    }
    fn timer_widget(&mut self, ui: &mut egui::Ui, height: f32) {
        let (r, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
        ui.painter().rect_filled(r, 8, SURFACE);
        let accent = crate::timer::ORANGE;
        draw_icon(
            ui.painter(),
            Rect::from_center_size(r.min + vec2(20.0, 20.0), vec2(14.0, 14.0)),
            Icon::Clock,
            accent,
        );
        ui.painter().text(
            r.min + vec2(34.0, 20.0),
            Align2::LEFT_CENTER,
            "Timer",
            heading(12.0),
            WHITE,
        );
        let state = if self.active_timer().end.is_some() {
            "Running"
        } else if self.active_timer().left.is_zero() {
            "Complete"
        } else if self.active_timer().idle() {
            "Ready"
        } else {
            "Paused"
        };
        crate::polish::time(
            ui,
            ui.id().with("home-timer-time"),
            r.min + vec2(14.0, 55.0),
            Align::Min,
            &countdown(self.active_timer().left),
            body_font(26.0),
            WHITE,
            self.active_timer().end.is_some() && !self.settings.reduce_motion,
            0,
        );
        paint_single_line(
            ui,
            Rect::from_min_max(r.min + vec2(14.0, 73.0), r.max - vec2(12.0, 12.0)),
            state,
            body_font(12.0),
            MUTED,
        );
        let bar = Rect::from_min_size(
            r.min + vec2(14.0, height - 8.0),
            vec2(r.width() - 28.0, 2.0),
        );
        ui.painter()
            .rect_filled(bar, 1, Color32::from_rgb(39, 39, 42));
        let fraction = (self.active_timer().left.as_secs_f32()
            / self.active_timer().length.as_secs_f32().max(1.0))
        .clamp(0.0, 1.0);
        ui.painter().rect_filled(
            Rect::from_min_size(bar.min, vec2(bar.width() * fraction, 2.0)),
            1,
            accent,
        );
        if response
            .on_hover_text("Open timer controls")
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            self.tab = Tab::Timer;
        }
        if self.active_timer().end.is_some() {
            ui.ctx()
                .request_repaint_after(Duration::from_millis(if self.settings.reduce_motion {
                    250
                } else {
                    16
                }));
        }
    }

    fn now_playing_widget(&mut self, ui: &mut egui::Ui) {
        egui::Frame::new()
            .fill(SURFACE)
            .corner_radius(8)
            .inner_margin(12)
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    let (r, _) = ui.allocate_exact_size(vec2(94.0, 102.0), Sense::hover());
                    album(
                        ui,
                        Rect::from_min_size(r.min, vec2(94.0, 94.0)),
                        self.artwork.as_ref(),
                    );
                    let width = ui.available_width();
                    ui.allocate_ui_with_layout(
                        vec2(width, 102.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.add(
                                egui::Label::new(
                                    RichText::new(if self.media.title.is_empty() {
                                        "No media playing"
                                    } else {
                                        &self.media.title
                                    })
                                    .font(heading(16.0)),
                                )
                                .truncate(),
                            );
                            ui.add(
                                egui::Label::new(
                                    RichText::new(if self.media.title.is_empty() {
                                        "Play something to see it here"
                                    } else {
                                        &self.media.artist
                                    })
                                    .size(12.0)
                                    .color(MUTED),
                                )
                                .truncate(),
                            );
                            ui.add_space(4.0);
                            let (track, _) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 26.),
                                Sense::hover(),
                            );
                            self.track_seek(ui, track);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(time(
                                        self.scrub.value(&self.media, Instant::now()),
                                    ))
                                    .size(12.0)
                                    .color(MUTED),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(
                                        RichText::new(time(self.media.duration))
                                            .size(12.0)
                                            .color(MUTED),
                                    );
                                });
                            });
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 12.0;
                                ui.add_space(((width - 132.0) * 0.5).max(0.0));
                                if icon_button(
                                    ui,
                                    Icon::Previous,
                                    false,
                                    self.media.previous,
                                    "Previous track",
                                ) {
                                    self.media_command(MediaCommand::Action("previous", 0.0));
                                }
                                if play_button(ui, self.media.playing, self.media.toggle) {
                                    self.media_command(MediaCommand::Action("play", 0.0));
                                }
                                if icon_button(ui, Icon::Next, false, self.media.next, "Next track")
                                {
                                    self.media_command(MediaCommand::Action("next", 0.0));
                                }
                            });
                        },
                    );
                });
            });
    }
    fn glance_widget(&mut self, ui: &mut egui::Ui, widget: HomeWidget, height: f32) {
        let (r, response) = ui.allocate_exact_size(
            vec2(ui.available_width(), height),
            if widget == HomeWidget::Capture {
                Sense::click()
            } else {
                Sense::hover()
            },
        );
        ui.painter().rect_filled(r, 8, SURFACE);
        if widget == HomeWidget::Clock {
            let time = clock::time(self.local_time.time(), &self.settings);
            crate::polish::time(
                ui,
                ui.id().with("home-clock-time"),
                r.min + vec2(16.0, 31.0),
                Align::Min,
                &time,
                heading(if self.settings.clock_seconds && !self.settings.clock_24h {
                    20.0
                } else {
                    26.0
                }),
                WHITE,
                !self.settings.reduce_motion,
                0,
            );
            ui.painter().text(
                r.min + vec2(16.0, 60.0),
                Align2::LEFT_CENTER,
                if self.settings.clock_date {
                    clock::date(self.local_time.date_naive())
                } else {
                    "Local time".into()
                },
                body_font(10.0),
                MUTED,
            );
        } else {
            let picture = Rect::from_min_size(r.min + vec2(10.0, 10.0), vec2(72.0, 64.0));
            ui.painter()
                .rect_filled(picture, 9, Color32::from_rgb(26, 26, 29));
            if let Some(entry) = self
                .history
                .images
                .iter()
                .max_by_key(|e| (e.time, e.id))
                .cloned()
            {
                self.request_thumb(&entry);
                if let Some(texture) = self.textures.get(&entry.id) {
                    paint_image(ui, texture, picture, 9.0, true);
                }
                paint_single_line(
                    ui,
                    Rect::from_min_max(
                        r.min + vec2(94.0, 22.0),
                        r.right_bottom() - vec2(12.0, 40.0),
                    ),
                    "Latest capture",
                    heading(11.5),
                    WHITE,
                );
                paint_single_line(
                    ui,
                    Rect::from_min_max(
                        r.min + vec2(94.0, 46.0),
                        r.right_bottom() - vec2(12.0, 18.0),
                    ),
                    &entry.label,
                    body_font(9.5),
                    MUTED,
                );
                if response.clicked() {
                    self.tab = Tab::Images;
                    self.selected = Some(entry.id);
                }
            } else {
                draw_icon(ui.painter(), picture.shrink(22.0), Icon::Camera, MUTED);
                paint_single_line(
                    ui,
                    Rect::from_min_max(
                        r.min + vec2(94.0, 21.0),
                        r.right_bottom() - vec2(10.0, 38.0),
                    ),
                    "No saved captures",
                    heading(11.0),
                    WHITE,
                );
                paint_single_line(
                    ui,
                    Rect::from_min_max(
                        r.min + vec2(94.0, 45.0),
                        r.right_bottom() - vec2(10.0, 15.0),
                    ),
                    "Take or import a picture",
                    body_font(9.0),
                    MUTED,
                );
                if response.clicked() {
                    self.tab = Tab::Images;
                }
            }
            response.on_hover_cursor(egui::CursorIcon::PointingHand);
        }
    }
    fn quick_widget(&mut self, ui: &mut egui::Ui) {
        egui::Frame::new()
            .fill(SURFACE)
            .corner_radius(8)
            .inner_margin(8)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Quick actions").size(12.0).color(MUTED));
                    ui.with_layout(Layout::right_to_left(Align::Center),|ui| {
                        let label=if self.awake_pending {"Updating…"} else if self.awake_on {"Keep awake · On"} else {"Keep awake"};
                        let button=egui::Button::new(RichText::new(label).size(12.0).color(if self.awake_on {GREEN}else{WHITE}))
                            .min_size(vec2(128.0,26.0)).corner_radius(8)
                            .fill(if self.awake_on {Color32::from_rgb(25,39,34)}else{Color32::from_rgb(27,27,30)});
                        if ui.add_enabled(!self.awake_pending && !self.sleep.pending(),button).on_hover_text(self.awake_hint()).clicked() {
                            self.request_keep_awake(ui.ctx());
                        }
                        if self.awake_on {ui.label(RichText::new("PC & screen").size(12.0).color(MUTED));}
                    });
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let now = self.started.elapsed().as_secs_f64();
                        if small_button(ui, if self.sleep.pending(){"Requesting…"}else{"Screen off"}, self.sleep.available(now))
                        {
                            self.request_sleep(ui.ctx());
                        }
                        if small_button(ui,"Lock",self.lock.available(now)) && self.lock.request(now,self.preview.is_some()) {self.send(Command::Lock);}
                        let mic_button=ui.add_enabled(self.mic_muted.is_some() && !self.mic_pending,
                            egui::Button::new(RichText::new(if self.mic_pending {"Updating mic…"}else if self.mic_muted==Some(true){"Unmute mic"}else if self.mic_muted.is_some(){"Mute mic"}else{"Mic unavailable"})
                                .size(12.0).color(if self.mic_muted==Some(true){Color32::from_rgb(239,182,108)}else{WHITE})).corner_radius(8));
                        if mic_button.clicked() && self.preview.is_none() {
                            self.mic_pending=self.workers.media.send(MediaCommand::Microphone(self.mic_muted!=Some(true))).is_ok();
                            if !self.mic_pending {self.status="The microphone helper is unavailable.".into();}
                        }
                        mic_button.on_hover_text("Controls Windows' default input microphone; highlighted when muted.").on_disabled_hover_text("No Windows default input microphone is available, or a request is pending.");
                        if small_button(ui, "Snip", self.settings.capture_images) {
                            self.request_capture(true);
                        }
                        if small_button(ui, "Capture", true) {
                            self.request_capture(false);
                        }
                    });
                });
                if !self.awake_error.is_empty() {
                    ui.add_space(5.0);
                    ui.add(egui::Label::new(RichText::new(&self.awake_error).size(12.0).color(Color32::from_rgb(240,185,130))).wrap());
                }
            });
    }
    fn home_settings_ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Home layout").font(heading(13.0)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if small_button(ui, "Reset Home", true) {
                    self.settings.home_order = HomeWidget::ALL.to_vec();
                    self.settings.home_hidden = Settings::default().home_hidden;
                    self.settings.home_layout = HomeLayout::Grid;
                    self.settings.home_wide = HomeWidget::ALL.to_vec();
                    self.settings.home_split = HomeWidget::ALL.to_vec();
                    self.settings.home_stack = HomeWidget::ALL.to_vec();
                    self.settings.hidden_tabs.clear();
                }
            });
        });
        ui.label(
            RichText::new("Drag the grip to reorder. Switch off blocks you don't need.")
                .size(12.0)
                .color(MUTED),
        );
        ui.add_space(10.0);
        let old_layout = self.settings.home_layout;
        ui.horizontal_wrapped(|ui| {
            for (layout, label) in [
                (HomeLayout::Grid, "Cards"),
                (HomeLayout::Stack, "Stack"),
                (HomeLayout::Wide, "Wide"),
                (HomeLayout::Split, "Board"),
            ] {
                if ui.selectable_label(old_layout == layout, label).clicked() {
                    crate::home_board::cancel(ui.ctx(), &mut self.settings);
                    self.settings.home_layout = layout;
                    self.home_content_height = 0.0;
                    if layout.spatial() {
                        self.settings.panel_width = match layout {
                            HomeLayout::Wide => 960,
                            HomeLayout::Split => 760,
                            _ => 548,
                        };
                        self.settings.auto_panel_height = true;
                    }
                }
            }
        });
        ui.add_space(9.0);
        crate::home_board::show(ui, &mut self.settings);
        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            for widget in HomeWidget::ALL {
                let hidden = self.settings.home_hidden.contains(&widget);
                if ui
                    .add_enabled(
                        hidden,
                        egui::Button::new(format!("+ {}", widget.label())).small(),
                    )
                    .clicked()
                {
                    let mut slots = self.settings.home_slots().to_vec();
                    if let (Some(from), Some(to)) = (
                        slots.iter().position(|w| *w == widget),
                        slots
                            .iter()
                            .position(|w| self.settings.home_hidden.contains(w)),
                    ) {
                        slots.swap(from, to);
                        self.settings.set_home_slots(slots);
                    }
                    self.settings.home_hidden.retain(|w| *w != widget);
                }
            }
        });
        divider(ui);
        egui::CollapsingHeader::new("Navigation tabs").show(ui, |ui| {
            ui.label(
                RichText::new("Home and Settings always stay available.")
                    .size(12.0)
                    .color(MUTED),
            );
            ui.horizontal_wrapped(|ui| {
                for (key, label) in [
                    ("clipboard", "Clipboard"),
                    ("images", "Images"),
                    ("files", "Files"),
                    ("timer", "Timer"),
                    ("search", "Search"),
                    ("ai", "AI"),
                    ("notes", "Quick Notes"),
                    ("calendar", "Calendar"),
                    ("transfers", "Transfers"),
                ] {
                    let mut visible = !self.settings.hidden_tabs.iter().any(|t| t == key);
                    if ui.checkbox(&mut visible, label).changed() {
                        if visible {
                            self.settings.hidden_tabs.retain(|t| t != key);
                        } else {
                            self.settings.hidden_tabs.push(key.into());
                        }
                    }
                }
            });
        });
    }
    fn privacy_settings_ui(&mut self, ui: &mut egui::Ui) {
        divider(ui);
        let title = ui.label(RichText::new("Privacy & cleanup").font(heading(13.0)));
        if self.preview_view.as_deref() == Some("settings-privacy") && self.preview_frames < 2 {
            title.scroll_to_me(Some(Align::Min));
        }
        ui.label(
            RichText::new("Automatically remove unpinned text and saved images")
                .size(12.0)
                .color(MUTED),
        );
        let label = match self.settings.history_expiry_hours {
            0 => "Off".into(),
            1 => "After 1 hour".into(),
            24 => "After 1 day".into(),
            168 => "After 7 days".into(),
            720 => "After 30 days".into(),
            hours => format!("After {hours} hours"),
        };
        egui::ComboBox::from_id_salt("history-expiry")
            .width(300.0)
            .selected_text(label)
            .show_ui(ui, |ui| {
                for (hours, label) in [
                    (0, "Off"),
                    (1, "After 1 hour"),
                    (24, "After 1 day"),
                    (168, "After 7 days"),
                    (720, "After 30 days"),
                ] {
                    ui.selectable_value(&mut self.settings.history_expiry_hours, hours, label);
                }
            });
        ui.label(
            RichText::new("Pins and file-shelf references stay. Recent-item limits still apply.")
                .size(12.0)
                .color(MUTED),
        );
        ui.add_space(8.0);
        egui::CollapsingHeader::new("Apps excluded from capture")
            .default_open(self.preview_view.as_deref() == Some("settings-privacy"))
            .show(ui, |ui| {
                let mut add = false;
                ui.horizontal(|ui| {
                    let input = ui.add_sized(
                        vec2(300.0, 28.0),
                        egui::TextEdit::singleline(&mut self.privacy_app_input)
                            .hint_text("Executable name, e.g. keepassxc.exe")
                            .char_limit(260),
                    );
                    add = (input.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                        || small_button(ui, "Add", !self.privacy_app_input.trim().is_empty());
                });
                if add {
                    if let Some(app) = crate::privacy::normalize_app(&self.privacy_app_input) {
                        if self.settings.excluded_apps.len() < 32
                            || self.settings.excluded_apps.contains(&app)
                        {
                            self.settings.excluded_apps.push(app);
                            self.privacy_app_input.clear();
                            self.privacy_error.clear();
                        } else {
                            self.privacy_error = "You can exclude up to 32 apps.".into();
                        }
                    } else {
                        self.privacy_error =
                            "Enter an executable name, such as notepad.exe.".into();
                    }
                }
                if small_button(ui, "Choose app…", true) && self.preview.is_none() {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("Applications", &["exe"])
                        .pick_file()
                    {
                        if let Some(app) = crate::privacy::normalize_app(&path.to_string_lossy()) {
                            if self.settings.excluded_apps.len() < 32 {
                                self.settings.excluded_apps.push(app);
                            }
                        }
                    }
                }
                for app in self.settings.excluded_apps.clone() {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&app).size(12.0));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if small_button(ui, "Remove", true) {
                                self.settings.excluded_apps.retain(|name| name != &app);
                            }
                        });
                    });
                }
                if !self.settings.excluded_apps.is_empty() {
                    ui.label(
                        RichText::new(
                            "Capture is also skipped if Windows cannot identify the source app.",
                        )
                        .size(12.0)
                        .color(MUTED),
                    );
                }
                if !self.privacy_error.is_empty() {
                    ui.label(
                        RichText::new(&self.privacy_error)
                            .size(12.0)
                            .color(Color32::from_rgb(239, 182, 108)),
                    );
                }
            });
    }

    fn request_thumb(&mut self, entry: &Entry) {
        if self.requested.insert(entry.id) {
            self.send(Command::Thumbnail(entry.clone()));
        }
    }
    fn clipboard_ui(&mut self, ui: &mut egui::Ui) {
        let mut filter_changed = false;
        let query = self.clipboard_query.trim().to_lowercase();
        let count = self
            .history
            .clipboard
            .iter()
            .filter(|e| clipboard_matches(&e.text, &query))
            .count();
        let total = self.history.clipboard.len();
        let (header, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
        ui.painter().text(
            header.left_center(),
            Align2::LEFT_CENTER,
            if query.is_empty() {
                total.to_string()
            } else {
                format!("{count}/{total}")
            },
            body_font(10.0),
            MUTED,
        );
        ui.interact(
            Rect::from_min_size(header.min, vec2(125.0, 26.0)),
            ui.id().with("clipboard-info"),
            Sense::hover(),
        )
        .on_hover_text("Newest first. Click a row to copy; hover to preview its full text.");
        if self.confirm_clear == Some(Kind::Text) {
            ui.painter().text(
                pos2(header.left() + 128.0, header.center().y),
                Align2::LEFT_CENTER,
                "Clear text history?",
                body_font(11.0),
                MUTED,
            );
            if self.history.clipboard.iter().any(|e| e.pinned) {
                let include = Rect::from_min_size(
                    pos2(header.right() - 260.0, header.top()),
                    vec2(126.0, 26.0),
                );
                ui.put(
                    include,
                    egui::Checkbox::new(
                        &mut self.clear_include_pinned,
                        RichText::new("Include pinned").size(12.0),
                    ),
                );
            }
            let clear =
                Rect::from_min_size(pos2(header.right() - 126.0, header.top()), vec2(58.0, 26.0));
            let cancel =
                Rect::from_min_size(pos2(header.right() - 60.0, header.top()), vec2(60.0, 26.0));
            if ui
                .put(clear, egui::Button::new(RichText::new("Clear").size(12.0)))
                .clicked()
            {
                self.send(Command::Clear(Kind::Text, self.clear_include_pinned));
                self.confirm_clear = None;
            }
            if ui
                .put(
                    cancel,
                    egui::Button::new(RichText::new("Cancel").size(12.0)),
                )
                .clicked()
            {
                self.confirm_clear = None;
            }
        } else {
            let clear =
                Rect::from_min_size(pos2(header.right() - 76.0, header.top()), vec2(76.0, 26.0));
            if ui
                .put(
                    clear,
                    egui::Button::new(RichText::new("Clear all…").size(12.0)).corner_radius(7),
                )
                .clicked()
                && total > 0
            {
                self.confirm_clear = Some(Kind::Text);
                self.clear_include_pinned = false;
                ui.ctx().request_repaint();
            }
            let capture =
                Rect::from_min_size(pos2(header.right() - 162.0, header.top()), vec2(78.0, 26.0));
            if ui
                .put(
                    capture,
                    egui::Checkbox::new(
                        &mut self.settings.capture_text,
                        RichText::new("Capture").size(12.0),
                    ),
                )
                .changed()
            {
                self.send(Command::Settings(self.settings.clone()));
            }
            let filter = Rect::from_min_size(
                pos2(header.right() - 328.0, header.top()),
                vec2(158.0, 26.0),
            );
            if ui
                .put(
                    filter,
                    egui::TextEdit::singleline(&mut self.clipboard_query)
                        .id_salt("clipboard-filter")
                        .hint_text("Filter clips…")
                        .font(body_font(10.5))
                        .char_limit(128)
                        .margin(vec2(8.0, 5.0)),
                )
                .changed()
            {
                filter_changed = true;
                ui.ctx().request_repaint();
            }
        }
        let query = self.clipboard_query.trim().to_lowercase();
        let rows: Vec<_> = self
            .history
            .clipboard
            .iter()
            .filter(|e| clipboard_matches(&e.text, &query))
            .collect();
        let copied = self
            .clipboard_copied
            .filter(|(_, when)| self.preview.is_some() || when.elapsed() < Duration::from_secs(2))
            .map(|(id, _)| id);
        ui.add_space(3.0);
        egui::Frame::new()
            .fill(Color32::from_rgb(15, 19, 25))
            .corner_radius(8)
            .stroke(Stroke::new(0.7_f32, Color32::TRANSPARENT))
            .inner_margin(3)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let mut scroll = egui::ScrollArea::vertical()
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .id_salt("clipboard-list")
                    .max_height((self.body_height - 44.0).max(48.0))
                    .auto_shrink([false, false]);
                if filter_changed {
                    scroll = scroll.vertical_scroll_offset(0.0);
                }
                if rows.is_empty() {
                    scroll.show(ui, |ui| {
                        ui.add_space(30.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new(if query.is_empty() {
                                    "Your clipboard starts here"
                                } else {
                                    "No matching clips"
                                })
                                .font(heading(12.0)),
                            );
                            ui.add_space(5.0);
                            ui.label(
                                RichText::new(if query.is_empty() {
                                    "Copy some text to keep it close."
                                } else {
                                    "Try a different search."
                                })
                                .size(12.0)
                                .color(MUTED),
                            );
                        });
                    });
                } else {
                    scroll.show_rows(ui, 24.0, rows.len(), |ui, range| {
                        for index in range {
                            let entry = rows[index];
                            self.clipboard_row(ui, entry, index, copied == Some(entry.id));
                        }
                    });
                }
            });
    }
    fn clipboard_row(&self, ui: &mut egui::Ui, entry: &Entry, index: usize, copied: bool) {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
        let pin_rect = Rect::from_min_size(r.min, vec2(25.0, r.height()));
        let pin = ui.interact(
            pin_rect,
            ui.id().with(("pin-clip", entry.id)),
            Sense::click(),
        );
        let copy_rect =
            Rect::from_min_max(r.min + vec2(25.0, 0.0), pos2(r.right() - 26.0, r.bottom()));
        let remove_rect = Rect::from_min_max(pos2(r.right() - 24.0, r.top()), r.max);
        let copy = ui.interact(
            copy_rect,
            ui.id().with(("copy-clip", entry.id)),
            Sense::click(),
        );
        let remove = ui.interact(
            remove_rect,
            ui.id().with(("remove-clip", entry.id)),
            Sense::click(),
        );
        let hovered = ui.rect_contains_pointer(r);
        if copied || hovered || copy.has_focus() {
            ui.painter().rect_filled(
                r,
                5,
                if copied {
                    Color32::from_rgb(23, 40, 33)
                } else {
                    SURFACE
                },
            );
        } else if index % 2 == 1 {
            ui.painter().rect_filled(r, 4, Color32::from_white_alpha(3));
        }
        if entry.pinned || hovered {
            draw_icon(
                ui.painter(),
                Rect::from_center_size(pin_rect.center(), vec2(12.0, 12.0)),
                Icon::Pin,
                if entry.pinned { GREEN } else { MUTED },
            );
        } else {
            ui.painter().text(
                pos2(r.left() + 19.0, r.center().y),
                Align2::RIGHT_CENTER,
                format!("{:02}", index + 1),
                body_font(8.5),
                MUTED,
            );
        }
        if pin.clicked() {
            self.send(Command::Pin(Kind::Text, entry.id));
        }
        pin.on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(if entry.pinned {
                "Unpin"
            } else {
                "Pin · keep during cleanup"
            });
        let mut job =
            egui::text::LayoutJob::simple_singleline(entry.label.clone(), body_font(12.0), WHITE);
        job.wrap.max_width = (r.width() - 91.0).max(30.0);
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
        let galley = ui.painter().layout_job(job);
        ui.painter().galley(
            pos2(r.left() + 30.0, r.center().y - galley.size().y * 0.5),
            galley,
            WHITE,
        );
        if hovered || copied || copy.has_focus() {
            draw_icon(
                ui.painter(),
                Rect::from_center_size(pos2(r.right() - 40.0, r.center().y), vec2(12.0, 12.0)),
                if copied { Icon::Check } else { Icon::Copy },
                if copied { GREEN } else { MUTED },
            );
        }
        if hovered || remove.has_focus() {
            draw_icon(
                ui.painter(),
                Rect::from_center_size(remove_rect.center(), vec2(12.0, 12.0)),
                Icon::Trash,
                if remove.hovered() {
                    Color32::from_rgb(238, 139, 149)
                } else {
                    MUTED
                },
            );
        }
        if copy.clicked() {
            self.send(Command::Copy(entry.clone()));
        }
        if remove.clicked() {
            self.send(Command::Remove(Kind::Text, entry.id));
        }
        copy.on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_ui(|ui| {
                ui.set_max_width(420.0);
                let preview = entry.text.lines().take(6).collect::<Vec<_>>().join("\n");
                ui.label(RichText::new(shorten(&preview, 600)).monospace().size(12.0));
                ui.add_space(4.0);
                ui.label(
                    RichText::new(if copied {
                        "Copied"
                    } else {
                        "Click to copy the full text"
                    })
                    .size(12.0)
                    .color(if copied { GREEN } else { MUTED }),
                );
            });
        remove
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text("Remove from clipboard history");
    }
    fn collection_ui(&mut self, ui: &mut egui::Ui, kind: Kind) {
        if kind == Kind::Text {
            self.clipboard_ui(ui);
            return;
        }
        let (_title, items) = match kind {
            Kind::Text => ("Clipboard", self.history.clipboard.clone()),
            Kind::Image => ("Images", self.history.images.clone()),
            Kind::File => ("File shelf", self.history.shelf.clone()),
        };
        ui.add_space(5.0);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("{}", items.len()))
                    .size(12.0)
                    .color(MUTED),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if kind == Kind::Image {
                    if small_button(ui, "Capture", true) {
                        self.request_capture(false);
                    }
                    if small_button(ui, "Snip", self.settings.capture_images) {
                        self.request_capture(true);
                    }
                    if small_button(ui, "Import", true) {
                        if let Some(paths) = rfd::FileDialog::new()
                            .add_filter("Pictures", &["png", "jpg", "jpeg", "bmp", "webp"])
                            .pick_files()
                        {
                            self.send(Command::ImportImages(paths));
                        }
                    }
                } else if kind == Kind::File && small_button(ui, "Add files", true) {
                    if let Some(paths) = rfd::FileDialog::new().pick_files() {
                        self.send(Command::AddFiles(paths));
                    }
                }
            });
        });
        ui.add_space(6.0);
        egui::ScrollArea::vertical()
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .max_height((self.body_height - 78.0).max(50.0))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if items.is_empty() {
                    ui.add_space(35.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new(match kind {
                                Kind::Text => "Copied text will land here.",
                                Kind::Image => "Copy an image or take a snip.",
                                Kind::File => "Drop files here to keep them close.",
                            })
                            .size(13.0)
                            .color(MUTED),
                        );
                    });
                    ui.add_space(32.0);
                }
                {
                    let gap = ui.spacing().item_spacing.x;
                    let columns = ((ui.available_width() + gap) / (84.0 + gap))
                        .floor()
                        .max(1.0) as usize;
                    let width = ((ui.available_width() - gap * (columns - 1) as f32)
                        / columns as f32)
                        .floor();
                    for chunk in items.chunks(columns) {
                        ui.horizontal_top(|ui| {
                            for entry in chunk {
                                if kind == Kind::Image
                                    || entry.path.extension().is_some_and(|ext| {
                                        ["png", "jpg", "jpeg", "bmp", "webp"]
                                            .iter()
                                            .any(|e| ext.eq_ignore_ascii_case(e))
                                    })
                                {
                                    self.request_thumb(entry);
                                }
                                ui.allocate_ui_with_layout(
                                    vec2(width, if kind == Kind::Image { 80.0 } else { 99.0 }),
                                    Layout::top_down(Align::Center),
                                    |ui| {
                                        let (r, response) = ui.allocate_exact_size(
                                            vec2(width, 72.0),
                                            Sense::click_and_drag(),
                                        );
                                        let hover = ui.ctx().animate_bool_with_time(
                                            response.id.with("lift"),
                                            response.hovered(),
                                            motion_time(ui, 0.14),
                                        );
                                        let press = response.is_pointer_button_down_on();
                                        let card = r
                                            .translate(vec2(0.0, -2.0 * hover))
                                            .shrink(if press { 1.0 } else { 0.0 });
                                        let selected = self.selected == Some(entry.id);
                                        ui.painter().rect_filled(
                                            card.translate(vec2(0.0, 2.0)),
                                            11,
                                            Color32::from_black_alpha((25.0 + 15.0 * hover) as u8),
                                        );
                                        ui.painter().rect_filled(
                                            card,
                                            11,
                                            SURFACE.lerp_to_gamma(
                                                Color32::from_rgb(39, 41, 49),
                                                hover,
                                            ),
                                        );
                                        ui.painter().rect_stroke(
                                            card,
                                            11,
                                            Stroke::new(
                                                0.8_f32,
                                                if selected {
                                                    GREEN.gamma_multiply(0.7)
                                                } else {
                                                    Color32::from_white_alpha(
                                                        (12.0 + 14.0 * hover) as u8,
                                                    )
                                                },
                                            ),
                                            StrokeKind::Inside,
                                        );
                                        if let Some(texture) = self.textures.get(&entry.id) {
                                            paint_image(ui, texture, card.shrink(5.0), 7.0, false);
                                        } else {
                                            draw_icon(
                                                ui.painter(),
                                                Rect::from_center_size(
                                                    card.center(),
                                                    vec2(27.0, 27.0),
                                                ),
                                                if kind == Kind::Image {
                                                    Icon::Camera
                                                } else {
                                                    Icon::File
                                                },
                                                MUTED.lerp_to_gamma(WHITE, hover * 0.65),
                                            );
                                        }
                                        if response.clicked() {
                                            self.selected = Some(entry.id);
                                        }
                                        match collection_action(&kind, &response) {
                                            Some(CollectionAction::Copy) => {
                                                self.send(Command::Copy(entry.clone()))
                                            }
                                            Some(CollectionAction::Open) => {
                                                self.send(Command::Open(entry.clone()))
                                            }
                                            Some(CollectionAction::Drag) => {
                                                self.pending_drag = Some(entry.clone())
                                            }
                                            None => {}
                                        }
                                        if entry.pinned {
                                            let badge = Rect::from_center_size(
                                                card.right_top() + vec2(-13.0, 13.0),
                                                vec2(20.0, 20.0),
                                            );
                                            ui.painter().rect_filled(
                                                badge,
                                                6,
                                                Color32::from_black_alpha(180),
                                            );
                                            draw_icon(
                                                ui.painter(),
                                                badge.shrink(4.0),
                                                Icon::Pin,
                                                GREEN,
                                            );
                                        }
                                        response.on_hover_text(&entry.label);
                                        if kind != Kind::Image {
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(&entry.label)
                                                        .size(12.0)
                                                        .color(MUTED),
                                                )
                                                .truncate(),
                                            );
                                        }
                                    },
                                );
                            }
                        });
                    }
                }
            });
        ui.add_space(5.0);
        ui.horizontal(|ui| {
            let selected = items.iter().find(|e| Some(e.id) == self.selected).cloned();
            if small_button(ui, "Copy", selected.is_some()) {
                self.send(Command::Copy(selected.clone().unwrap()));
            }
            if kind != Kind::Text && small_button(ui, "Open", selected.is_some()) {
                self.send(Command::Open(selected.clone().unwrap()));
            }
            if small_button(
                ui,
                if selected.as_ref().is_some_and(|e| e.pinned) {
                    "Unpin"
                } else {
                    "Pin"
                },
                selected.is_some(),
            ) {
                self.send(Command::Pin(kind.clone(), selected.as_ref().unwrap().id));
            }
            if small_button(ui, "Remove", selected.is_some()) {
                self.send(Command::Remove(kind.clone(), selected.unwrap().id));
                self.selected = None;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let clear = ui.add_enabled(
                    !items.is_empty(),
                    egui::Button::new(RichText::new("Clear all…").size(12.0)).corner_radius(8),
                );
                ui.ctx().data_mut(|d| {
                    d.insert_temp(
                        egui::Id::new("gallery-clear-bounds"),
                        [
                            clear.rect.left(),
                            clear.rect.top(),
                            clear.rect.right(),
                            clear.rect.bottom(),
                        ],
                    )
                });
                if clear.clicked() {
                    self.confirm_clear = Some(kind.clone());
                    self.clear_include_pinned = false;
                }
            });
        });
        if self.confirm_clear == Some(kind.clone()) {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(if kind == Kind::Image {
                        "Delete saved image copies?"
                    } else {
                        "Clear this history?"
                    })
                    .size(12.0),
                );
                if small_button(ui, "Clear", true) {
                    self.send(Command::Clear(kind.clone(), self.clear_include_pinned));
                    self.confirm_clear = None;
                }
                if small_button(ui, "Cancel", true) {
                    self.confirm_clear = None;
                }
                ui.checkbox(&mut self.clear_include_pinned, "Include pinned");
            });
        }
    }
    fn request_capture(&mut self, snip: bool) {
        self.popups.dismiss();
        self.popup_display = None;
        self.popup_blend.snap(0.0);
        self.capture_quiet_until =
            self.started.elapsed().as_secs_f64() + if snip { 60.0 } else { 2.0 };
        self.hide.state = Visibility::AutoHidden;
        self.hide_immediately = true;
        self.send(if snip {
            Command::Snip
        } else {
            Command::Capture(self.active_monitor.bounds)
        });
    }
    fn popup_ui(&mut self, ctx: &egui::Context, center: f32, y: f32, shown: f32, width: f32) {
        let Some(notice) = self.popup_display.clone() else {
            return;
        };
        let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::new("activity-popup"));
        ctx.set_transform_layer(layer, crate::render::reveal(shown, ctx.pixels_per_point()));
        egui::Area::new(layer.id)
            .fade_in(false)
            .order(egui::Order::Foreground)
            .fixed_pos(pos2(
                crate::render::snap(center - width * 0.5, ctx.pixels_per_point()),
                y,
            ))
            .constrain(false)
            .interactable(!self.island.expanded && self.popup_blend.value > 0.8)
            .show(ctx, |ui| {
                ui.set_clip_rect(
                    ctx.layer_transform_to_global(layer)
                        .unwrap_or_default()
                        .inverse()
                        .mul_rect(self.rect),
                );
                ui.set_opacity(shown * ((self.popup_blend.value - 0.18) / 0.82).clamp(0.0, 1.0));
                let (r, response) = ui.allocate_exact_size(vec2(width, 78.0), Sense::click());
                let tile = Rect::from_min_size(r.min + vec2(16.0, 17.0), vec2(40.0, 40.0));
                if notice.kind == PopupKind::Timer {
                    ui.painter().circle_stroke(
                        tile.center(),
                        17.0,
                        Stroke::new(1.2_f32, crate::timer::ORANGE.gamma_multiply(0.55)),
                    );
                } else {
                    ui.painter()
                        .rect_filled(tile, 11, Color32::from_rgb(25, 33, 32));
                }
                let icon = match notice.kind {
                    PopupKind::Volume => {
                        if notice.level == Some(0.0) {
                            Icon::Muted
                        } else {
                            Icon::Volume
                        }
                    }
                    PopupKind::Charging => Icon::Bolt,
                    PopupKind::Timer => Icon::Clock,
                    PopupKind::Track => Icon::Play,
                };
                if notice.kind == PopupKind::Track && self.artwork.is_some() {
                    paint_image(ui, self.artwork.as_ref().unwrap(), tile, 10.0, true);
                } else {
                    draw_icon(
                        ui.painter(),
                        tile.shrink(10.0),
                        icon,
                        if notice.kind == PopupKind::Timer {
                            crate::timer::ORANGE
                        } else {
                            GREEN
                        },
                    );
                }
                paint_single_line(
                    ui,
                    Rect::from_min_max(
                        r.min + vec2(69.0, 17.0),
                        pos2(r.right() - 18.0, r.top() + 36.0),
                    ),
                    &notice.title,
                    heading(12.5),
                    WHITE,
                );
                paint_single_line(
                    ui,
                    Rect::from_min_max(
                        r.min + vec2(69.0, 37.0),
                        pos2(r.right() - 18.0, r.top() + 53.0),
                    ),
                    &notice.detail,
                    body_font(10.0),
                    MUTED,
                );
                if notice.kind == PopupKind::Timer {
                    draw_icon(
                        ui.painter(),
                        Rect::from_center_size(
                            r.right_center() - vec2(23.0, 0.0),
                            vec2(15.0, 15.0),
                        ),
                        Icon::ChevronRight,
                        MUTED,
                    );
                }
                if let Some(level) = notice.level {
                    let bar =
                        Rect::from_min_size(r.min + vec2(69.0, 61.0), vec2(width - 87.0, 2.0));
                    ui.painter()
                        .rect_filled(bar, 1, Color32::from_rgb(40, 47, 51));
                    ui.painter().rect_filled(
                        Rect::from_min_size(
                            bar.min,
                            vec2(bar.width() * level.clamp(0.0, 1.0), 2.0),
                        ),
                        1,
                        GREEN,
                    );
                }
                if response.clicked() {
                    self.show(
                        if notice.kind == PopupKind::Timer {
                            Tab::Timer
                        } else {
                            Tab::Media
                        },
                        ctx,
                    );
                }
                response.on_hover_cursor(egui::CursorIcon::PointingHand);
            });
    }
    fn queue_settings_save(&mut self) {
        self.settings_save_due = Some(Instant::now() + Duration::from_millis(250));
    }
    fn begin_resize_edit(&mut self, target: ResizeTarget, ctx: &egui::Context) {
        self.resize_edit = Some(target);
        self.hide.show(self.started.elapsed().as_secs_f64());
        self.instant_transition = true;
        ctx.request_repaint();
    }
    fn resize_input(&mut self, ctx: &egui::Context, pointer: Pos2, screen: [f32; 2]) -> bool {
        let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if escape && (self.resize_drag.is_some() || self.resize_edit.is_some()) {
            let editing = self.resize_edit.is_some();
            if let Some(drag) = self.resize_drag.take() {
                drag.cancel(&mut self.settings);
                self.queue_settings_save();
            }
            self.resize_edit = None;
            if editing {
                self.tab = Tab::Settings;
                self.island.open(self.started.elapsed().as_secs_f64());
            }
            self.instant_transition = true;
            return true;
        }
        if let Some(target) = self.resize_edit {
            if target == ResizeTarget::Compact {
                self.island.collapse();
            } else {
                self.island.expanded = true;
            }
        }
        if let Some(drag) = &mut self.resize_drag {
            drag.update(&mut self.settings, [pointer.x, pointer.y], screen);
            if ctx.input(|i| !i.pointer.primary_down()) {
                self.resize_drag = None;
                self.queue_settings_save();
            }
            ctx.request_repaint();
        } else if self.hide.state == Visibility::Visible
            && ((self.island.expanded && self.motion.expansion.value > 0.99)
                || self.resize_edit == Some(ResizeTarget::Compact))
            && ctx.input(|i| i.pointer.button_pressed(egui::PointerButton::Primary))
        {
            if let Some(edge) = resize::hit_test(self.rect, pointer) {
                let target = if self.island.expanded {
                    ResizeTarget::Panel
                } else {
                    ResizeTarget::Compact
                };
                self.resize_drag = Some(ResizeDrag::new(
                    target,
                    edge,
                    [pointer.x, pointer.y],
                    [self.rect.width(), self.rect.height()],
                    &self.settings,
                ));
                ctx.request_repaint();
            }
        }
        false
    }
    fn flush_settings_if_ready(&mut self, ctx: &egui::Context) {
        if let Some(due) = self.settings_save_due {
            if self.resize_drag.is_none()
                && !ctx.input(|i| i.pointer.any_down())
                && Instant::now() >= due
            {
                self.send(Command::Settings(self.settings.clone()));
                self.settings_save_due = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }
    }
    fn awake_hint(&self) -> String {
        if self.awake_pending {
            "Updating Keep awake…".into()
        } else if !self.awake_error.is_empty() {
            self.awake_error.clone()
        } else if self.awake_on {
            "Keep awake is on · click to allow automatic sleep".into()
        } else {
            "Keep this PC and its display awake · screen off is still available".into()
        }
    }
    fn request_keep_awake(&mut self, ctx: &egui::Context) {
        if self.preview.is_some() || self.awake_pending || self.sleep.pending() {
            return;
        }
        if !self.awake_error.is_empty() && self.status == self.awake_error {
            self.status.clear();
        }
        self.awake_error.clear();
        self.awake_pending = self
            .workers
            .power
            .send(PowerCommand::KeepAwake(!self.awake_on))
            .is_ok();
        if !self.awake_pending {
            self.awake_on = false;
            self.awake_error =
                "The power helper isn't running. Restart Notch and try again.".into();
            self.status = self.awake_error.clone();
        }
        ctx.request_repaint();
    }
    fn update_tray_tooltip(&self) {
        if let Some(tray) = &self._tray {
            let text = match (self.awake_on, self.active_timer().left.is_zero()) {
                (true, true) => "Notch · Keep awake on · focus timer done",
                (true, false) => "Notch · Keep awake on",
                (false, true) => "Notch · your focus timer is done",
                (false, false) => "Notch · Ctrl + Alt + N to show island",
            };
            let _ = tray.set_tooltip(Some(text));
        }
    }
    fn request_sleep(&mut self, ctx: &egui::Context) {
        let now = self.started.elapsed().as_secs_f64();
        let sender = &self.workers.power;
        let result = self.sleep.dispatch(now, self.preview.is_some(), || {
            sender.send(PowerCommand::ScreenOff).map_err(|_| {
                "The screen-off helper isn't running. Restart Notch and try again.".into()
            })
        });
        if matches!(result, Ok(false)) {
            return;
        }
        self.popups.dismiss();
        self.popup_display = None;
        self.popup_blend.snap(0.0);
        self.sleep_feedback_until = None;
        self.sleep_feedback = Some(match result {
            Ok(_) => SleepFeedback::Pending,
            Err(error) => SleepFeedback::Failed(error),
        });
        self.hide.show(now);
        ctx.request_repaint();
    }
    fn sleep_feedback_ui(&mut self, ctx: &egui::Context) {
        self.sleep_feedback_rect = Rect::NOTHING;
        let Some(feedback) = self.sleep_feedback.clone() else {
            return;
        };
        let (title, detail, error) = match &feedback {
            SleepFeedback::Pending => (
                "Locking & turning screen off…",
                "Your apps stay open. The PC keeps running while locked.",
                false,
            ),
            SleepFeedback::Accepted => (
                "Screen-off request accepted",
                "Windows is locked. Your apps remain open.",
                false,
            ),
            SleepFeedback::Failed(error) => {
                ("Couldn't lock & turn the screen off", error.as_str(), true)
            }
        };
        let width = (self.rect.width() - 28.0).clamp(180.0, 340.0);
        let y = if self.island.expanded {
            self.rect.top() + 48.0
        } else {
            self.rect.bottom() + 8.0
        };
        let position = pos2((self.rect.right() - width - 12.0).max(0.0), y);
        let mut dismiss = false;
        let area = egui::Area::new(egui::Id::new("sleep-feedback"))
            .fade_in(false)
            .order(egui::Order::Tooltip)
            .fixed_pos(position)
            .constrain(false)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(Color32::from_rgb(25, 29, 36))
                    .stroke(Stroke::new(
                        1.0_f32,
                        if error {
                            Color32::from_rgb(140, 106, 65)
                        } else {
                            Color32::from_white_alpha(30)
                        },
                    ))
                    .corner_radius(8)
                    .inner_margin(12)
                    .show(ui, |ui| {
                        ui.set_width(width - 24.0);
                        ui.label(RichText::new(title).font(heading(12.0)).color(if error {
                            Color32::from_rgb(240, 185, 130)
                        } else {
                            WHITE
                        }));
                        ui.add_space(5.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new(detail)
                                    .size(12.0)
                                    .color(WHITE.gamma_multiply(0.85)),
                            )
                            .wrap(),
                        );
                        if !matches!(feedback, SleepFeedback::Pending) {
                            ui.add_space(7.0);
                            dismiss = small_button(ui, "Dismiss", true);
                        }
                    });
            });
        self.sleep_feedback_rect = area.response.rect.expand(3.0);
        if dismiss {
            self.sleep_feedback = None;
            self.sleep_feedback_until = None;
            ctx.request_repaint();
        }
    }
    fn resize_overlay(&mut self, ctx: &egui::Context, pointer: Pos2) {
        self.resize_toolbar = Rect::NOTHING;
        if self.hide.state != Visibility::Visible
            || (!self.island.expanded && self.resize_edit.is_none())
        {
            return;
        }
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Tooltip,
            egui::Id::new("resize-decoration"),
        ));
        let edge = self
            .resize_drag
            .as_ref()
            .map(|d| d.edge)
            .or_else(|| resize::hit_test(self.rect, pointer));
        let tint = if edge.is_some() || self.resize_edit.is_some() {
            GREEN.gamma_multiply(0.8)
        } else {
            MUTED.gamma_multiply(0.3)
        };
        let corner = self.rect.right_bottom() - vec2(6.0, 6.0);
        for offset in [0.0, 4.0] {
            painter.line_segment(
                [
                    corner - vec2(7.0 + offset, 0.0),
                    corner - vec2(0.0, 7.0 + offset),
                ],
                Stroke::new(1.2_f32, tint),
            );
        }
        if let Some(edge) = edge {
            ctx.set_cursor_icon(match edge {
                ResizeEdge::Left | ResizeEdge::Right => egui::CursorIcon::ResizeHorizontal,
                ResizeEdge::Bottom => egui::CursorIcon::ResizeVertical,
                ResizeEdge::BottomLeft => egui::CursorIcon::ResizeNeSw,
                ResizeEdge::BottomRight => egui::CursorIcon::ResizeNwSe,
            });
        }
        if let Some(target) = self.resize_edit {
            painter.rect_stroke(
                self.rect.shrink(1.0),
                16,
                Stroke::new(1.0_f32, GREEN.gamma_multiply(0.7)),
                StrokeKind::Inside,
            );
            let top = (self.rect.bottom() + 7.0).min(self.canvas.y - 44.0);
            let area = egui::Area::new(egui::Id::new("resize-toolbar"))
                .fade_in(false)
                .order(egui::Order::Tooltip)
                .pivot(Align2::CENTER_TOP)
                .fixed_pos(pos2(self.canvas.x * 0.5, top))
                .constrain(false)
                .show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(SURFACE)
                        .corner_radius(10)
                        .inner_margin(8)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "{} · {} × {}",
                                        if target == ResizeTarget::Compact {
                                            "Compact"
                                        } else {
                                            "Expanded"
                                        },
                                        self.rect.width().round(),
                                        self.rect.height().round()
                                    ))
                                    .font(heading(10.0)),
                                );
                                ui.label(RichText::new("Drag edges").size(12.0).color(MUTED));
                                if small_button(ui, "Done", true) {
                                    self.resize_edit = None;
                                    self.tab = Tab::Settings;
                                    self.settings_section = SettingsSection::Layout;
                                    self.island.open(self.started.elapsed().as_secs_f64());
                                    self.instant_transition = true;
                                    self.queue_settings_save();
                                }
                            });
                        });
                });
            self.resize_toolbar = area.response.rect.expand(3.0);
        }
    }
    fn record_shortcut(&mut self, action: ShortcutAction, binding: Binding) {
        let mut config = self.settings.shortcuts;
        config.0[action as usize] = Some(binding);
        match config.validate() {
            Ok(()) => {
                self.pending_shortcuts = Some(config);
                self.shortcut_release = Some(binding);
                self.shortcut_recording = None;
                self.shortcut_error.clear();
            }
            Err(error) => self.shortcut_error = error,
        }
    }
    fn shortcut_input(&mut self, ctx: &egui::Context) -> bool {
        let mut escape = false;
        if self.shortcut_recording.is_some()
            && (self.tab != Tab::Settings || self.settings_section != SettingsSection::System)
        {
            self.shortcut_recording = None;
        }
        if let Some(action) = self.shortcut_recording {
            if self.preview.is_none() && ctx.input(|i| i.viewport().close_requested()) {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.shortcut_error =
                    "Alt+F4 is reserved. Press Escape to cancel recording.".into();
            }
            for event in ctx.input(|i| i.events.clone()) {
                if let egui::Event::Key {
                    key,
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } = event
                {
                    if key == egui::Key::Escape {
                        self.shortcut_recording = None;
                        self.shortcut_error.clear();
                        escape = true;
                        break;
                    }
                    if let Some(binding) = Binding::from_key(key, modifiers) {
                        if binding == hotkeys::RECOVERY {
                            self.apply_key(1, ctx);
                        } else {
                            self.record_shortcut(action, binding);
                        }
                    } else {
                        self.shortcut_error =
                            "Use Ctrl or Alt with a letter, number, Space or F1–F11.".into();
                    }
                    break;
                }
            }
        }
        if let Some(config) = self.pending_shortcuts {
            let held = if self.preview.is_none() {
                self.shortcut_release
                    .unwrap_or(Binding {
                        modifiers: 0,
                        key: 0,
                    })
                    .held()
            } else {
                ctx.input(|i| !i.keys_down.is_empty() || i.modifiers.any())
            };
            if held {
                ctx.request_repaint_after(Duration::from_millis(30));
            } else {
                self.pending_shortcuts = None;
                self.shortcut_release = None;
                if self.preview.is_some() {
                    self.settings.shortcuts = config;
                } else if let Some(controller) = &self.hotkeys {
                    match controller.update(config) {
                        Ok(()) => self.shortcut_registering = true,
                        Err(error) => self.shortcut_error = error,
                    }
                } else {
                    self.shortcut_error =
                        "Shortcut helper couldn't start. Restart Notch; the tray still works."
                            .into();
                }
            }
        }
        escape
    }
    fn system_settings_ui(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Windows startup").font(heading(12.0)));
        let mut enabled = self.startup_state.is_some_and(|s| s.enabled);
        let before = enabled;
        ui.add_enabled_ui(
            self.startup_state.is_some() && !self.startup_pending,
            |ui| {
                switch_row(
                    ui,
                    "Start this copy when I sign in",
                    Some("Only for your Windows user. Starts as a compact notch."),
                    &mut enabled,
                );
            },
        );
        if enabled != before && self.preview.is_none() {
            self.startup_pending = true;
            self.send(Command::Startup(enabled));
        }
        if self.startup_state.is_some_and(|s| s.other_copy) {
            ui.label(
                RichText::new(
                    "Another Notch folder is registered. Enabling this replaces that entry.",
                )
                .size(12.0)
                .color(MUTED),
            );
        }
        if self.startup_pending {
            ui.label(
                RichText::new("Updating Windows startup…")
                    .size(12.0)
                    .color(MUTED),
            );
        }
        if !self.startup_error.is_empty() {
            ui.label(
                RichText::new(&self.startup_error)
                    .size(12.0)
                    .color(Color32::from_rgb(240, 185, 130)),
            );
            if small_button(ui, "Check again", !self.startup_pending) && self.preview.is_none() {
                match crate::startup::read() {
                    Ok(state) => {
                        self.startup_state = Some(state);
                        self.startup_error.clear();
                    }
                    Err(error) => self.startup_error = error,
                }
            }
        }
        divider(ui);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Keyboard shortcuts").font(heading(12.0)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if small_button(
                    ui,
                    "Reset",
                    !self.shortcut_registering && self.pending_shortcuts.is_none(),
                ) {
                    self.shortcut_recording = None;
                    self.pending_shortcuts = Some(Shortcuts::default());
                }
            });
        });
        ui.label(
            RichText::new("Click a shortcut, then press your key combination. Escape cancels.")
                .size(12.0)
                .color(MUTED),
        );
        ui.add_space(10.0);
        for action in ShortcutAction::ALL {
            let recording = self.shortcut_recording == Some(action);
            let binding = self.settings.shortcuts.0[action as usize];
            egui::Frame::new()
                .fill(if recording {
                    Color32::from_rgb(25, 39, 34)
                } else {
                    SURFACE
                })
                .corner_radius(9)
                .inner_margin(6)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let label_width = (ui.available_width() * 0.35).clamp(140.0, 260.0);
                        ui.add_sized(
                            vec2(label_width, 28.0),
                            egui::Label::new(RichText::new(action.label()).size(12.0)).truncate(),
                        );
                        let label = if recording {
                            "Press keys…".into()
                        } else {
                            binding.map_or("Not assigned".into(), Binding::label)
                        };
                        let enabled =
                            !self.shortcut_registering && self.pending_shortcuts.is_none();
                        if ui
                            .add_enabled(
                                enabled,
                                egui::Button::new(
                                    RichText::new(label).size(12.0).color(if recording {
                                        GREEN
                                    } else {
                                        WHITE
                                    }),
                                )
                                .min_size(vec2((ui.available_width() - 62.0).max(130.0), 28.0))
                                .truncate()
                                .corner_radius(7),
                            )
                            .clicked()
                        {
                            self.shortcut_recording = Some(action);
                            self.shortcut_error.clear();
                            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Focus);
                        }
                        if small_button(ui, "Clear", enabled && binding.is_some()) {
                            self.shortcut_recording = None;
                            let mut config = self.settings.shortcuts;
                            config.0[action as usize] = None;
                            self.pending_shortcuts = Some(config);
                        }
                    });
                });
            ui.add_space(4.0);
        }
        ui.add_space(5.0);
        ui.label(
            RichText::new("Recovery: Ctrl + Alt + N · fixed, even if Reveal notch is cleared")
                .size(12.0)
                .color(GREEN),
        );
        ui.label(
            RichText::new("If another app owns a shortcut, Notch keeps your previous assignments.")
                .size(12.0)
                .color(MUTED),
        );
        if self.pending_shortcuts.is_some() || self.shortcut_registering {
            ui.label(
                RichText::new(if self.shortcut_registering {
                    "Applying…"
                } else {
                    "Release the keys to apply…"
                })
                .size(12.0)
                .color(MUTED),
            );
        }
        if !self.shortcut_error.is_empty() {
            ui.label(
                RichText::new(&self.shortcut_error)
                    .size(12.0)
                    .color(Color32::from_rgb(240, 185, 130)),
            );
        }
    }
    fn about_ui(&mut self, ui: &mut egui::Ui) {
        use crate::releases::{self, Check};
        let live = self.preview.is_none();
        let installed = self.installed_copy;
        if let Some(source) = self.updates.import_candidate.clone() {
            self.import_review_ui(ui, &source, live);
            return;
        }
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(44.0, 40.0), Sense::hover());
            ui.painter().rect_filled(r, 10, SURFACE);
            ui.painter().rect_filled(
                Rect::from_center_size(r.center() - vec2(0.0, 4.0), vec2(26.0, 14.0)),
                CornerRadius {
                    nw: 0,
                    ne: 0,
                    sw: 6,
                    se: 6,
                },
                WHITE,
            );
            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.label(RichText::new("Notch").font(heading(21.0)));
                ui.label(
                    RichText::new(format!("Version {}  ·  Windows x64", releases::VERSION))
                        .size(11.5)
                        .color(MUTED),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(if installed { "Installed" } else { "Portable" })
                        .size(11.0)
                        .color(MUTED),
                );
            });
        });
        divider(ui);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Updates").font(heading(12.0)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new("Stable channel").size(11.0).color(MUTED));
            });
        });
        ui.add_space(6.0);
        let (title, detail) = match &self.updates.state {
            Check::Unconnected => {
                if releases::feed_url().is_some() {
                    (
                        "Check when you're ready".to_owned(),
                        "Updates are checked only when you ask.".to_owned(),
                    )
                } else {
                    (
                        "Local release checks".to_owned(),
                        "No release server is connected. You can check a local release folder."
                            .to_owned(),
                    )
                }
            }
            Check::Checking => (
                "Checking releases…".into(),
                "This won't download or install anything.".into(),
            ),
            Check::Current => (
                "You're up to date".into(),
                format!(
                    "This copy is as new as the latest stable release from {}.",
                    if self.updates.source == "Release server" {
                        "the release server"
                    } else {
                        "that folder"
                    }
                ),
            ),
            Check::Empty => (
                "No stable releases found".into(),
                "This source has no compatible Notch release for Windows x64.".into(),
            ),
            Check::Available { version, bytes, .. } => (
                format!("Version {version} is available"),
                format!(
                    "{:.1} MB · Read the release notes below. In-app installation isn't enabled in this build.",
                    *bytes as f64 / 1_000_000.0
                ),
            ),
            Check::Failed(error) => ("Couldn't check for updates".into(), error.clone()),
        };
        egui::Frame::new()
            .fill(SURFACE)
            .corner_radius(10)
            .inner_margin(12)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    if matches!(self.updates.state, Check::Checking) {
                        ui.spinner();
                    }
                    ui.label(RichText::new(title).font(heading(13.0)));
                });
                ui.label(RichText::new(detail).size(12.0).color(MUTED));
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    if releases::feed_url().is_some()
                        && small_button(ui, "Check for updates", !self.updates.busy())
                        && live
                    {
                        self.updates.check(false, ui.ctx().clone());
                    }
                    if small_button(ui, "Check release folder…", !self.updates.busy()) && live {
                        self.updates.check(true, ui.ctx().clone());
                    }
                    if let Some(time) = &self.updates.checked_at {
                        ui.label(
                            RichText::new(format!("Checked {time}"))
                                .size(10.5)
                                .color(MUTED),
                        );
                    }
                });
            });
        ui.add_space(7.0);
        let available_notes = match &self.updates.state {
            Check::Available { version, notes, .. } => Some((version.clone(), notes.clone())),
            _ => None,
        };
        let label = available_notes
            .as_ref()
            .map(|(v, _)| format!("What's new in {v}"))
            .unwrap_or_else(|| format!("What's new in {}", releases::VERSION));
        let label = if self.updates.notes_open {
            "Hide release notes".into()
        } else {
            label
        };
        let toggle = ui.add(
            egui::Button::selectable(self.updates.notes_open, RichText::new(label).size(12.0))
                .frame(false),
        );
        if toggle.clicked() {
            self.updates.notes_open = !self.updates.notes_open;
        }
        if self.updates.notes_open {
            let notes = available_notes
                .as_ref()
                .map(|(_, n)| n.as_str())
                .filter(|n| !n.is_empty())
                .unwrap_or(if available_notes.is_some() {
                    "No release notes were included."
                } else {
                    releases::NOTES
                });
            // Release notes are plain text. No remote HTML, embedded content or executable links.
            ui.label(RichText::new(notes).size(12.0).color(MUTED));
        }
        divider(ui);
        ui.label(RichText::new("Your data").font(heading(12.0)));
        ui.label(RichText::new(if installed {"Stored separately from the app. Reinstalling keeps your history and layout."}
            else {"Stored in NotchData beside the app. Keep this folder when replacing the executable."}).size(12.0).color(MUTED));
        ui.add_space(5.0);
        let display_root = if !live && !installed {
            PathBuf::from("C:\\Notch\\NotchData")
        } else {
            self.data_root.clone()
        };
        ui.add(
            egui::Label::new(
                RichText::new(display_root.to_string_lossy())
                    .size(10.5)
                    .color(MUTED),
            )
            .truncate(),
        )
        .on_hover_text(display_root.to_string_lossy());
        ui.add_space(7.0);
        ui.horizontal_wrapped(|ui| {
            if small_button(ui, "Open data folder", true) && live {
                platform::open_path(&self.data_root);
            }
            if small_button(
                ui,
                if self.updates.data_busy {
                    "Working…"
                } else {
                    "Back up now"
                },
                !self.updates.data_busy,
            ) && live
            {
                self.updates.data_busy = true;
                self.updates.data_message.clear();
                self.send(Command::Settings(self.settings.clone()));
                self.notes.flush();
                self.send(Command::Backup);
            }
            if small_button(ui, "Import data…", !self.updates.data_busy) && live {
                self.updates.choose_import(ui.ctx().clone());
            }
            if let Some(path) = &self.updates.last_backup {
                if small_button(ui, "Open backup", true) && live {
                    platform::open_path(path);
                }
            }
        });
        if !self.updates.data_message.is_empty() {
            ui.add_space(5.0);
            ui.label(
                RichText::new(&self.updates.data_message)
                    .size(12.0)
                    .color(MUTED),
            );
        }
        ui.add_space(9.0);
        ui.label(
            RichText::new("Checks are manual. Nothing downloads or installs in the background.")
                .size(10.5)
                .color(MUTED),
        );
    }

    fn import_review_ui(&mut self, ui: &mut egui::Ui, source: &std::path::Path, live: bool) {
        ui.label(RichText::new("Import your data").font(heading(18.0)));
        ui.add_space(8.0);
        ui.label(
            RichText::new("Replace this copy's history, saved images and settings on restart?")
                .size(13.0),
        );
        ui.add_space(12.0);
        egui::Frame::new().fill(SURFACE).corner_radius(10).inner_margin(12).show(ui,|ui| {
            ui.label(RichText::new("From this folder").font(heading(12.0)));
            ui.add(egui::Label::new(RichText::new(source.to_string_lossy()).size(12.0).color(MUTED)).wrap());
            ui.add_space(9.0);
            ui.label(RichText::new("Current data will be backed up first. The source folder stays untouched, and the previous data folder is kept for recovery.").size(12.0).color(MUTED));
        });
        ui.add_space(10.0);
        ui.label(RichText::new("Encrypted history opens only for the same Windows user. Running timers won't be restored.").size(11.5).color(MUTED));
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            if small_button(ui, "Cancel", true) {
                self.updates.import_candidate = None;
            }
            if small_button(ui, "Restart & import", true) && live {
                match crate::storage::launch_import(source) {
                    Ok(()) => {
                        self.updates.import_candidate = None;
                        self.updates.data_busy = true;
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    Err(error) => self.updates.data_message = error,
                }
            }
        });
        if !self.updates.data_message.is_empty() {
            ui.add_space(8.0);
            ui.label(
                RichText::new(&self.updates.data_message)
                    .size(12.0)
                    .color(MUTED),
            );
        }
    }

    fn settings_ui(&mut self, ui: &mut egui::Ui) {
        ui.add_space(10.0);
        ui.label(RichText::new("Settings").font(heading(18.0)));
        ui.add_space(8.0);
        let sections = [
            (SettingsSection::Layout, "Layout"),
            (SettingsSection::Home, "Home"),
            (SettingsSection::Clock, "Island"),
            (SettingsSection::Behaviour, "Behaviour"),
            (SettingsSection::History, "History"),
            (SettingsSection::System, "System"),
            (SettingsSection::About, "About"),
        ];
        let widths: Vec<f32> = sections
            .iter()
            .map(|(_, label)| {
                ui.painter()
                    .layout_no_wrap((*label).into(), heading(10.5), WHITE)
                    .size()
                    .x
                    + 12.0
            })
            .collect();
        let extra = ((ui.available_width() - 24.0 - widths.iter().sum::<f32>()) / 7.0).max(0.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.spacing_mut().button_padding.x = 4.0;
            for ((section, label), width) in sections.into_iter().zip(widths) {
                if ui
                    .add_sized(
                        vec2(width + extra, 32.0),
                        egui::Button::selectable(
                            self.settings_section == section,
                            RichText::new(label).font(heading(10.5)),
                        )
                        .corner_radius(8)
                        .truncate(),
                    )
                    .clicked()
                {
                    self.settings_section = section;
                }
            }
        });
        divider(ui);
        let before = serde_json::to_string(&self.settings).unwrap_or_default();
        ui.push_id(self.settings_section as u8, |ui| {
            match self.settings_section {
                SettingsSection::Layout => {
                    ui.label(RichText::new("Display").font(heading(12.0)));
                    let selected = if self.settings.monitor_id.is_empty() {
                        "Main display (automatic)".into()
                    } else {
                        self.monitors
                            .iter()
                            .find(|m| m.id == self.settings.monitor_id)
                            .map(|m| m.label())
                            .unwrap_or("Unavailable · using main display".into())
                    };
                    ui.add_enabled_ui(!self.settings.follow_cursor, |ui| {
                        egui::ComboBox::from_id_salt("notch-monitor")
                            .width(430.0)
                            .selected_text(selected)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut self.settings.monitor_id,
                                    String::new(),
                                    "Main display (automatic)",
                                );
                                for monitor in &self.monitors {
                                    ui.selectable_value(
                                        &mut self.settings.monitor_id,
                                        monitor.id.clone(),
                                        monitor.label(),
                                    );
                                }
                            });
                    });
                    switch_row(
                        ui,
                        "Follow cursor to other displays",
                        Some("Moves after a short pause; stays put while you interact."),
                        &mut self.settings.follow_cursor,
                    );
                    divider(ui);
                    switch_row(
                        ui,
                        "Floating style",
                        Some("Turn off to attach the notch to the top edge."),
                        &mut self.settings.floating,
                    );
                    ui.add_space(8.0);
                    ui.columns(2, |columns| {
                        for (ui, target) in columns
                            .iter_mut()
                            .zip([ResizeTarget::Compact, ResizeTarget::Panel])
                        {
                            egui::Frame::new()
                                .fill(SURFACE)
                                .corner_radius(8)
                                .inner_margin(12)
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.label(
                                        RichText::new(if target == ResizeTarget::Compact {
                                            "Compact notch"
                                        } else {
                                            "Expanded panel"
                                        })
                                        .font(heading(12.0)),
                                    );
                                    let dimensions = if target == ResizeTarget::Compact {
                                        format!(
                                            "{} × {} px",
                                            self.settings.compact_width,
                                            self.settings.compact_height
                                        )
                                    } else if self.settings.auto_panel_height {
                                        format!(
                                            "{} px wide · Auto height",
                                            self.settings.panel_width
                                        )
                                    } else {
                                        format!(
                                            "{} × {} px",
                                            self.settings.panel_width, self.settings.panel_height
                                        )
                                    };
                                    ui.label(RichText::new(dimensions).size(12.0).color(MUTED));
                                    ui.add_space(7.0);
                                    if small_button(ui, "Resize…", true) {
                                        self.begin_resize_edit(target, ui.ctx());
                                    }
                                });
                        }
                    });
                    ui.add_space(10.0);
                    switch_row(
                        ui,
                        "Automatic panel height",
                        Some("Dragging the bottom edge switches to manual height."),
                        &mut self.settings.auto_panel_height,
                    );
                    ui.add_space(7.0);
                    ui.horizontal(|ui| {
                        if small_button(ui, "Reset sizes", true) {
                            let defaults = Settings::default();
                            self.settings.compact_width = defaults.compact_width;
                            self.settings.compact_height = defaults.compact_height;
                            self.settings.compact_title_width=defaults.compact_title_width;
                            self.settings.panel_width = defaults.panel_width;
                            self.settings.panel_height = defaults.panel_height;
                            self.settings.auto_panel_height = true;
                            self.settings.reveal_width = defaults.reveal_width;
                            self.settings.reveal_height = defaults.reveal_height;
                        }
                        ui.label(
                            RichText::new("Drag the panel's sides or lower corners to resize.")
                                .size(12.0)
                                .color(MUTED),
                        );
                    });
                }
                SettingsSection::Home => self.home_settings_ui(ui),
                SettingsSection::Clock => {
                    ui.label(RichText::new("Small island").font(heading(12.0)));
                    ui.horizontal_wrapped(|ui|{
                        for (label,width,height,title) in [("Snug",180,34,32),("Standard",252,38,64),("Roomy",320,46,96)] {if small_button(ui,label,true){self.settings.compact_width=width;self.settings.compact_height=height;self.settings.compact_title_width=title;}}
                        if small_button(ui,"Drag to resize…",true){self.begin_resize_edit(ResizeTarget::Compact,ui.ctx());}
                    });
                    ui.horizontal(|ui|{ui.label(RichText::new("Height").size(12.0).color(MUTED));
                        if small_button(ui,"−",self.settings.compact_height>28){self.settings.compact_height-=2;}
                        ui.label(format!("{} px",self.settings.compact_height));
                        if small_button(ui,"+",self.settings.compact_height<72){self.settings.compact_height+=2;}
                    });
                    ui.horizontal(|ui|{ui.label(RichText::new("Title space").size(12.0).color(MUTED));ui.add(egui::Slider::new(&mut self.settings.compact_title_width,24..=160).suffix(" px"));});
                    ui.label(RichText::new("Shorter title space makes room for controls. Width still fits enabled clock and battery.").size(12.0).color(MUTED));
                    ui.add_space(8.0);
                    switch_row(ui, "Track title", None, &mut self.settings.compact_title);
                    switch_row(
                        ui,
                        "Artwork or activity icon",
                        None,
                        &mut self.settings.compact_artwork,
                    );
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Playback controls").size(12.0).color(MUTED));
                        ui.checkbox(&mut self.settings.compact_previous, "Previous");
                        ui.checkbox(&mut self.settings.compact_play_pause, "Play / pause");
                        ui.checkbox(&mut self.settings.compact_next, "Next");
                    });
                    divider(ui);
                    switch_row(
                        ui,
                        "Time on the compact notch",
                        Some("Keep the current time beside music and timers."),
                        &mut self.settings.clock_compact,
                    );
                    switch_row(
                        ui,
                        "Time inside the expanded notch",
                        Some("Show the clock in every tab's header."),
                        &mut self.settings.clock_expanded,
                    );
                    switch_row(
                        ui,
                        "Battery on the compact notch",
                        Some("The small notch widens to fit enabled items."),
                        &mut self.settings.compact_battery,
                    );
                    switch_row(
                        ui,
                        "Battery in the expanded header",
                        None,
                        &mut self.settings.header_battery,
                    );
                    divider(ui);
                    egui::CollapsingHeader::new("Clock format").show(ui, |ui| {
                        switch_row(
                            ui,
                            "24-hour time",
                            Some("Turn off for 12-hour time with AM / PM."),
                            &mut self.settings.clock_24h,
                        );
                        switch_row(ui, "Show seconds", None, &mut self.settings.clock_seconds);
                        switch_row(
                            ui,
                            "Show date",
                            Some("Below the clock and on an idle notch."),
                            &mut self.settings.clock_date,
                        );
                    });
                }
                SettingsSection::Behaviour => {
                    switch_row(
                        ui,
                        "Click to expand",
                        Some("Hover reveals the small island. Click its background to open it."),
                        &mut self.settings.click_to_expand,
                    );
                    switch_row(
                        ui,
                        "Activity popups",
                        Some("Brief, quiet updates while the notch is compact."),
                        &mut self.settings.activity_popups,
                    );
                    egui::CollapsingHeader::new("Popup types").show(ui, |ui| {
                        ui.checkbox(&mut self.settings.popup_tracks, "Track changes");
                        ui.checkbox(&mut self.settings.popup_volume, "Playing-app volume");
                        ui.checkbox(
                            &mut self.settings.popup_charging,
                            "Charging and battery power",
                        );
                        ui.checkbox(&mut self.settings.popup_timer, "Completed timers");
                    });
                    switch_row(
                        ui,
                        "Hide when idle",
                        Some("Move to the top centre edge to bring it back."),
                        &mut self.settings.auto_hide,
                    );
                    let mut delay = self.settings.hide_delay as f32;
                    setting_slider(
                        ui,
                        "Hide after",
                        &mut delay,
                        0.0..=60.0,
                        "s",
                        self.settings.auto_hide,
                    );
                    self.settings.hide_delay = delay.round() as u64;
                    if self.settings.hide_delay == 0 {
                        ui.label(
                            RichText::new("Closes as soon as the pointer leaves")
                                .size(12.0)
                                .color(MUTED),
                        );
                    }
                    switch_row(
                        ui,
                        "Hide over fullscreen apps",
                        None,
                        &mut self.settings.hide_fullscreen,
                    );
                    switch_row(
                        ui,
                        "Reduce motion",
                        Some("Use instant transitions and quieter feedback."),
                        &mut self.settings.reduce_motion,
                    );
                    ui.add_space(5.0);
                    egui::CollapsingHeader::new("Reveal area").show(ui, |ui| {
                        size_slider(
                            ui,
                            "Width",
                            &mut self.settings.reveal_width,
                            180..=800,
                            true,
                        );
                        size_slider(
                            ui,
                            "Depth",
                            &mut self.settings.reveal_height,
                            12..=200,
                            true,
                        );
                    });
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(
                            "Ctrl + Alt + N · Recovery     Customize shortcuts in System",
                        )
                        .size(12.0)
                        .color(MUTED),
                    );
                }
                SettingsSection::History => {
                    switch_row(
                        ui,
                        "Clipboard history",
                        Some("Copied text stays encrypted for your Windows user."),
                        &mut self.settings.capture_text,
                    );
                    switch_row(
                        ui,
                        "Save copied images",
                        Some("Screenshots and pictures stay on this computer."),
                        &mut self.settings.capture_images,
                    );
                    let mut limit = self.settings.image_limit as f32;
                    setting_slider(
                        ui,
                        "Keep the latest",
                        &mut limit,
                        5.0..=100.0,
                        " images",
                        true,
                    );
                    self.settings.image_limit = limit.round() as usize;
                    ui.add_space(12.0);
                    if small_button(ui, "Open saved images", true) {
                        self.send(Command::OpenImages);
                    }
                    self.privacy_settings_ui(ui);
                }
                SettingsSection::System => self.system_settings_ui(ui),
                SettingsSection::About => self.about_ui(ui),
            }
        });
        self.settings.normalize();
        if before != serde_json::to_string(&self.settings).unwrap_or_default() {
            self.queue_settings_save();
        }
        ui.add_space(8.0);
    }

    fn search_ui(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        let response = egui::Frame::new()
            .fill(SURFACE)
            .corner_radius(9)
            .inner_margin(8)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(22.0, 28.0), Sense::hover());
                    draw_icon(
                        ui.painter(),
                        Rect::from_center_size(r.center(), vec2(17.0, 17.0)),
                        Icon::Search,
                        MUTED,
                    );
                    let response = ui.add_sized(
                        vec2((ui.available_width() - 37.0).max(40.0), 28.0),
                        egui::TextEdit::singleline(&mut self.query)
                            .frame(false)
                            .hint_text("Search apps and files")
                            .font(body_font(15.0))
                            .margin(vec2(2.0, 4.0)),
                    );
                    if ui
                        .add_enabled(
                            !self.query.is_empty(),
                            egui::Button::new("×")
                                .frame(false)
                                .min_size(vec2(24.0, 26.0)),
                        )
                        .on_hover_text("Clear search")
                        .clicked()
                    {
                        self.query.clear();
                        response.request_focus();
                        let _ = self.workers.search.send(String::new());
                        self.result_index = 0;
                    }
                    response
                })
                .inner
            })
            .inner;
        if self.focus_search {
            response.request_focus();
            self.focus_search = false;
        }
        if response.changed() {
            self.result_index = 0;
            let _ = self.workers.search.send(self.query.clone());
        }
        let keyboard =
            ui.input(|i| i.key_pressed(egui::Key::ArrowDown) || i.key_pressed(egui::Key::ArrowUp));
        if ui.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
            self.result_index = (self.result_index + 1).min(self.results.len().saturating_sub(1));
        }
        if ui.input(|i| i.key_pressed(egui::Key::ArrowUp)) {
            self.result_index = self.result_index.saturating_sub(1);
        }
        let mut open = ui
            .input(|i| i.key_pressed(egui::Key::Enter))
            .then_some(self.result_index);
        ui.add_space(8.0);
        egui::ScrollArea::vertical()
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .max_height((self.body_height - 58.0).max(60.0))
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                for (i, (name, path)) in self.results.iter().enumerate() {
                    let (r, response) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 45.0), Sense::click());
                    let selected = i == self.result_index;
                    if selected || response.hovered() {
                        ui.painter().rect_filled(
                            r,
                            7,
                            if selected {
                                Color32::from_gray(29)
                            } else {
                                SURFACE
                            },
                        );
                    }
                    let app = path.extension().is_some_and(|ext| {
                        ext.eq_ignore_ascii_case("lnk")
                            || ext.eq_ignore_ascii_case("exe")
                            || ext.eq_ignore_ascii_case("url")
                    });
                    draw_icon(
                        ui.painter(),
                        Rect::from_center_size(r.left_center() + vec2(20.0, 0.0), vec2(18.0, 18.0)),
                        if app { Icon::Grid } else { Icon::File },
                        MUTED,
                    );
                    paint_single_line(
                        ui,
                        Rect::from_min_max(
                            r.min + vec2(42.0, 5.0),
                            r.right_top() + vec2(-45.0, 24.0),
                        ),
                        name,
                        body_font(13.0),
                        WHITE,
                    );
                    let detail = if app {
                        "Application".into()
                    } else {
                        path.parent()
                            .map_or_else(String::new, |p| p.display().to_string())
                    };
                    paint_single_line(
                        ui,
                        Rect::from_min_max(
                            r.min + vec2(42.0, 25.0),
                            r.right_bottom() - vec2(45.0, 3.0),
                        ),
                        &detail,
                        body_font(10.0),
                        MUTED,
                    );
                    if selected {
                        let at = r.right_center() - vec2(18.0, 0.0);
                        ui.painter().line_segment(
                            [at + vec2(5.0, -5.0), at + vec2(5.0, 2.0)],
                            Stroke::new(1.0_f32, MUTED),
                        );
                        ui.painter().line_segment(
                            [at + vec2(5.0, 2.0), at - vec2(4.0, -2.0)],
                            Stroke::new(1.0_f32, MUTED),
                        );
                        ui.painter().line_segment(
                            [at - vec2(4.0, -2.0), at + vec2(0.0, -2.0)],
                            Stroke::new(1.0_f32, MUTED),
                        );
                        ui.painter().line_segment(
                            [at - vec2(4.0, -2.0), at + vec2(0.0, 6.0)],
                            Stroke::new(1.0_f32, MUTED),
                        );
                        if keyboard {
                            response.scroll_to_me(None);
                        }
                    }
                    if response.clicked() {
                        self.result_index = i;
                    }
                    if response.double_clicked() {
                        open = Some(i);
                    }
                    response.on_hover_text(path.display().to_string());
                }
                if self.results.is_empty() {
                    ui.add_space(20.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new(if self.query.is_empty() {
                                "Find something"
                            } else {
                                "No results"
                            })
                            .font(heading(14.0))
                            .color(MUTED),
                        );
                    });
                    ui.add_space(20.0);
                }
            });
        if let Some((name, path)) = open.and_then(|i| self.results.get(i)).cloned() {
            self.send(Command::Open(Entry {
                id: 0,
                kind: Kind::File,
                label: name,
                path,
                text: String::new(),
                hash: 0,
                time: 0,
                pinned: false,
            }));
            self.island.collapse();
        }
    }
    fn app_volume_ui(&mut self, ui: &mut egui::Ui) {
        let audio = self.audio.clone();
        let source = self.media.source_id.clone();
        let enabled = audio
            .as_ref()
            .is_some_and(|a| a.source_id == source && a.controllable());
        let confirmed = audio.as_ref().map_or(0.0, |a| a.volume);
        let mut value = self.volume_edit.value(&source, confirmed);
        let pending = self.volume_edit.pending(&source);
        let muted = audio.as_ref().is_some_and(|a| a.muted);
        let label = audio.as_ref().map_or("App volume", |a| a.app_name.as_str());
        let hint = audio
            .as_ref()
            .map_or("No playing app is available", AppAudio::hint);
        ui.horizontal(|ui| {
            ui.add_sized(
                vec2(100.0, 26.0),
                egui::Label::new(RichText::new(label).size(12.0).color(MUTED)).truncate(),
            );
            if icon_button(
                ui,
                if muted { Icon::Muted } else { Icon::Volume },
                false,
                enabled && !pending,
                if muted {
                    "Restore app volume"
                } else {
                    "Mute this app"
                },
            ) {
                if self.preview.is_none() {
                    self.volume_error.clear();
                    let request = self.volume_edit.begin(&source, confirmed, Instant::now());
                    self.media_command(MediaCommand::Mute(source.clone(), request));
                }
            }
            let response = volume_slider(ui, &mut value, enabled);
            if response.changed() && self.preview.is_none() {
                self.volume_error.clear();
                let request = self.volume_edit.begin(&source, value, Instant::now());
                self.media_command(MediaCommand::Volume(source.clone(), value, request));
            }
            response.on_hover_text(hint);
            ui.label(
                RichText::new(if enabled {
                    format!(
                        "{}%{}",
                        (value * 100.0).round(),
                        if pending { " …" } else { "" }
                    )
                } else {
                    "—".into()
                })
                .size(12.0)
                .color(MUTED),
            );
        });
        if !self.volume_error.is_empty() {
            ui.add(
                egui::Label::new(
                    RichText::new(&self.volume_error)
                        .size(12.0)
                        .color(Color32::from_rgb(240, 185, 130)),
                )
                .truncate(),
            )
            .on_hover_text(&self.volume_error);
        }
    }

    fn active_timer(&self) -> &crate::timer::Timer {
        if self.timer_page.mode == crate::timer_view::Mode::Pomodoro
            || (self.timer.end.is_none() && self.timer_page.pomodoro.end.is_some())
        {
            &self.timer_page.pomodoro
        } else {
            &self.timer
        }
    }
    fn timer_ui(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.0);
        if crate::timer_view::show(
            ui,
            &mut self.timer,
            &mut self.timer_page,
            &self.settings,
            self.local_time,
        ) {
            self.clear_timer_notice();
        }
    }
    fn clear_timer_notice(&mut self) {
        if self.status == "Timer finished." || self.status == "Pomodoro finished." {
            self.status.clear();
            self.update_tray_tooltip();
        }
    }
    fn polish_preview_input(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        let mut test = self.polish_preview.take().unwrap();
        test.clock_epoch.get_or_insert_with(chrono::Local::now);
        raw.events
            .retain(|event| matches!(event, egui::Event::Screenshot { .. }));
        raw.focused = true;
        raw.time = Some(test.frame as f64 / 60.0);
        raw.predicted_dt = 1.0 / 60.0;
        let click = |at, pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let rows = ctx
            .data(|d| {
                d.get_temp::<Vec<crate::home_board::Target>>(egui::Id::new("home-board-targets"))
            })
            .unwrap_or_default();
        if test.timer {
            if test.wheel {
                let wheel_rect = ctx
                    .data(|d| d.get_temp::<Rect>(egui::Id::new("timer-wheel-rect")))
                    .unwrap_or(Rect::NOTHING);
                if test.frame == 20 {
                    test.origin = wheel_rect.center();
                    if !wheel_rect.is_positive() {
                        test.failures.push("Missing timer wheel geometry".into());
                    }
                }
                if test.frame == 21 {
                    raw.events.extend([
                        egui::Event::PointerMoved(test.origin),
                        click(test.origin, true),
                    ]);
                }
                if (22..=60).contains(&test.frame) {
                    let t = ((test.frame - 22) as f32 / 36.0).clamp(0.0, 1.0);
                    let ease = t * t * (3.0 - 2.0 * t);
                    test.target = test.origin - vec2(120.0 * ease, 0.0);
                    raw.events.push(egui::Event::PointerMoved(test.target));
                }
                if test.frame == 62 {
                    raw.events.push(click(test.target, false));
                }
                if test.frame == 70
                    && (self.timer.length.as_secs() <= 900 || self.timer.end.is_some())
                {
                    test.failures
                        .push("Wheel drag didn't select a longer idle duration".into());
                }
            } else {
                self.timer.length = Duration::from_secs(1200);
                self.timer.left =
                    Duration::from_secs_f64((905.1 - (test.frame as f64 - 20.0) / 60.0).max(0.0));
                self.timer.end = Some(Instant::now() + self.timer.left);
            }
            if (20..92).contains(&test.frame) {
                test.pending
                    .push_back(format!("motion-{:02}", test.frame - 20));
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
            }
        } else {
            match test.frame {
                20 => {
                    if rows.len() != HomeWidget::ALL.len() {
                        test.failures.push("Missing Home block geometry".into());
                    } else {
                        test.origin = rows[0].grip.center();
                        test.target = rows[2].grip.center();
                    }
                    test.baseline = self.settings_write_requests.get();
                    test.viewport = self.viewport_updates;
                    test.before = self.settings.home_slots().to_vec();
                }
                21 => raw.events.extend([
                    egui::Event::PointerMoved(test.origin),
                    click(test.origin, true),
                ]),
                22 => raw
                    .events
                    .push(egui::Event::PointerMoved(test.origin + vec2(12.0, 0.0))),
                24 => raw.events.push(egui::Event::PointerMoved(test.target)),
                25 => {
                    if self.settings.home_slots().get(2) != test.before.first() {
                        test.failures.push("Order didn't update while held".into());
                    }
                    self.settings_save_due = Some(Instant::now() - Duration::from_millis(1));
                }
                26 => {
                    test.pending.push_back("reorder-held".into());
                    ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
                }
                28 => {
                    if self.settings_write_requests.get() != test.baseline {
                        test.failures.push("Settings sent before release".into());
                    }
                }
                30 => raw.events.push(click(test.target, false)),
                31 => {
                    if self.settings_write_requests.get() == test.baseline {
                        self.settings_save_due = Some(Instant::now() - Duration::from_millis(1));
                    }
                }
                33 => {
                    if self.settings_write_requests.get() != test.baseline + 1 {
                        test.failures.push(format!(
                            "Drop settings writes: {}",
                            self.settings_write_requests.get() - test.baseline
                        ));
                    }
                    test.committed = self.settings.home_slots().to_vec();
                }
                36 => {
                    if let Some(source) =
                        rows.iter().find(|r| Some(&r.widget) == test.before.first())
                    {
                        test.origin = source.grip.center();
                        test.target = rows[0].grip.center();
                    }
                }
                37 => raw.events.extend([
                    egui::Event::PointerMoved(test.origin),
                    click(test.origin, true),
                ]),
                38 => raw
                    .events
                    .push(egui::Event::PointerMoved(test.origin + vec2(12.0, 0.0))),
                40 => raw.events.push(egui::Event::PointerMoved(test.target)),
                42 => raw.events.push(egui::Event::Key {
                    key: egui::Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Default::default(),
                }),
                44 => {
                    if self.settings.home_slots() != test.committed {
                        test.failures
                            .push("Escape didn't restore the previous order".into());
                    }
                    raw.events.push(click(test.target, false));
                }
                60 => {
                    test.pending.push_back("reorder-final".into());
                    ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
                }
                _ => {}
            }
        }
        let finish = if test.timer { 100 } else { 70 };
        if test.frame >= finish && test.pending.is_empty() {
            if !test.timer && self.viewport_updates != test.viewport {
                test.failures
                    .push("Reordering changed the native viewport".into());
            }
            if let Some(directory) = &self.preview {
                let _ = std::fs::create_dir_all(directory);
                if test.timer {
                    if test.captured != 72 {
                        test.failures
                            .push(format!("Only {} timer frames captured", test.captured));
                    }
                    if let Err(error) = export_motion_gif(directory, u32::MAX, true) {
                        test.failures.push(error.to_string());
                    }
                }
                let report = serde_json::json!({"passed":test.failures.is_empty(),"kind":if test.wheel{"wheel-drag"}else if test.timer{"timer-motion"}else{"live-home-reorder"},"captured_frames":test.captured,"live_preview_before_release":!test.timer,"held_settings_writes":0,"drop_settings_writes":if test.timer{0}else{1},"cancel_restored":!test.timer,"native_viewport_changes":if test.timer{0}else{self.viewport_updates-test.viewport},"failures":test.failures});
                let _ = std::fs::write(
                    directory.join("polish-test.json"),
                    serde_json::to_vec_pretty(&report).unwrap(),
                );
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        test.frame += 1;
        self.polish_preview = Some(test);
    }
    fn polish_preview_events(&mut self, ctx: &egui::Context) {
        let Some(directory) = self.preview.clone() else {
            return;
        };
        for event in ctx.input(|i| i.events.clone()) {
            if let egui::Event::Screenshot { image, .. } = event {
                let name = self
                    .polish_preview
                    .as_mut()
                    .and_then(|test| test.pending.pop_front());
                if let Some(name) = name {
                    let _ = std::fs::create_dir_all(&directory);
                    let rgba: Vec<u8> = image
                        .pixels
                        .iter()
                        .flat_map(|p| p.to_srgba_unmultiplied())
                        .collect();
                    if let Some(mut bitmap) =
                        image::RgbaImage::from_raw(image.size[0] as u32, image.size[1] as u32, rgba)
                    {
                        let ppp = ctx.pixels_per_point();
                        let left =
                            ((self.canvas.x * 0.5 - self.settings.panel_width as f32 * 0.5 - 10.0)
                                * ppp)
                                .floor()
                                .max(0.0) as u32;
                        let width = (((self.settings.panel_width as f32 + 20.0) * ppp).ceil()
                            as u32)
                            .min(bitmap.width() - left);
                        let height = (((self.rect.bottom() + 12.0) * ppp).ceil() as u32)
                            .min(bitmap.height());
                        let crop =
                            image::imageops::crop(&mut bitmap, left, 0, width, height).to_image();
                        if let Err(error) = crop.save(directory.join(format!("{name}.png"))) {
                            self.polish_preview
                                .as_mut()
                                .unwrap()
                                .failures
                                .push(error.to_string());
                        }
                        self.polish_preview.as_mut().unwrap().captured += 1;
                    }
                }
            }
        }
        ctx.request_repaint_after(Duration::from_millis(16));
    }

    fn preview_events(&mut self, ctx: &egui::Context) {
        if self.seek_preview.is_some() {
            ctx.request_repaint();
            return;
        }
        if self.polish_preview.is_some() {
            self.polish_preview_events(ctx);
            return;
        }
        if self.resize_test.is_some() {
            ctx.request_repaint();
            return;
        }
        let Some(directory) = self.preview.clone() else {
            return;
        };
        for event in ctx.input(|i| i.events.clone()) {
            if let egui::Event::Screenshot { image, .. } = event {
                let _ = std::fs::create_dir_all(&directory);
                let layer_scale = |name| {
                    ctx.layer_transform_to_global(egui::LayerId::new(
                        egui::Order::Foreground,
                        egui::Id::new(name),
                    ))
                    .unwrap_or_default()
                    .scaling
                };
                let clear_bounds =
                    ctx.data(|d| d.get_temp::<[f32; 4]>(egui::Id::new("gallery-clear-bounds")));
                let clear_inside = clear_bounds.map(|b| {
                    self.rect.contains(pos2(b[0], b[1])) && self.rect.contains(pos2(b[2], b[3]))
                });
                let metrics = serde_json::json!({"gallery_clear_inside":clear_inside,"version":env!("CARGO_PKG_VERSION"),"pixels_per_point":ctx.pixels_per_point(),"native_monitor_pixels_per_point":ctx.native_pixels_per_point(),"zoom_factor":ctx.zoom_factor(),"panel_width":self.settings.panel_width,"expanded_text_layer_scale":layer_scale("notch-expanded"),"compact_text_layer_scale":layer_scale("notch-compact"),"popup_text_layer_scale":layer_scale("activity-popup"),"minimum_text_points":12.0,"ai_reading":crate::ai_chat_ui::metrics(ctx),"visible_width":self.rect.width(),"visible_height":self.rect.height(),"body_status_space":if self.status.is_empty(){0.0}else{20.0},"header_copy_feedback":ctx.data(|d|d.get_temp::<bool>(egui::Id::new("header-copy-feedback")).unwrap_or(false))});
                let _ = std::fs::write(
                    directory.join("render-info.json"),
                    serde_json::to_vec_pretty(&metrics).unwrap(),
                );
                let names = [
                    "media",
                    "clipboard",
                    "images",
                    "shelf",
                    "settings",
                    "compact",
                    "hidden",
                ];
                let name = if let Some(view) = &self.preview_view {
                    view.clone()
                } else if self.preview_stage < 7 {
                    names[self.preview_stage].to_string()
                } else {
                    format!("motion-{:02}", self.preview_stage - 7)
                };
                let rgba: Vec<u8> = image
                    .pixels
                    .iter()
                    .flat_map(|p| p.to_srgba_unmultiplied())
                    .collect();
                let height = if self.preview_view.is_some() {
                    ((self
                        .rect
                        .union(self.resize_toolbar)
                        .union(self.sleep_feedback_rect)
                        .bottom()
                        + 12.0)
                        * ctx.pixels_per_point())
                    .ceil() as usize
                } else {
                    image.size[1]
                }
                .min(image.size[1]);
                let (left, right) = if self.preview_view.is_some() {
                    let bounds = self
                        .rect
                        .union(self.resize_toolbar)
                        .union(self.sleep_feedback_rect)
                        .expand(12.0);
                    (
                        (bounds.left() * ctx.pixels_per_point()).floor().max(0.0) as usize,
                        ((bounds.right() * ctx.pixels_per_point()).ceil() as usize)
                            .min(image.size[0]),
                    )
                } else {
                    (0, image.size[0])
                };
                let mut cropped = Vec::with_capacity((right - left) * height * 4);
                for row in 0..height {
                    cropped.extend_from_slice(
                        &rgba[(row * image.size[0] + left) * 4..(row * image.size[0] + right) * 4],
                    );
                }
                let _ = image::save_buffer(
                    directory.join(format!("{name}.png")),
                    &cropped,
                    (right - left) as u32,
                    height as u32,
                    image::ColorType::Rgba8,
                );
                if self.preview_view.is_some() {
                    self.preview_stage = 79;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    return;
                }
                self.preview_stage += 1;
                self.preview_pending = false;
                self.preview_frames = 0;
                if self.preview_stage == 7 && std::env::args().any(|a| a == "--preview-stills-only")
                {
                    self.preview_stage = 79;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    return;
                }
                if self.preview_stage == 1 {
                    self.seed_preview(ctx);
                }
                match self.preview_stage {
                    1 => self.tab = Tab::Clipboard,
                    2 => self.tab = Tab::Images,
                    3 => self.tab = Tab::Files,
                    4 => self.tab = Tab::Settings,
                    5 => self.island.expanded = false,
                    6 => self.hide.state = Visibility::AutoHidden,
                    7 => {
                        self.history.images.clear();
                        self.tab = Tab::Media;
                    }
                    79 => {
                        let screen = self.active_monitor.geometry(ctx.pixels_per_point()).0;
                        let layout = NotchLayout::new(&self.settings, self.home_height(), screen);
                        let height = ((layout.expanded[1] + layout.y + 12.0)
                            * ctx.pixels_per_point())
                        .ceil() as u32;
                        if let Err(error) = export_motion_gif(&directory, height, false) {
                            let _ = std::fs::write(
                                directory.join("motion-error.txt"),
                                error.to_string(),
                            );
                        }
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    _ => {}
                }
            }
        }
        if (7..79).contains(&self.preview_stage) {
            self.preview_pose(self.preview_stage - 7, ctx.pixels_per_point());
        }
        self.preview_frames += 1;
        let still = self.preview_stage < 7
            && self.motion.width.velocity.abs() < 0.1
            && self.motion.height.velocity.abs() < 0.1
            && self.motion.reveal.velocity.abs() < 0.05
            && self.tab_opacity.velocity.abs() < 0.05;
        let still = still
            && self.popup_blend.velocity.abs() < 0.05
            && self.motion.height.velocity.abs() < 0.1;
        if self.preview_frames > 2
            && (!ctx.data(|d| {
                d.get_temp::<bool>(egui::Id::new("ai-syntax-pending"))
                    .unwrap_or(false)
                    || d.get_temp::<bool>(egui::Id::new("ai-attachment-pending"))
                        .unwrap_or(false)
            }) || self.preview_frames > 240)
            && !self.preview_pending
            && self.preview_stage < 79
            && (still || self.preview_stage >= 7)
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
            self.preview_pending = true;
        }
        ctx.request_repaint_after(Duration::from_millis(if self.preview_stage >= 7 {
            8
        } else {
            60
        }));
    }
    fn preview_pose(&mut self, index: usize, scale: f32) {
        self.tab = Tab::Media;
        self.last_tab = Tab::Media;
        self.tab_opacity.snap(1.0);
        self.nav_motion.snap(0.0);
        self.motion = PanelMotion::new();
        let layout = NotchLayout::new(
            &self.settings,
            self.home_height(),
            [
                platform::primary_width() / scale,
                platform::primary_height() / scale,
            ],
        );
        let cw = layout.compact[0];
        let ch = layout.compact[1];
        let ew = layout.expanded[0];
        let eh = layout.expanded[1];
        if index < 20 {
            self.island.expanded = true;
            self.hide.state = Visibility::Visible;
            self.motion.step(cw, ch, true, false, 0.0, true);
            for _ in 0..index {
                self.motion.step(ew, eh, true, true, 0.025, false);
            }
        } else if index < 40 {
            self.island.expanded = false;
            self.hide.state = Visibility::Visible;
            self.motion.step(ew, eh, true, true, 0.0, true);
            for _ in 0..index - 20 {
                self.motion.step(cw, ch, true, false, 0.025, false);
            }
        } else if index < 56 {
            self.island.expanded = false;
            self.hide.state = Visibility::AutoHidden;
            self.motion.step(cw, ch, true, false, 0.0, true);
            for _ in 0..index - 40 {
                self.motion.step(cw, ch, false, false, 0.025, false);
            }
        } else {
            self.island.expanded = false;
            self.hide.state = Visibility::Visible;
            self.motion.step(cw, ch, false, false, 0.0, true);
            for _ in 0..index - 56 {
                self.motion.step(cw, ch, true, false, 0.025, false);
            }
        }
    }

    fn seed_preview(&mut self, ctx: &egui::Context) {
        // Demo-only data: never present in normal execution or written into local history.
        for i in 0..4u64 {
            let mut rgba = Vec::new();
            for y in 0..64 {
                for x in 0..96 {
                    let base = ((x + y + i as usize * 27) % 110) as u8;
                    rgba.extend_from_slice(&[35 + base / 2, 55 + base / 2, 67 + base, 255]);
                }
            }
            self.textures.insert(
                i + 1,
                texture(
                    ctx,
                    format!("fixture-{i}"),
                    Pixels {
                        size: [96, 64],
                        rgba,
                    },
                ),
            );
            self.requested.insert(i + 1);
            self.history.images.push(Entry {
                id: i + 1,
                kind: Kind::Image,
                label: format!("Capture {}", i + 1),
                text: String::new(),
                path: format!("{}.png", i + 1).into(),
                hash: 0,
                time: 0,
                pinned: false,
            });
        }
        for (i, label) in ["Notes.txt", "Design.png", "Report.pdf", "Project.zip"]
            .iter()
            .enumerate()
        {
            self.history.shelf.push(Entry {
                id: 20 + i as u64,
                kind: Kind::File,
                label: label.to_string(),
                text: String::new(),
                path: PathBuf::from(label),
                hash: 0,
                time: 0,
                pinned: false,
            });
        }
        let examples = [
            "feature/compact-clipboard",
            "const spacing = 4;",
            "Meeting notes — next steps and open questions",
            r"C:\Projects\notch\src\ui.rs",
            "Build finished successfully",
            "https://example.com/design-notes",
            "Fix copy feedback without resizing the panel",
            "cargo test --locked",
            "Plan tomorrow's focus session",
            "Keep full text available in the hover preview",
        ];
        for i in 0..30 {
            let text = if i < examples.len() {
                examples[i].to_string()
            } else {
                format!("{} · {}", examples[i % examples.len()], i + 1)
            };
            self.history.clipboard.push(Entry {
                id: 40 + i as u64,
                kind: Kind::Text,
                label: text.clone(),
                text,
                path: PathBuf::new(),
                hash: 0,
                time: 0,
                pinned: false,
            });
        }
    }
}

impl eframe::App for Notch {
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        if self.preview.is_some() {
            if let Some(view) = self.preview_view.as_deref() {
                if let Some(label) = ["Chat", "Overview", "Connection", "Saved"]
                    .into_iter()
                    .find(|label| view.contains(&format!("hover-{}", label.to_lowercase())))
                {
                    if let Some(rect) = ctx.data(|d| d.get_temp::<Rect>(egui::Id::new(("ai-nav-target", label)))) {
                        raw.events.retain(|event| matches!(event, egui::Event::Screenshot { .. }));
                        raw.focused = true;
                        let pos = rect.center();
                        raw.events.push(egui::Event::PointerMoved(pos));
                        if view.contains("-pressed")
                            && !ctx.input(|i| i.pointer.primary_down())
                            && ctx.data(|d| d.get_temp::<bool>(egui::Id::new("ai-nav-hover-inside"))) == Some(true)
                        {
                            raw.events.push(egui::Event::PointerButton {
                                pos,
                                button: egui::PointerButton::Primary,
                                pressed: true,
                                modifiers: Default::default(),
                            });
                        }
                    }
                    return;
                }
            }
        }
        if self.seek_preview.is_some() {
            self.seek_preview_input(ctx, raw);
            return;
        }
        if self.polish_preview.is_some() {
            self.polish_preview_input(ctx, raw);
            return;
        }
        let Some(mut test) = self.resize_test.take() else {
            return;
        };
        raw.events.clear();
        raw.focused = true;
        if test.frame == 8 {
            test.viewport_baseline = self.viewport_updates;
        }
        if test.frame >= 12 {
            let cycle = (test.frame - 12) / 32;
            let phase = (test.frame - 12) % 32;
            if cycle >= 12 {
                let viewport_changes = self.viewport_updates - test.viewport_baseline;
                if viewport_changes != 0 {
                    test.failures
                        .push(format!("Native viewport changed {viewport_changes} times"));
                }
                let report = serde_json::json!({"passed": test.failures.is_empty(), "drag_cycles":12,
                    "cancelled_drags":2, "native_viewport_changes_during_drags":viewport_changes,
                    "settings_write_requests":self.settings_write_requests.get(), "failures":test.failures});
                if let Some(directory) = &self.preview {
                    let _ = std::fs::create_dir_all(directory);
                    let _ = std::fs::write(
                        directory.join("resize-test.json"),
                        serde_json::to_vec_pretty(&report).unwrap(),
                    );
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else {
                let target = if cycle % 2 == 0 {
                    ResizeTarget::Panel
                } else {
                    ResizeTarget::Compact
                };
                let edge = match cycle {
                    0 | 5 | 6 => ResizeEdge::Right,
                    2 | 7 | 11 => ResizeEdge::BottomLeft,
                    3 | 8 => ResizeEdge::Bottom,
                    _ => ResizeEdge::BottomRight,
                };
                let delta = match cycle {
                    0 => vec2(100.0, 0.0),
                    1 => vec2(80.0, 28.0),
                    2 => vec2(-160.0, 90.0),
                    3 => vec2(0.0, 100.0),
                    4 => vec2(10000.0, 10000.0),
                    5 | 6 => vec2(-10000.0, 0.0),
                    7 => vec2(10000.0, -10000.0),
                    8 => vec2(0.0, -10000.0),
                    9 => vec2(50.0, 20.0),
                    10 => vec2(70.0, 50.0),
                    _ => vec2(-40.0, 12.0),
                };
                if phase == 0 {
                    self.settings = Settings::default();
                    self.resize_edit = if target == ResizeTarget::Compact {
                        Some(target)
                    } else {
                        None
                    };
                    self.island.expanded = target == ResizeTarget::Panel;
                    self.tab = Tab::Settings;
                    self.instant_transition = true;
                    test.before = Some(self.settings.clone());
                    test.write_baseline = self.settings_write_requests.get();
                }
                if phase == 4 {
                    test.origin = match edge {
                        ResizeEdge::Right => self.rect.right_center() - vec2(2.0, 0.0),
                        ResizeEdge::BottomLeft => self.rect.left_bottom() + vec2(4.0, -4.0),
                        ResizeEdge::Bottom => self.rect.center_bottom() - vec2(0.0, 2.0),
                        _ => self.rect.right_bottom() - vec2(4.0, 4.0),
                    };
                    test.last = test.origin;
                    raw.events.push(egui::Event::PointerMoved(test.origin));
                    raw.events.push(egui::Event::PointerButton {
                        pos: test.origin,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    });
                }
                if (5..=20).contains(&phase) {
                    test.last = test.origin + delta * ((phase - 4) as f32 / 16.0);
                    raw.events.push(egui::Event::PointerMoved(test.last));
                    if self.resize_drag.is_none() {
                        test.failures
                            .push(format!("Cycle {cycle}: drag lost at phase {phase}"));
                    }
                    if self.settings_write_requests.get() != test.write_baseline {
                        test.failures
                            .push(format!("Cycle {cycle}: saved during a held drag"));
                    }
                    if phase == 20 && matches!(cycle, 9 | 10) {
                        raw.events.push(egui::Event::Key {
                            key: egui::Key::Escape,
                            physical_key: None,
                            pressed: true,
                            repeat: false,
                            modifiers: egui::Modifiers::NONE,
                        });
                    }
                }
                if phase == 21 {
                    raw.events.push(egui::Event::PointerButton {
                        pos: test.last,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: egui::Modifiers::NONE,
                    });
                }
                if phase == 22 {
                    if self.resize_drag.is_some() {
                        test.failures
                            .push(format!("Cycle {cycle}: drag stayed captured after release"));
                    }
                    let before = test.before.as_ref().unwrap();
                    let same = (
                        self.settings.panel_width,
                        self.settings.panel_height,
                        self.settings.compact_width,
                        self.settings.compact_height,
                        self.settings.auto_panel_height,
                    ) == (
                        before.panel_width,
                        before.panel_height,
                        before.compact_width,
                        before.compact_height,
                        before.auto_panel_height,
                    );
                    if same != matches!(cycle, 9 | 10) {
                        test.failures.push(format!(
                            "Cycle {cycle}: unexpected dimensions/cancel result"
                        ));
                    }
                    // Advance the debounce deadline without changing the user's clock.
                    self.settings_save_due = Some(Instant::now());
                }
                if phase == 24 && self.settings_write_requests.get() != test.write_baseline + 1 {
                    test.failures.push(format!(
                        "Cycle {cycle}: expected exactly one save after release"
                    ));
                }
            }
        }
        test.frame += 1;
        self.resize_test = Some(test);
        ctx.request_repaint();
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.transfers.shutdown();
        self.notes.flush();
        self.workers.flush_settings(self.settings.clone());
    }
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.notes.tick(ctx);
        if self.preview.is_none(){self.calendar.tick();self.transfers.tick();}
        if let Some(ppp) = ctx.data(|d| d.get_temp::<f32>(egui::Id::new("preview-dpi"))) {
            let zoom = ppp
                / ctx
                    .native_pixels_per_point()
                    .unwrap_or_else(platform::primary_scale);
            if (ctx.zoom_factor() - zoom).abs() > 0.0001 {
                ctx.set_zoom_factor(zoom);
            }
        }
        self.local_time = if let Some(test) = self.polish_preview.as_ref().filter(|test| test.timer)
        {
            test.clock_epoch.unwrap_or_else(chrono::Local::now)
                + chrono::Duration::nanoseconds(
                    (test.frame.saturating_sub(1) as i64) * 1_000_000_000 / 60,
                )
        } else {
            chrono::Local::now()
        };
        self.events(ctx);
        let sleep_escape =
            self.sleep_feedback.is_some() && ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if sleep_escape {
            self.sleep_feedback = None;
            self.sleep_feedback_until = None;
        }
        if self
            .sleep_feedback_until
            .is_some_and(|until| self.started.elapsed().as_secs_f64() >= until)
        {
            self.sleep_feedback = None;
            self.sleep_feedback_until = None;
        }
        if self.volume_edit.timed_out(Instant::now()) {
            self.volume_error = "The app didn't confirm the volume change.".into();
        }
        self.preview_events(ctx);
        let shortcut_escape = self.shortcut_input(ctx);
        let mut dt = self.last_frame.elapsed().as_secs_f32().clamp(0.001, 0.06);
        self.last_frame = Instant::now();
        if self.motion.width.velocity.abs() < 0.1 && self.motion.reveal.velocity.abs() < 0.1 {
            dt = dt.min(1.0 / 60.0);
        }
        let scale = ctx.pixels_per_point();
        let (cx, cy) = platform::cursor();
        if self.monitor_refresh.elapsed() > Duration::from_secs(2) {
            self.monitors = monitors::list();
            self.monitor_refresh = Instant::now();
        }
        if self.preview.is_none() {
            let chosen = monitors::choose(
                &self.monitors,
                &self.settings.monitor_id,
                self.settings.follow_cursor,
                [cx, cy],
            );
            let disconnected = !self.monitors.iter().any(|m| m.id == self.active_monitor.id);
            let interacting = self.resize_edit.is_some()
                || self.shortcut_recording.is_some()
                || self.pending_shortcuts.is_some()
                || self.shortcut_registering
                || self.resize_drag.is_some()
                || ctx.input(|i| i.pointer.any_down())
                || (self.settings.follow_cursor && ctx.wants_keyboard_input());
            if chosen != self.active_monitor && (!interacting || disconnected) {
                let ready = if self.settings.follow_cursor && !disconnected {
                    if self
                        .monitor_candidate
                        .as_ref()
                        .is_none_or(|(id, _)| id != &chosen.id)
                    {
                        self.monitor_candidate = Some((chosen.id.clone(), Instant::now()));
                    }
                    self.monitor_candidate
                        .as_ref()
                        .is_some_and(|(_, since)| since.elapsed() > Duration::from_millis(350))
                } else {
                    true
                };
                if ready {
                    if disconnected {
                        if let Some(drag) = self.resize_drag.take() {
                            drag.cancel(&mut self.settings);
                            self.queue_settings_save();
                        }
                        self.resize_edit = None;
                    }
                    self.active_monitor = chosen;
                    self.initialized_position = false;
                    self.instant_transition = true;
                    if self.settings.follow_cursor {
                        self.island.reveal();
                    } else {
                        self.hide.show(self.started.elapsed().as_secs_f64());
                        self.monitor_transition_until = self.started.elapsed().as_secs_f64() + 3.0;
                    }
                    self.monitor_candidate = None;
                }
            } else if chosen == self.active_monitor {
                self.monitor_candidate = None;
            }
        }
        let (screen, _, desired_position) = self.active_monitor.geometry(scale);
        let local = if self.preview.is_some() {
            ctx.input(|i| i.pointer.latest_pos())
                .unwrap_or(pos2(-100.0, -100.0))
        } else {
            pos2(cx / scale - self.position.x, cy / scale - self.position.y)
        };
        let was_resizing = self.resize_drag.is_some();
        if crate::home_board::is_dragging(ctx)
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            crate::home_board::cancel(ctx, &mut self.settings);
            self.queue_settings_save();
        }
        let resize_escape = self.resize_input(ctx, local, screen);
        self.flush_settings_if_ready(ctx);
        let timer_notice_here = self.tab == Tab::Timer && self.status == "Timer finished.";
        let status_space = if self.status.is_empty() || timer_notice_here {
            0.0
        } else {
            20.0
        };
        let home_media = !self.settings.home_layout.spatial()
            && self.settings.home_widgets().contains(&HomeWidget::Media);
        let natural_height = if self.tab == Tab::Media {
            self.home_height()
        } else if self.tab == Tab::Search {
            140.0 + self.results.len().min(7) as f32 * 48.0
        } else if matches!(self.tab, Tab::Images | Tab::Files) {
            let count = if self.tab == Tab::Images {
                self.history.images.len()
            } else {
                self.history.shelf.len()
            };
            let columns = ((self.settings.panel_width as f32 - 28.0 + 8.0) / 92.0)
                .floor()
                .max(1.0) as usize;
            let rows = count.div_ceil(columns).clamp(1, 3);
            150.0
                + rows as f32 * if self.tab == Tab::Images { 88.0 } else { 107.0 }
                + if self.confirm_clear.is_some() {
                    34.0
                } else {
                    0.0
                }
        } else if self.tab == Tab::Settings && self.settings_section == SettingsSection::Home {
            606.0
        } else if self.tab == Tab::Settings && self.settings_section == SettingsSection::Layout {
            560.0
        } else if self.tab == Tab::Settings && self.settings_section == SettingsSection::History {
            520.0
        } else if self.tab == Tab::Settings && self.settings_section == SettingsSection::Clock {
            640.0
        } else if self.tab == Tab::Settings && self.settings_section == SettingsSection::System {
            600.0
        } else if self.tab == Tab::Settings && self.settings_section == SettingsSection::About {
            if self.updates.import_candidate.is_some() {
                460.0
            } else {
                610.0
            }
        } else {
            if self.tab == Tab::Ai {
                crate::ai_view::height(ctx, &self.settings.ai, self.ai.page)
            } else if self.tab == Tab::Timer {
                self.timer_page.height() + 88.0
            } else {
                panel_height(self.tab)
            }
        } + status_space;
        let layout = NotchLayout::with_compact(
            &self.settings,
            natural_height,
            screen,
            self.compact_needed(ctx),
        );
        let canvas = vec2(layout.viewport[0], layout.viewport[1]);
        let desired_position = pos2(desired_position[0], desired_position[1]);
        let layout_changed = canvas != self.canvas
            || !self.initialized_position
            || self.position.distance(desired_position) > 0.25;
        let center = canvas.x * 0.5;
        let footer_space = if self.tab == Tab::Media && home_media {
            36.0
        } else {
            0.0
        };
        self.body_height = (layout.expanded[1] - 74.0 - status_space - footer_space).max(24.0);
        if layout_changed {
            self.viewport_updates += 1;
            self.canvas = canvas;
            self.position = desired_position;
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(canvas));
            if self.preview.is_none() {
                ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(self.position));
            }
            self.initialized_position = true;
        }
        let now = self.started.elapsed().as_secs_f64();
        self.island.click_to_expand = self.settings.click_to_expand;
        let local = if self.preview.is_some() {
            ctx.input(|i| i.pointer.latest_pos())
                .unwrap_or(pos2(-100.0, -100.0))
        } else {
            pos2(cx / scale - self.position.x, cy / scale - self.position.y)
        };
        let hovered = self.rect.contains(local) && self.hide.state == Visibility::Visible;
        let reveal = (local.x - center).abs() <= layout.reveal[0] * 0.5
            && (0.0..=layout.reveal[1]).contains(&local.y);
        let resizing = self.resize_edit.is_some() || self.resize_drag.is_some();
        if self
            .popups
            .current(now)
            .is_some_and(|notice| notice.kind == PopupKind::Track && !self.settings.popup_tracks)
        {
            self.popups.dismiss();
        }
        let mut popup_active = self.settings.activity_popups
            && self.sleep_feedback.is_none()
            && !self.island.expanded
            && !resizing
            && now >= self.capture_quiet_until
            && !(self.preview.is_none()
                && self.settings.hide_fullscreen
                && platform::other_app_fullscreen(self.active_monitor.bounds))
            && self.popups.current(now).is_some();
        if popup_active {
            self.popup_display = self.popups.current(now).cloned();
            if let Some(remaining) = self.popups.remaining(now) {
                ctx.request_repaint_after(Duration::from_secs_f64(remaining));
            }
            if self.hide.state == Visibility::AutoHidden {
                self.hide.notify(now);
            }
        }
        if self.settings.reduce_motion {
            self.popup_blend.snap(if popup_active { 1.0 } else { 0.0 });
        } else {
            self.popup_blend
                .advance(if popup_active { 1.0 } else { 0.0 }, dt, 40.0);
        }
        if self
            .popup_blend
            .active(if popup_active { 1.0 } else { 0.0 })
        {
            ctx.request_repaint();
        }
        if self.popup_blend.value < 0.001 && !popup_active {
            self.popup_display = None;
        }
        let busy = resizing
            || egui::Popup::is_any_open(ctx)
            || self.waveform.loading
            || ai_interaction_busy(ctx, matches!(self.tab,Tab::Ai|Tab::Notes|Tab::Calendar|Tab::Transfers), self.tab==Tab::Ai&&self.ai.busy())
            || self.sleep.pending()
            || self.sleep_feedback.is_some()
            || self.startup_pending
            || self.shortcut_recording.is_some()
            || self.pending_shortcuts.is_some()
            || self.shortcut_registering
            || now < self.monitor_transition_until
            || popup_active
            || ctx.input(|i| {
                i.pointer.any_down()
                    || i.events.iter().any(|e| {
                        matches!(
                            e,
                            egui::Event::Text(_) | egui::Event::Key { .. } | egui::Event::Paste(_)
                        )
                    })
                    || !i.raw.hovered_files.is_empty()
            });
        let was_visible = self.hide.state == Visibility::Visible;
        if self.preview.is_none() {
            self.hide.update(now, hovered, reveal, &self.settings, busy);
        }
        if self.preview.is_none()
            && self.settings.hide_fullscreen
            && self.sleep_feedback.is_none()
            && !resizing
            && self.hide.can_hide_fullscreen(now)
            && !hovered
            && !reveal
            && platform::other_app_fullscreen(self.active_monitor.bounds)
        {
            self.hide.state = Visibility::AutoHidden;
        }
        if self.preview.is_none() {
            if self.hide.state == Visibility::Visible {
                if !was_visible {
                    self.island.reveal();
                }
                if !resizing && !popup_active {
                    self.island.instant_leave = self.settings.hide_delay == 0;
                    let control_hover = !self.island.expanded
                        && compact_controls_area(
                            self.rect.shrink(12.0),
                            &self.settings,
                            self.awake_on,
                        )
                        .contains(local);
                    self.island.update(now, hovered && !control_hover, busy);
                }
            } else {
                self.island.reveal();
            }
        }
        if !resize_escape
            && !shortcut_escape
            && !sleep_escape
            && !(self.tab==Tab::Ai && !self.ai.tools.compare.open &&
                ((self.ai.tools.find.open&&(self.ai.page==crate::ai::Page::Chat||(self.ai.page==crate::ai::Page::Archives&&self.ai.archive_view.is_some())))||
                 (self.ai.page==crate::ai::Page::Chat&&self.ai.local_view.is_none()&&self.ai.archive_view.is_none()&&self.ai.tools.edit.as_ref().is_some_and(|e|e.provider==self.settings.ai.provider))))
            && !(self.tab==Tab::Notes&&ctx.data(|d|d.get_temp::<bool>(egui::Id::new("notes-search-focused")).unwrap_or(false)))
            && ctx.input(|i| i.key_pressed(egui::Key::Escape))
        {
            self.popups.dismiss();
            popup_active = false;
            self.popup_blend.snap(0.0);
            self.popup_display = None;
            self.island.collapse();
            self.instant_transition = true;
        }
        let dropped = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect::<Vec<_>>()
        });
        if !dropped.is_empty() {
            self.send(Command::AddFiles(dropped));
            self.tab = Tab::Files;
            self.island.open(now);
            self.hide.show(now);
        }
        let visible = self.hide.state == Visibility::Visible;
        let frame_expanded = self.island.expanded;
        if visible {
            self.hide_immediately = false;
        }
        let expanded_height = layout.expanded[1];
        let popup_width = 320.0_f32.max(layout.compact[0]).min(layout.expanded[0]);
        let target_height = if self.island.expanded {
            expanded_height
        } else if popup_active {
            78.0
        } else {
            layout.compact[1]
        };
        let instant = self.settings.reduce_motion
            || self.instant_transition
            || self.hide_immediately
            || resizing
            || was_resizing
            || layout_changed;
        let active = if self.preview.is_some() && self.preview_stage >= 7 {
            false
        } else {
            self.motion.step(
                if self.island.expanded {
                    layout.expanded[0]
                } else if popup_active {
                    popup_width
                } else {
                    layout.compact[0]
                },
                target_height,
                visible,
                self.island.expanded,
                dt,
                instant,
            )
        };
        self.instant_transition = false;
        ctx.data_mut(|d| {
            d.insert_temp(egui::Id::new("reduce-motion"), self.settings.reduce_motion)
        });
        if !visible && !self.passthrough {
            ctx.send_viewport_cmd(egui::ViewportCommand::MousePassthrough(true));
            self.passthrough = true;
        }
        if !visible && self.motion.reveal.value <= 0.001 {
            self.rect = Rect::NOTHING;
            ctx.request_repaint_after(Duration::from_millis(85));
            return;
        }
        let shown = self.motion.reveal.value.clamp(0.0, 1.0);
        let y = layout.y;
        let transform = crate::render::reveal(shown, scale);
        let shell = Rect::from_center_size(
            pos2(center, y + self.motion.height.value * 0.5),
            vec2(
                self.motion.width.value.max(1.0),
                self.motion.height.value.max(1.0),
            ),
        );
        self.rect = crate::render::rect(transform.mul_rect(shell), scale);
        let radius = if self.settings.floating {
            CornerRadius::same(23)
        } else {
            CornerRadius {
                nw: 0,
                ne: 0,
                sw: 23,
                se: 23,
            }
        };
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Background,
            egui::Id::new("notch-material"),
        ));
        for n in (1..=4).rev() {
            let spread = n as f32 * 1.4;
            painter.rect_filled(
                self.rect
                    .expand(spread)
                    .translate(vec2(0.0, 1.5 + n as f32)),
                23,
                Color32::from_black_alpha((6.0 * shown) as u8),
            );
        }
        painter.rect_filled(
            self.rect,
            radius,
            Color32::from_rgba_unmultiplied(5, 5, 6, (255.0 * shown) as u8),
        );
        painter.rect_stroke(
            self.rect.shrink(0.5 / scale),
            radius,
            Stroke::new(1.0 / scale, Color32::from_white_alpha((24.0 * shown) as u8)),
            StrokeKind::Inside,
        );
        if !self.settings.floating {
            // Attached material meets the display edge without a horizontal seam.
            painter.rect_filled(
                Rect::from_min_size(self.rect.min, vec2(self.rect.width(), 1.0)),
                0,
                Color32::from_rgba_unmultiplied(5, 5, 6, (255.0 * shown) as u8),
            );
        }
        let clip = transform.inverse().mul_rect(self.rect.shrink(1.0));
        let (compact_opacity, expanded_opacity) = self.motion.content_opacities();
        if self.island.expanded || self.motion.expansion.value > 0.01 {
            let id = egui::Id::new("notch-expanded");
            let layer = egui::LayerId::new(egui::Order::Foreground, id);
            // Text is laid out and rasterized at native monitor DPI. Resize
            // reflows content; the shell morph clips it without scaling glyphs.
            let content_transform = transform;
            ctx.set_transform_layer(layer, content_transform);
            egui::Area::new(id)
                .fade_in(false)
                .order(egui::Order::Foreground)
                .fixed_pos(pos2(
                    crate::render::snap(center - layout.expanded[0] * 0.5, scale),
                    crate::render::snap(y, scale),
                ))
                .constrain(false)
                .interactable(
                    self.island.expanded
                        && visible
                        && self.resize_drag.is_none()
                        && self.motion.expansion.value >= 0.95,
                )
                .show(ctx, |ui| {
                    ui.set_clip_rect(content_transform.inverse().mul_rect(self.rect.shrink(1.0)));
                    ui.set_opacity(shown * expanded_opacity);
                    egui::Frame::new().inner_margin(14).show(ui, |ui| {
                        ui.set_width((layout.expanded[0] - 28.0).max(1.0));
                        ui.set_min_height(expanded_height - 28.0);
                        let content_top = ui.cursor().min.y;
                        self.topbar(ui);
                        self.last_tab = self.tab;
                        self.tab_opacity.snap(1.0);
                        ui.scope(|ui| {
                            ui.multiply_opacity(self.tab_opacity.value.clamp(0.0, 1.0));
                            if matches!(self.tab,Tab::Ai|Tab::Notes|Tab::Calendar|Tab::Transfers) {
                                // The AI workspace owns its transcript scrolling. Giving it
                                // a finite pane prevents nested scroll areas shrinking the chat.
                                let height = (expanded_height
                                    - 28.0
                                    - status_space
                                    - (ui.cursor().min.y - content_top))
                                    .max(1.0);
                                let rect = Rect::from_min_size(
                                    ui.cursor().min,
                                    vec2(ui.available_width(), height),
                                );
                                let mut pane = ui.new_child(
                                    egui::UiBuilder::new().id_salt("ai-pane").max_rect(rect),
                                );
                                pane.set_clip_rect(rect.intersect(ui.clip_rect()));
                                if self.tab==Tab::Calendar {crate::calendar_view::show(&mut pane,&mut self.calendar,self.preview.is_some(),self.settings.clock_24h);ui.advance_cursor_after_rect(rect);return;}
                                if self.tab==Tab::Transfers {if let Some(path)=crate::transfers_view::show(&mut pane,&mut self.transfers,self.preview.is_some()){let _=self.workers.tx.send(Command::AddFiles(vec![path]));}ui.advance_cursor_after_rect(rect);return;}
                                if self.tab==Tab::Notes {self.notes.show(&mut pane,self.preview.is_some());ui.advance_cursor_after_rect(rect);return;}
                                let before =
                                    serde_json::to_string(&self.settings.ai).unwrap_or_default();
                                crate::ai_view::show(
                                    &mut pane,
                                    &mut self.ai,
                                    &mut self.settings.ai,
                                    self.preview.is_some(),
                                );
                                self.settings.ai.normalize();
                                if before
                                    != serde_json::to_string(&self.settings.ai).unwrap_or_default()
                                {
                                    self.queue_settings_save();
                                }
                                ui.advance_cursor_after_rect(rect);
                                return;
                            }
                            egui::ScrollArea::vertical()
                                .scroll_bar_visibility(
                                    egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                                )
                                .id_salt((
                                    "body-scroll",
                                    self.tab as u8,
                                    if self.tab == Tab::Settings {
                                        self.settings_section as u8
                                    } else {
                                        0
                                    },
                                ))
                                .max_height(self.body_height)
                                .auto_shrink([false, false])
                                .show(ui, |ui| match self.tab {
                                    Tab::Media => self.media_ui(ui),
                                    Tab::Clipboard => self.collection_ui(ui, Kind::Text),
                                    Tab::Images => self.collection_ui(ui, Kind::Image),
                                    Tab::Files => self.collection_ui(ui, Kind::File),
                                    Tab::Settings => self.settings_ui(ui),
                                    Tab::Search => self.search_ui(ui),
                                    Tab::Timer => self.timer_ui(ui),
                                    Tab::Ai | Tab::Notes | Tab::Calendar | Tab::Transfers => {}
                                    Tab::All => self.all_tools_ui(ui),
                                });
                            if self.tab == Tab::Media && home_media {
                                let (rule, _) = ui.allocate_exact_size(
                                    vec2(ui.available_width(), 1.0),
                                    Sense::hover(),
                                );
                                ui.painter()
                                    .rect_filled(rule, 0, Color32::from_white_alpha(10));
                                ui.add_space(3.0);
                                self.app_volume_ui(ui);
                            }
                        });
                        if !self.status.is_empty() && !timer_notice_here {
                            ui.add_space(3.0);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&self.status).size(12.0).color(MUTED),
                                )
                                .truncate(),
                            );
                        }
                    });
                });
        }
        if !self.island.expanded || self.motion.expansion.value < 0.99 {
            let id = egui::Id::new("notch-compact");
            let layer = egui::LayerId::new(egui::Order::Foreground, id);
            ctx.set_transform_layer(layer, transform);
            egui::Area::new(id)
                .fade_in(false)
                .order(egui::Order::Foreground)
                .fixed_pos(pos2(center - layout.compact[0] * 0.5, y))
                .constrain(false)
                .interactable(
                    !self.island.expanded
                        && visible
                        && self.resize_edit.is_none()
                        && self.popup_display.is_none(),
                )
                .show(ctx, |ui| {
                    ui.set_clip_rect(clip);
                    ui.set_opacity(
                        shown
                            * compact_opacity
                            * (1.0 - self.popup_blend.value * 2.0).clamp(0.0, 1.0),
                    );
                    egui::Frame::new().inner_margin(12).show(ui, |ui| {
                        let (r, _) = ui.allocate_exact_size(
                            vec2(layout.compact[0] - 24.0, layout.compact[1] - 24.0),
                            Sense::hover(),
                        );
                        let response = ui.interact(
                            r.expand(12.0),
                            ui.id().with("compact-pill"),
                            Sense::click(),
                        );
                        let icon_center = pos2(r.left() + 10.0, r.center().y);
                        if !self.settings.compact_artwork {
                            // The user can keep the compact island entirely text/control based.
                        } else if self.active_timer().end.is_some() {
                            ui.painter().circle_stroke(
                                icon_center,
                                9.0,
                                Stroke::new(1.4_f32, Color32::from_rgb(43, 51, 59)),
                            );
                            let progress = (1.0
                                - self.active_timer().left.as_secs_f32()
                                    / self.active_timer().length.as_secs_f32().max(1.0))
                            .clamp(0.0, 1.0);
                            if progress > 0.001 {
                                let points: Vec<_> = (0..=32)
                                    .map(|i| {
                                        let a = -std::f32::consts::FRAC_PI_2
                                            + progress * std::f32::consts::TAU * i as f32 / 32.0;
                                        icon_center + vec2(a.cos(), a.sin()) * 9.0
                                    })
                                    .collect();
                                ui.painter()
                                    .add(egui::Shape::line(points, Stroke::new(1.4_f32, GREEN)));
                            }
                            draw_icon(
                                ui.painter(),
                                Rect::from_center_size(icon_center, vec2(10.0, 10.0)),
                                Icon::Clock,
                                GREEN,
                            );
                        } else if let Some(transfer)=self.transfers.glance() {
                            ui.painter().circle_stroke(icon_center,9.,Stroke::new(1.4_f32,Color32::from_gray(50)));
                            let progress=transfer.fraction().unwrap_or_else(||(ui.input(|i|i.time) as f32*0.25).fract());
                            let points:Vec<_>=(0..=32).map(|i|{let a=-std::f32::consts::FRAC_PI_2+progress*std::f32::consts::TAU*i as f32/32.;icon_center+vec2(a.cos(),a.sin())*9.}).collect();
                            ui.painter().add(egui::Shape::line(points,Stroke::new(1.4_f32,GREEN)));
                            draw_icon(ui.painter(),Rect::from_center_size(icon_center,vec2(11.,11.)),if transfer.state==crate::transfers::State::Complete{Icon::Check}else{Icon::Transfer},GREEN);
                            ui.ctx().request_repaint_after(Duration::from_millis(if transfer.total.is_some(){100}else{32}));
                        } else if let Some(artwork) = self
                            .artwork
                            .as_ref()
                            .filter(|_| !self.media.title.is_empty())
                        {
                            paint_image(
                                ui,
                                artwork,
                                Rect::from_center_size(icon_center, vec2(20.0, 20.0)),
                                5.0,
                                true,
                            );
                        } else {
                            ui.painter().rect_filled(
                                Rect::from_center_size(icon_center, vec2(20.0, 20.0)),
                                5,
                                SURFACE,
                            );
                            draw_icon(
                                ui.painter(),
                                Rect::from_center_size(icon_center, vec2(11.0, 11.0)),
                                if self.media.title.is_empty() {
                                    Icon::Clock
                                } else if self.media.playing {
                                    Icon::Pause
                                } else {
                                    Icon::Play
                                },
                                if self.media.title.is_empty() {
                                    MUTED
                                } else {
                                    GREEN
                                },
                            );
                        }
                        self.compact_labels(ui, r);
                        if response.clicked()
                            && !compact_controls_area(r, &self.settings, self.awake_on)
                                .contains(response.interact_pointer_pos().unwrap_or(Pos2::ZERO))
                        {
                            if self.active_timer().end.is_none()&&self.transfers.glance().is_some(){self.tab=Tab::Transfers;}
                            self.island.open(now);
                        }
                        response.on_hover_cursor(egui::CursorIcon::PointingHand);
                    });
                });
        }
        if let Some(entry) = self.pending_drag.take() {
            let path = if entry.kind == Kind::Image && crate::store::valid_image_name(&entry.path) {
                self.data_root.join("Images").join(entry.path)
            } else {
                entry.path
            };
            if self.preview.is_none() && path.exists() {
                let context = ctx.clone();
                let result = drag::start_drag(
                    frame,
                    drag::DragItem::Files(vec![path]),
                    drag::Image::Raw(self.drag_icon.clone()),
                    move |_, _| {
                        context.request_repaint();
                    },
                    drag::Options {
                        mode: drag::DragMode::Copy,
                        ..Default::default()
                    },
                );
                if result.is_err() {
                    self.status =
                        "Couldn't start dragging. Use Copy, then paste in the other app.".into();
                }
                ctx.input_mut(|input| input.pointer = Default::default());
            }
        }

        if self.popup_display.is_some()
            && self.popup_blend.value > 0.001
            && (!self.island.expanded || self.motion.expansion.value < 0.99)
        {
            self.popup_ui(ctx, center, y, shown, popup_width);
        }
        self.resize_overlay(ctx, local);
        self.sleep_feedback_ui(ctx);
        let pass = !visible
            || (!ctx.input(|i| i.pointer.any_down())
                && self.resize_drag.is_none()
                && !self.rect.expand(5.0).contains(local)
                && !self.resize_toolbar.contains(local));
        let pass =
            pass && !self.sleep_feedback_rect.contains(local) && !egui::Popup::is_any_open(ctx);
        if pass != self.passthrough && self.preview.is_none() {
            ctx.send_viewport_cmd(egui::ViewportCommand::MousePassthrough(pass));
            self.passthrough = pass;
        }
        if active
            || self.island.awaiting_hover()
            || self.island.expanded != frame_expanded
            || visible != (self.hide.state == Visibility::Visible)
            || self.instant_transition
        {
            ctx.request_repaint();
        } else if self.preview.is_none() {
            ctx.request_repaint_after(if pass {
                Duration::from_millis(85)
            } else {
                Duration::from_millis(500)
            });
        }
    }
}

fn export_motion_gif(
    directory: &std::path::Path,
    max_height: u32,
    steady: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    use image::{
        Delay, Frame, Rgba, RgbaImage,
        codecs::gif::{GifEncoder, Repeat},
    };
    let file = std::fs::File::create(directory.join("motion.gif"))?;
    let mut encoder = GifEncoder::new_with_speed(file, 10);
    encoder.set_repeat(Repeat::Infinite)?;
    for i in 0..72 {
        let source = image::open(directory.join(format!("motion-{i:02}.png")))?.to_rgba8();
        let height = source.height().min(max_height.max(1));
        let crop = image::imageops::crop_imm(&source, 0, 0, source.width(), height).to_image();
        let mut canvas = RgbaImage::from_pixel(source.width(), height, Rgba([18, 18, 20, 255]));
        image::imageops::overlay(&mut canvas, &crop, 0, 0);
        let delay = if steady {
            16
        } else if i == 19 {
            650
        } else if i == 39 {
            300
        } else if i == 55 {
            400
        } else if i == 71 {
            500
        } else {
            30
        };
        encoder.encode_frame(Frame::from_parts(
            canvas,
            0,
            0,
            Delay::from_numer_denom_ms(delay, 1),
        ))?;
    }
    Ok(())
}
fn preview_settings() -> Settings {
    let args: Vec<_> = std::env::args().collect();
    let mut settings = args
        .windows(2)
        .find(|a| a[0] == "--preview-config")
        .and_then(|a| std::fs::read(&a[1]).ok())
        .and_then(|bytes| serde_json::from_slice::<Settings>(&bytes).ok())
        .unwrap_or_default();
    settings.normalize();
    settings
}
fn configure(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    let mut fonts = egui::FontDefinitions::default();
    if let Ok(bytes) = std::fs::read("C:/Windows/Fonts/segoeui.ttf") {
        fonts
            .font_data
            .insert("Segoe UI".into(), egui::FontData::from_owned(bytes).into());
        fonts
            .families
            .get_mut(&egui::FontFamily::Proportional)
            .unwrap()
            .insert(0, "Segoe UI".into());
    }
    let mut bold = fonts.families[&egui::FontFamily::Proportional].clone();
    if let Ok(bytes) = std::fs::read("C:/Windows/Fonts/seguisb.ttf") {
        fonts.font_data.insert(
            "Segoe UI Semibold".into(),
            egui::FontData::from_owned(bytes).into(),
        );
        bold.insert(0, "Segoe UI Semibold".into());
    }
    fonts
        .families
        .insert(egui::FontFamily::Name("semibold".into()), bold);
    let mut timer_font = fonts.families[&egui::FontFamily::Proportional].clone();
    if let Ok(bytes) = std::fs::read("C:/Windows/Fonts/segoeuil.ttf") {
        fonts.font_data.insert(
            "Segoe UI Light".into(),
            egui::FontData::from_owned(bytes).into(),
        );
        timer_font.insert(0, "Segoe UI Light".into());
    }
    fonts
        .families
        .insert(egui::FontFamily::Name("timer".into()), timer_font);
    ctx.set_fonts(fonts);
    let mut style = (*ctx.style()).clone();
    style.visuals = egui::Visuals::dark();
    style.visuals.override_text_color = Some(WHITE);
    style.visuals.weak_text_color = Some(MUTED);
    style.visuals.disabled_alpha = 0.75;
    style.visuals.clip_rect_margin = 1.0;
    style.visuals.panel_fill = Color32::TRANSPARENT;
    style.visuals.widgets.inactive.bg_fill = SURFACE;
    style.visuals.widgets.inactive.weak_bg_fill = SURFACE;
    style.visuals.widgets.inactive.bg_stroke = Stroke::new(0.7_f32, Color32::from_white_alpha(12));
    style.visuals.widgets.hovered.bg_fill = Color32::from_rgb(37, 37, 40);
    // Fixed toolbar slots clip paint at their edges. Keep state feedback inside
    // the hitbox rather than expanding the rounded frame into a neighbour.
    style.visuals.widgets.hovered.expansion = 0.0;
    style.visuals.widgets.active.expansion = 0.0;
    style.visuals.widgets.active.bg_fill = Color32::from_rgb(48, 48, 51);
    style.visuals.selection.bg_fill = Color32::from_rgb(42, 42, 45);
    style.visuals.window_corner_radius = CornerRadius::same(8);
    style.spacing.item_spacing = vec2(8.0, 5.0);
    style.spacing.button_padding = vec2(11.0, 6.0);
    style.spacing.interact_size.y = 26.0;
    style.animation_time = 0.12;
    style
        .text_styles
        .insert(egui::TextStyle::Body, body_font(14.0));
    style
        .text_styles
        .insert(egui::TextStyle::Button, body_font(12.0));
    style
        .text_styles
        .insert(egui::TextStyle::Small, body_font(12.0));
    ctx.set_style_of(egui::Theme::Dark, style);
    ctx.options_mut(|options| {
        options.zoom_with_keyboard = false;
        options.tessellation_options.round_text_to_pixels = true;
    });
}
fn home_widget_height(widget: HomeWidget) -> f32 {
    match widget {
        HomeWidget::Media => 142.0,
        HomeWidget::Quick => 84.0,
        HomeWidget::Clipboard | HomeWidget::Timer => 116.0,
        _ => 84.0,
    }
}
fn body_font(size: f32) -> FontId {
    FontId::proportional(size.max(12.0))
}
fn heading(size: f32) -> FontId {
    FontId::new(size.max(12.0), egui::FontFamily::Name("semibold".into()))
}
fn ai_interaction_busy(ctx: &egui::Context, ai_tab: bool, working: bool) -> bool {
    ai_tab && (working || (ctx.input(|i| i.focused) && ctx.wants_keyboard_input()))
}
#[cfg(test)]
mod ai_focus_tests {
    use super::*;
    #[test]
    fn leaving_the_native_window_releases_the_island_even_when_the_draft_keeps_widget_focus() {
        let ctx = egui::Context::default();
        let mut draft = "Keep this draft".to_owned();
        let mut island = Island::new();
        island.open(0.0);
        for focused in [true, false] {
            let _ = ctx.run(
                egui::RawInput {
                    focused,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        ui.text_edit_singleline(&mut draft).request_focus();
                    });
                },
            );
            assert!(ctx.wants_keyboard_input());
            let busy = ai_interaction_busy(&ctx, true, false);
            assert_eq!(busy, focused);
            island.update(1.0, false, busy);
            island.update(1.7, false, busy);
            assert_eq!(island.expanded, focused);
        }
        assert_eq!(draft, "Keep this draft");
        assert!(ai_interaction_busy(&ctx, true, true));
        assert!(!ai_interaction_busy(&ctx, false, true));
    }
}
fn panel_height(tab: Tab) -> f32 {
    match tab {
        Tab::Media => 246.0,
        Tab::Clipboard => 330.0,
        Tab::Images | Tab::Files => 286.0,
        Tab::Settings => 450.0,
        Tab::Search => 326.0,
        Tab::Timer => 464.0,
        Tab::Ai => 640.0,
        Tab::Notes => 580.0,
        Tab::Calendar => 640.0,
        Tab::Transfers => 510.0,
        Tab::All => 620.0,
    }
}
fn motion_time(ui: &egui::Ui, time: f32) -> f32 {
    if ui.ctx().data(|d| {
        d.get_temp::<bool>(egui::Id::new("reduce-motion"))
            .unwrap_or(false)
    }) {
        0.0
    } else {
        time
    }
}
fn divider(ui: &mut egui::Ui) {
    ui.add_space(9.0);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter()
        .rect_filled(r, 0, Color32::from_white_alpha(12));
    ui.add_space(8.0);
}
fn switch_row(ui: &mut egui::Ui, label: &str, description: Option<&str>, value: &mut bool) {
    let height = if description.is_some() { 46.0 } else { 35.0 };
    let (r, response) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
    if response.clicked() {
        *value = !*value;
    }
    ui.painter().text(
        r.left_top() + vec2(0.0, if description.is_some() { 10.0 } else { 17.5 }),
        Align2::LEFT_CENTER,
        label,
        body_font(12.0),
        WHITE,
    );
    if let Some(text) = description {
        ui.painter().text(
            r.left_top() + vec2(0.0, 29.0),
            Align2::LEFT_CENTER,
            text,
            body_font(9.5),
            MUTED,
        );
    }
    let b = Rect::from_center_size(pos2(r.right() - 20.0, r.top() + 17.5), vec2(35.0, 20.0));
    let t =
        ui.ctx()
            .animate_bool_with_time(response.id.with("switch"), *value, motion_time(ui, 0.15));
    let fill = Color32::from_rgb(52, 53, 60).lerp_to_gamma(GREEN, t);
    ui.painter().rect_filled(b, 10, fill);
    ui.painter().circle_filled(
        pos2(b.left() + 10.0 + 15.0 * t, b.center().y + 0.4),
        7.4,
        Color32::from_black_alpha(30),
    );
    ui.painter().circle_filled(
        pos2(b.left() + 10.0 + 15.0 * t, b.center().y),
        7.2,
        Color32::from_rgb(249, 249, 250),
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand);
}
fn volume_slider(ui: &mut egui::Ui, value: &mut f32, enabled: bool) -> egui::Response {
    let width = (ui.available_width() - 55.0).max(72.0);
    let (r, mut response) = ui.allocate_exact_size(
        vec2(width, 28.0),
        if enabled {
            Sense::click_and_drag()
        } else {
            Sense::hover()
        },
    );
    let before = *value;
    if enabled && (response.clicked() || response.dragged()) {
        if let Some(pointer) = response.interact_pointer_pos() {
            *value = ((pointer.x - r.left()) / r.width()).clamp(0.0, 1.0);
        }
        response.request_focus();
    }
    if enabled && response.has_focus() {
        if ui.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
            *value = (*value - 0.02).max(0.0);
        }
        if ui.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
            *value = (*value + 0.02).min(1.0);
        }
    }
    if *value != before {
        response.mark_changed();
    }
    if enabled {
        crate::polish::focus(ui, &response, 5.0);
    }
    let track = Rect::from_min_size(pos2(r.left(), r.center().y - 1.5), vec2(r.width(), 3.0));
    let x = r.left() + r.width() * *value;
    let color = if enabled {
        WHITE
    } else {
        MUTED.gamma_multiply(0.35)
    };
    ui.painter()
        .rect_filled(track, 2, Color32::from_rgb(48, 49, 56));
    if enabled {
        ui.painter().rect_filled(
            Rect::from_min_max(track.min, pos2(x, track.bottom())),
            2,
            color,
        );
    }
    let hovered = ui.ctx().animate_bool_with_time(
        response.id.with("volume-hover"),
        enabled && response.hovered(),
        motion_time(ui, 0.1),
    );
    if enabled {
        ui.painter()
            .circle_filled(pos2(x, r.center().y), 3.5 + hovered, color);
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}
#[cfg(test)]
mod volume_input_tests {
    use super::*;
    #[test]
    fn disabling_a_focused_volume_slider_blocks_pointer_and_arrow_input() {
        let ctx = egui::Context::default();
        let mut value = 0.26;
        let mut rect = Rect::NOTHING;
        let input = |events| egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(700.0, 120.0))),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input(vec![]), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                rect = volume_slider(ui, &mut value, true).rect;
            });
        });
        let at = rect.center();
        let click = |at, pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let _ = ctx.run(
            input(vec![
                egui::Event::PointerMoved(at),
                click(at, true),
                click(at, false),
            ]),
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let _ = volume_slider(ui, &mut value, true);
                });
            },
        );
        assert!((value - 0.5).abs() < 0.02);
        let confirmed = value;
        let at = pos2(rect.right() - 3.0, rect.center().y);
        let mut changed = false;
        let _ = ctx.run(
            input(vec![
                egui::Event::PointerMoved(at),
                click(at, true),
                click(at, false),
                egui::Event::Key {
                    key: egui::Key::ArrowRight,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Default::default(),
                },
            ]),
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    changed = volume_slider(ui, &mut value, false).changed();
                });
            },
        );
        assert_eq!(value, confirmed);
        assert!(!changed);
    }
}
fn size_slider(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut u32,
    range: std::ops::RangeInclusive<u32>,
    enabled: bool,
) {
    let mut numeric = *value as f32;
    setting_slider(
        ui,
        label,
        &mut numeric,
        *range.start() as f32..=*range.end() as f32,
        " px",
        enabled,
    );
    *value = numeric.round() as u32;
}
fn setting_slider(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    suffix: &str,
    enabled: bool,
) {
    let (r, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), 48.0), Sense::click_and_drag());
    let c = if enabled {
        MUTED
    } else {
        MUTED.gamma_multiply(0.72)
    };
    ui.painter().text(
        r.left_top() + vec2(0.0, 8.0),
        Align2::LEFT_CENTER,
        label,
        body_font(10.5),
        c,
    );
    ui.painter().text(
        r.right_top() + vec2(0.0, 8.0),
        Align2::RIGHT_CENTER,
        format!("{}{suffix}", value.round() as u64),
        heading(10.5),
        c,
    );
    let track = Rect::from_min_size(r.left_top() + vec2(1.0, 30.0), vec2(r.width() - 2.0, 3.0));
    let min = *range.start();
    let max = *range.end();
    if enabled && (response.clicked() || response.dragged()) {
        if let Some(p) = response.interact_pointer_pos() {
            *value = (min + (max - min) * ((p.x - track.left()) / track.width()).clamp(0.0, 1.0))
                .round();
        }
    }
    if response.has_focus() && enabled {
        if ui.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
            *value = (*value + 1.0).min(max);
        }
        if ui.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
            *value = (*value - 1.0).max(min);
        }
    }
    ui.painter()
        .rect_filled(track, 2, Color32::from_rgb(45, 46, 53));
    let x = track.left() + track.width() * ((*value - min) / (max - min)).clamp(0.0, 1.0);
    ui.painter()
        .rect_filled(Rect::from_min_max(track.min, pos2(x, track.bottom())), 2, c);
    let hover = ui.ctx().animate_bool_with_time(
        response.id.with("knob"),
        response.hovered(),
        motion_time(ui, 0.1),
    );
    ui.painter()
        .circle_filled(pos2(x, track.center().y), 4.5 + hover, c);
}
fn paint_image(ui: &egui::Ui, texture: &TextureHandle, rect: Rect, radius: f32, crop: bool) {
    let size = texture.size_vec2();
    let mut uv = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
    let mut destination = rect;
    if crop {
        let aspect = size.x / size.y;
        let target = rect.width() / rect.height();
        if aspect > target {
            let w = target / aspect;
            uv.min.x = (1.0 - w) * 0.5;
            uv.max.x = uv.min.x + w;
        } else {
            let h = aspect / target;
            uv.min.y = (1.0 - h) * 0.5;
            uv.max.y = uv.min.y + h;
        }
    } else {
        let factor = (rect.width() / size.x).min(rect.height() / size.y);
        destination = Rect::from_center_size(rect.center(), size * factor);
    }
    egui::Image::new((texture.id(), destination.size()))
        .uv(uv)
        .corner_radius(radius)
        .paint_at(ui, destination);
}
fn play_button(ui: &mut egui::Ui, playing: bool, enabled: bool) -> bool {
    let (r, response) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::click());
    let hover = ui.ctx().animate_bool_with_time(
        response.id.with("hover"),
        response.hovered() && enabled,
        motion_time(ui, 0.12),
    );
    let down = if response.is_pointer_button_down_on() {
        0.94
    } else {
        1.0 + 0.035 * hover
    };
    let radius = 15.0 * down;
    ui.painter().circle_filled(
        r.center() + vec2(0.0, 1.0),
        radius,
        Color32::from_black_alpha(45),
    );
    ui.painter().circle_filled(
        r.center(),
        radius,
        if enabled {
            WHITE
        } else {
            Color32::from_rgb(52, 53, 59)
        },
    );
    draw_icon(
        ui.painter(),
        Rect::from_center_size(r.center(), vec2(14.0, 14.0) * down),
        if playing { Icon::Pause } else { Icon::Play },
        if enabled {
            Color32::from_rgb(19, 20, 24)
        } else {
            MUTED
        },
    );
    if enabled {
        crate::polish::focus(ui, &response, 7.0);
    }
    let clicked = response.clicked() && enabled;
    response.on_hover_text("Play / pause");
    clicked
}

fn texture(ctx: &egui::Context, name: String, pixels: Pixels) -> TextureHandle {
    ctx.load_texture(
        name,
        egui::ColorImage::from_rgba_unmultiplied(pixels.size, &pixels.rgba),
        egui::TextureOptions::LINEAR,
    )
}
fn small_button(ui: &mut egui::Ui, label: &str, enabled: bool) -> bool {
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), body_font(10.5), WHITE);
    let (r, response) = ui.allocate_exact_size(
        vec2(galley.size().x + 21.0, 26.0),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let hover = ui.ctx().animate_bool_with_time(
        response.id.with("hover"),
        enabled && response.hovered(),
        motion_time(ui, 0.10),
    );
    let down = enabled && response.is_pointer_button_down_on();
    let rect = if down { r.shrink(0.8) } else { r };
    ui.painter().rect_filled(
        rect,
        8,
        if down {
            Color32::from_rgb(43, 43, 46)
        } else {
            SURFACE.lerp_to_gamma(Color32::from_rgb(35, 35, 38), hover)
        }
        .gamma_multiply(if enabled { 1.0 } else { 0.48 }),
    );
    ui.painter().rect_stroke(
        rect,
        8,
        Stroke::new(
            0.7_f32,
            Color32::from_white_alpha(if enabled { 13 } else { 5 }),
        ),
        StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        body_font(10.5),
        if enabled {
            WHITE
        } else {
            MUTED.gamma_multiply(0.72)
        },
    );
    if enabled {
        crate::polish::focus(ui, &response, 7.0);
    }
    let clicked = response.clicked() && enabled;
    response.on_hover_cursor(if enabled {
        egui::CursorIcon::PointingHand
    } else {
        egui::CursorIcon::Default
    });
    clicked
}
fn utility_button(
    ui: &mut egui::Ui,
    rect: Rect,
    icon: Icon,
    selected: bool,
    enabled: bool,
    tooltip: &str,
) -> bool {
    let response = ui.interact(
        rect,
        ui.id().with(tooltip),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let hover = ui.ctx().animate_bool_with_time(
        response.id.with("hover"),
        enabled && response.hovered(),
        motion_time(ui, 0.12),
    );
    if selected || hover > 0.001 {
        ui.painter().rect_filled(
            rect.shrink(1.0),
            7,
            Color32::from_white_alpha(if selected { 19 } else { (hover * 13.0) as u8 }),
        );
    }
    let size = if enabled && response.is_pointer_button_down_on() {
        13.5
    } else {
        14.5
    };
    draw_icon(
        ui.painter(),
        Rect::from_center_size(rect.center(), vec2(size, size)),
        icon,
        if !enabled {
            MUTED.gamma_multiply(0.65)
        } else if selected {
            WHITE
        } else {
            MUTED.lerp_to_gamma(WHITE, hover)
        },
    );
    if enabled {
        crate::polish::focus(ui, &response, 7.0);
    }
    let clicked = response.clicked() && enabled;
    response
        .on_hover_cursor(if enabled {
            egui::CursorIcon::PointingHand
        } else {
            egui::CursorIcon::Default
        })
        .on_hover_text(tooltip);
    clicked
}
fn paint_single_line(ui: &egui::Ui, rect: Rect, text: &str, font: FontId, color: Color32) {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), font, color);
    job.wrap.max_width = rect.width().max(1.0);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(
        pos2(rect.left(), rect.center().y - galley.size().y * 0.5),
        galley,
        color,
    );
}
fn icon_button(
    ui: &mut egui::Ui,
    icon: Icon,
    selected: bool,
    enabled: bool,
    tooltip: &str,
) -> bool {
    let (r, response) = ui.allocate_exact_size(
        vec2(26.0, 26.0),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let hover = ui.ctx().animate_bool_with_time(
        response.id.with("hover"),
        enabled && response.hovered(),
        motion_time(ui, 0.12),
    );
    if selected || hover > 0.001 {
        ui.painter().rect_filled(
            r,
            8,
            Color32::from_white_alpha(if selected { 18 } else { (14.0 * hover) as u8 }),
        );
    }
    let size = if response.is_pointer_button_down_on() && enabled {
        13.4
    } else {
        14.5 + 0.6 * hover
    };
    draw_icon(
        ui.painter(),
        Rect::from_center_size(r.center(), vec2(size, size)),
        icon,
        if !enabled {
            Color32::from_rgb(61, 62, 69)
        } else if selected {
            WHITE
        } else {
            MUTED.lerp_to_gamma(WHITE, hover)
        },
    );
    if enabled {
        crate::polish::focus(ui, &response, 7.0);
    }
    let clicked = response.clicked() && enabled;
    response.on_hover_text(tooltip);
    clicked
}

fn draw_icon(p: &egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    let point = |x: f32, y: f32| {
        pos2(
            rect.left() + x / 24.0 * rect.width(),
            rect.top() + y / 24.0 * rect.height(),
        )
    };
    let stroke = Stroke::new(1.4_f32, color);
    let line = |a: (f32, f32), b: (f32, f32)| {
        p.line_segment([point(a.0, a.1), point(b.0, b.1)], stroke);
    };
    match icon {
        Icon::Grid => {
            for x in [5.0, 15.0] {
                for y in [5.0, 15.0] {
                    p.rect_stroke(
                        Rect::from_min_max(point(x, y), point(x + 5.0, y + 5.0)),
                        1,
                        stroke,
                        StrokeKind::Inside,
                    );
                }
            }
        }
        Icon::Chat => {
            p.rect_stroke(
                Rect::from_min_max(point(3.0, 4.0), point(21.0, 18.0)),
                4,
                stroke,
                StrokeKind::Inside,
            );
            line((7.0, 18.0), (6.0, 22.0));
            line((6.0, 22.0), (12.0, 18.0));
            line((7.0, 9.0), (17.0, 9.0));
            line((7.0, 13.0), (14.0, 13.0));
        }
        Icon::Pin => {
            line((8., 3.), (16., 3.));
            line((9., 3.), (9., 9.));
            line((15., 3.), (15., 9.));
            line((9., 9.), (6., 14.));
            line((6., 14.), (18., 14.));
            line((18., 14.), (15., 9.));
            line((12., 14.), (12., 22.));
        }
        Icon::Bolt => {
            line((13., 2.), (5., 14.));
            line((5., 14.), (11., 14.));
            line((11., 14.), (10., 22.));
            line((10., 22.), (19., 9.));
            line((19., 9.), (13., 9.));
            line((13., 9.), (13., 2.));
        }
        Icon::Lock => {
            p.rect_stroke(
                Rect::from_min_max(point(5., 10.), point(19., 22.)),
                3,
                stroke,
                StrokeKind::Inside,
            );
            p.rect_stroke(
                Rect::from_min_max(point(8., 2.), point(16., 15.)),
                4,
                stroke,
                StrokeKind::Inside,
            );
            line((12., 14.), (12., 18.));
        }
        Icon::Mic => {
            p.rect_stroke(
                Rect::from_min_max(point(8., 2.), point(16., 16.)),
                4,
                stroke,
                StrokeKind::Inside,
            );
            line((5., 11.), (5., 16.));
            line((5., 16.), (8., 20.));
            line((8., 20.), (16., 20.));
            line((16., 20.), (19., 16.));
            line((19., 16.), (19., 11.));
            line((12., 20.), (12., 23.));
        }
        Icon::Home => {
            line((3., 11.), (12., 3.));
            line((12., 3.), (21., 11.));
            line((6., 9.), (6., 21.));
            line((18., 9.), (18., 21.));
            line((6., 21.), (18., 21.));
            line((10., 21.), (10., 14.));
            line((10., 14.), (14., 14.));
            line((14., 14.), (14., 21.));
        }
        Icon::Clipboard => {
            p.rect_stroke(
                Rect::from_min_max(point(5., 5.), point(19., 22.)),
                2,
                stroke,
                StrokeKind::Inside,
            );
            p.rect_filled(Rect::from_min_max(point(8., 2.), point(16., 7.)), 2, color);
            line((8., 12.), (16., 12.));
            line((8., 16.), (14., 16.));
        }
        Icon::Camera => {
            p.rect_stroke(
                Rect::from_min_max(point(2., 7.), point(22., 21.)),
                2,
                stroke,
                StrokeKind::Inside,
            );
            p.circle_stroke(point(12., 14.), rect.width() * 0.17, stroke);
            line((7., 7.), (9., 3.));
            line((9., 3.), (15., 3.));
            line((15., 3.), (17., 7.));
        }
        Icon::Shelf => {
            line((3., 9.), (3., 21.));
            line((3., 21.), (21., 21.));
            line((21., 21.), (21., 9.));
            line((3., 14.), (9., 14.));
            line((9., 14.), (11., 17.));
            line((11., 17.), (14., 17.));
            line((14., 17.), (16., 14.));
            line((16., 14.), (21., 14.));
            line((12., 2.), (12., 11.));
            line((8., 7.), (12., 11.));
            line((12., 11.), (16., 7.));
        }
        Icon::Copy => {
            p.rect_stroke(
                Rect::from_min_max(point(7., 7.), point(21., 21.)),
                2,
                stroke,
                StrokeKind::Inside,
            );
            line((3., 16.), (3., 3.));
            line((3., 3.), (16., 3.));
        }
        Icon::Check => {
            line((4., 12.), (10., 18.));
            line((10., 18.), (21., 5.));
        }
        Icon::Trash => {
            line((4., 6.), (20., 6.));
            line((9., 3.), (15., 3.));
            line((6., 6.), (7., 21.));
            line((7., 21.), (17., 21.));
            line((17., 21.), (18., 6.));
        }
        Icon::Clock => {
            p.circle_stroke(rect.center(), rect.width() * 0.42, stroke);
            line((12., 5.), (12., 12.));
            line((12., 12.), (17., 14.));
        }
        Icon::Calendar => {
            p.rect_stroke(Rect::from_min_max(point(3.,5.),point(22.,22.)),3,stroke,StrokeKind::Inside);
            line((3.,10.),(22.,10.));line((8.,2.),(8.,7.));line((17.,2.),(17.,7.));
            for x in [8.,13.,18.] {p.circle_filled(point(x,15.),rect.width()/24.,color);}
        }
        Icon::Transfer => {
            line((12.,3.),(12.,16.));line((7.,11.),(12.,16.));line((12.,16.),(17.,11.));
            line((4.,17.),(4.,22.));line((4.,22.),(20.,22.));line((20.,22.),(20.,17.));
        }
        Icon::Search => {
            p.circle_stroke(point(10., 10.), rect.width() * 0.3, stroke);
            line((15., 15.), (22., 22.));
        }
        Icon::Coffee => {
            p.rect_stroke(
                Rect::from_min_max(point(3., 8.), point(17., 20.)),
                3,
                stroke,
                StrokeKind::Inside,
            );
            line((17., 10.), (21., 10.));
            line((21., 10.), (21., 16.));
            line((21., 16.), (17., 16.));
            line((2., 22.), (19., 22.));
            line((6., 2.), (6., 5.));
            line((11., 1.), (11., 5.));
            line((16., 2.), (16., 5.));
        }
        Icon::Moon => {
            let mut points: Vec<_> = (0..=32)
                .map(|i| {
                    let a = 0.055 + (4.657 - 0.055) * i as f32 / 32.0;
                    point(12.0 + 9.0 * a.cos(), 12.0 + 9.0 * a.sin())
                })
                .collect();
            points.extend((0..=24).map(|i| {
                let a = 3.485 + (1.228 - 3.485) * i as f32 / 24.0;
                point(18.5 + 7.433 * a.cos(), 5.5 + 7.433 * a.sin())
            }));
            points.push(points[0]);
            p.add(egui::Shape::line(points, stroke));
        }
        Icon::Settings => {
            p.circle_stroke(rect.center(), rect.width() * 0.29, stroke);
            p.circle_stroke(rect.center(), rect.width() * 0.1, stroke);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::TAU / 8.;
                let d = vec2(a.cos(), a.sin());
                p.line_segment(
                    [
                        rect.center() + d * rect.width() * 0.31,
                        rect.center() + d * rect.width() * 0.45,
                    ],
                    stroke,
                );
            }
        }
        Icon::ChevronRight => {
            line((8., 5.), (15., 12.));
            line((15., 12.), (8., 19.));
        }
        Icon::Collapse => {
            line((5., 15.), (12., 8.));
            line((12., 8.), (19., 15.));
        }
        Icon::Play => {
            p.add(egui::Shape::convex_polygon(
                vec![point(7., 4.), point(21., 12.), point(7., 20.)],
                color,
                Stroke::NONE,
            ));
        }
        Icon::Pause => {
            p.rect_filled(Rect::from_min_max(point(6., 4.), point(10., 20.)), 1, color);
            p.rect_filled(
                Rect::from_min_max(point(15., 4.), point(19., 20.)),
                1,
                color,
            );
        }
        Icon::Next => {
            p.add(egui::Shape::convex_polygon(
                vec![point(4., 5.), point(17., 12.), point(4., 19.)],
                color,
                Stroke::NONE,
            ));
            line((20., 4.), (20., 20.));
        }
        Icon::Previous => {
            p.add(egui::Shape::convex_polygon(
                vec![point(20., 5.), point(7., 12.), point(20., 19.)],
                color,
                Stroke::NONE,
            ));
            line((4., 4.), (4., 20.));
        }
        Icon::Volume | Icon::Muted => {
            line((3., 9.), (8., 9.));
            line((8., 9.), (14., 4.));
            line((14., 4.), (14., 20.));
            line((14., 20.), (8., 15.));
            line((8., 15.), (3., 15.));
            line((3., 15.), (3., 9.));
            if matches!(icon, Icon::Muted) {
                line((18., 9.), (23., 15.));
                line((23., 9.), (18., 15.));
            } else {
                line((18., 8.), (21., 12.));
                line((21., 12.), (18., 16.));
            }
        }
        Icon::File => {
            line((5., 2.), (15., 2.));
            line((15., 2.), (21., 8.));
            line((21., 8.), (21., 22.));
            line((21., 22.), (5., 22.));
            line((5., 22.), (5., 2.));
            line((15., 2.), (15., 8.));
            line((15., 8.), (21., 8.));
        }
    }
}
fn album(ui: &egui::Ui, rect: Rect, art: Option<&TextureHandle>) {
    ui.painter().rect_filled(
        rect.translate(vec2(0.0, 3.0)).expand(1.0),
        14,
        Color32::from_black_alpha(65),
    );
    ui.painter()
        .rect_filled(rect, 13, Color32::from_rgb(23, 23, 26));
    if let Some(art) = art {
        paint_image(ui, art, rect, 13.0, true);
    } else {
        let center = rect.center();
        ui.painter()
            .circle_filled(center, rect.width() * 0.32, Color32::from_rgb(15, 15, 17));
        for factor in [0.19, 0.25, 0.32] {
            ui.painter().circle_stroke(
                center,
                rect.width() * factor,
                Stroke::new(0.7_f32, Color32::from_rgb(66, 69, 80)),
            );
        }
        ui.painter()
            .circle_filled(center, 6.0, GREEN.gamma_multiply(0.8));
        ui.painter()
            .circle_filled(center, 1.8, Color32::from_rgb(30, 34, 36));
    }
    ui.painter().rect_stroke(
        rect,
        13,
        Stroke::new(0.8_f32, Color32::from_white_alpha(24)),
        StrokeKind::Inside,
    );
}

fn clipboard_matches(text: &str, query: &str) -> bool {
    query.is_empty() || text.to_lowercase().contains(query)
}
#[cfg(test)]
mod clipboard_filter_tests {
    use super::*;
    #[test]
    fn matches_the_full_copy_case_insensitively_beyond_the_short_preview() {
        let text = format!("{}\nÖRESUND focus notes", "prefix ".repeat(30));
        assert!(clipboard_matches(&text, "öresund"));
        assert!(clipboard_matches(&text, "focus"));
        assert!(clipboard_matches(&text, ""));
        assert!(!clipboard_matches(&text, "missing"));
    }
}
fn countdown(duration: Duration) -> String {
    crate::timer::display(duration)
}
#[cfg(test)]
mod timer_display_tests {
    use super::*;
    #[test]
    fn countdown_keeps_the_first_and_last_second_visible() {
        assert_eq!(countdown(Duration::from_secs(1500)), "25:00");
        assert_eq!(countdown(Duration::from_millis(1_499_999)), "25:00");
        assert_eq!(countdown(Duration::from_millis(999)), "0:01");
        assert_eq!(countdown(Duration::ZERO), "0:00");
    }
}

fn time(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}
fn shorten(s: &str, n: usize) -> String {
    let mut text: String = s.chars().take(n).collect();
    if s.chars().count() > n {
        text.push('…');
    }
    text
}
fn create_tray(tx: mpsc::Sender<u8>, ctx: egui::Context) -> Option<tray_icon::TrayIcon> {
    use tray_icon::{
        Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent,
        menu::{Menu, MenuEvent, MenuItem},
    };
    let menu = Menu::new();
    let show = MenuItem::new("Show island · Ctrl + Alt + N", true, None);
    let search = MenuItem::new("Search · Ctrl + Alt + Space", true, None);
    let controls = MenuItem::new("Open controls", true, None);
    let quit = MenuItem::new("Quit", true, None);
    menu.append_items(&[&show, &controls, &search, &quit])
        .ok()?;
    let ids = [
        (show.id().clone(), 1),
        (search.id().clone(), 2),
        (controls.id().clone(), 3),
        (quit.id().clone(), 5),
    ];
    let menu_tx = tx.clone();
    let menu_ctx = ctx.clone();
    MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
        if let Some((_, command)) = ids.iter().find(|(id, _)| id == &event.id) {
            let _ = menu_tx.send(*command);
            menu_ctx.request_repaint();
        }
    }));
    TrayIconEvent::set_event_handler(Some(move |event| {
        if matches!(
            event,
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            }
        ) {
            let _ = tx.send(1);
            ctx.request_repaint();
        }
    }));
    let mut pixels = vec![0u8; 32 * 32 * 4];
    for y in 7..24 {
        for x in 3..29 {
            let i = (y * 32 + x) * 4;
            pixels[i..i + 4].copy_from_slice(&[235, 235, 240, 255]);
        }
    }
    let icon = Icon::from_rgba(pixels, 32, 32).ok()?;
    TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_icon(icon)
        .with_tooltip("Notch · Ctrl + Alt + N to show island")
        .with_menu_on_left_click(false)
        .build()
        .ok()
}
