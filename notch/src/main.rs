#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod ai;
mod ai_account_data;
mod ai_all_usage;
mod ai_archive;
mod ai_attachments;
mod ai_chat_ui;
mod ai_compare;
mod ai_find;
mod ai_tools;
mod ai_claude;
mod ai_cli;
mod ai_codex;
mod ai_connections;
mod ai_content;
mod ai_cost;
mod ai_dashboard;
mod ai_discovery;
mod ai_http;
mod ai_import;
mod ai_local;
mod ai_log_usage;
mod ai_markdown;
mod ai_overview;
mod ai_refresh;
mod ai_saved_view;
mod ai_spending;
mod ai_syntax;
mod ai_titles;
mod ai_transcript;
mod ai_usage;
mod ai_view;
mod ai_workspace;
mod app_audio;
mod audio_match;
mod clock;
mod controls;
mod home_board;
#[cfg(test)]
mod home_editor;
mod hotkeys;
mod image_clipboard;
mod island;
mod keep_awake;
mod layout;
mod model;
mod notes;
mod calendar_parse;
mod calendar;
mod calendar_view;
mod transfers;
mod transfers_view;
mod utility_ui;
mod monitors;
mod motion;
mod platform;
mod playback;
mod polish;
mod popups;
mod power;
mod privacy;
mod releases;
mod render;
mod resize;
mod seek;
mod spotify_volume;
mod startup;
mod storage;
mod store;
mod timer;
mod timer_view;
mod ui;
mod volume;
mod waveform;
mod waveform_file;
mod waveform_meter;
mod wheel;
mod worker;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let diagnostic = args.iter().any(|a| {
        a == "--preview-dir"
            || a.ends_with("-self-test")
            || a == "--check-release-folder"
            || a == "--check-release-server"
            || a == "--storage-info"
    });
    if !diagnostic {
        // Required installer hooks run before any window, mutex or capture worker.
        // Cached packages are never applied automatically at launch.
        velopack::VelopackApp::build()
            .set_auto_apply_on_startup(false)
            .on_before_uninstall_fast_callback(|_| {
                let _ = startup::set_enabled(false);
            })
            .run();
    }
    if let Some(parent) = args.windows(2).find(|a| a[0] == "--wait-for-parent") {
        if let Err(error) = storage::wait_for_parent(&parent[1]) {
            startup_message(&error);
            return;
        }
    }
    unsafe {
        let _ = windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(
            windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        );
    }
    if let Some(report) = args
        .windows(2)
        .find(|a| a[0] == "--ai-transcript-self-test")
    {
        let id = args
            .windows(2)
            .find(|a| a[0] == "--chat-id")
            .map(|a| a[1].as_str())
            .unwrap_or("");
        let expected: Vec<_> = args
            .windows(2)
            .filter(|a| a[0] == "--expect-text")
            .map(|a| a[1].as_str())
            .collect();
        let result = ai_local::scan(ai::Provider::Codex)
            .and_then(|chats| {
                chats
                    .into_iter()
                    .find(|c| c.id == id)
                    .ok_or_else(|| "Selected local conversation was not found.".into())
            })
            .and_then(ai_local::load);
        let value = match result {
            Ok(view) => {
                let mut bullets = 0;
                let mut strong = 0;
                for (i, message) in view.messages.iter().enumerate() {
                    if message.role != "assistant" || view.progress[i] {
                        continue;
                    }
                    for block in ai_markdown::parse(&message.content).blocks {
                        if let ai_markdown::Block::Text(p) = block {
                            bullets += usize::from(!p.marker.is_empty());
                            strong += p.spans.iter().filter(|s| s.strong).count();
                        }
                    }
                }
                let matches: Vec<_> = expected
                    .iter()
                    .map(|text| view.messages.iter().any(|m| m.content.contains(text)))
                    .collect();
                serde_json::json!({"version":env!("CARGO_PKG_VERSION"),"passed":!view.messages.is_empty()&&matches.iter().all(|v|*v),"loaded_messages":view.messages.len(),"progress_updates":view.progress.iter().filter(|v|**v).count(),"latest_message_timestamp":view.updated,"expected_text_found":matches,"finished_reply_bullet_items":bullets,"finished_reply_bold_spans":strong,"generation_requested":false,"provider_history_modified":false})
            }
            Err(error) => serde_json::json!({"passed":false,"error":error}),
        };
        let passed = value["passed"] == true;
        let _ = std::fs::write(&report[1], serde_json::to_string_pretty(&value).unwrap());
        std::process::exit(if passed { 0 } else { 1 });
    }
    if let Some(report) = args
        .windows(2)
        .find(|a| a[0] == "--ai-connection-self-test")
    {
        let report_path = std::path::Path::new(&report[1]);
        let root = report_path
            .parent()
            .unwrap_or(std::path::Path::new("."))
            .join("connection-fixture");
        let (tx, rx) = std::sync::mpsc::channel();
        let sink = ai::Sink {
            tx,
            ctx: egui::Context::default(),
            cancel: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        };
        let mut prefs = ai::Preferences::default();
        prefs.history_limit = 100;
        let result = ai_codex::account(&prefs, &root, &sink);
        let mut ready = None;
        let mut live = false;
        let mut limits = 0;
        let mut days = 0;
        let mut models = 0;
        let mut desktop_engine = false;
        let mut cost_records = 0;
        let mut provider_values = 0;
        let mut partial_histories = 0;
        let mut price_range = None;
        let mut cost_available = 0;
        let mut capabilities = 0;
        for event in rx.try_iter() {
            match event {
                ai::Event::Account(a) => {
                    cost_records = a.chats.len();
                    provider_values = a.chats.iter().filter(|c| c.estimated_usd.is_some()).count();
                    partial_histories = a.chats.iter().filter(|c| c.incomplete).count();
                    let summary = ai_cost::Summary::from_chats(&a.chats);
                    price_range = Some((
                        summary.low,
                        summary.high,
                        summary.known_chats,
                        summary.partial_chats,
                    ));
                    cost_available = a
                        .chats
                        .iter()
                        .filter(|c| ai_cost::chat_estimate(c).is_some())
                        .count();
                    ready = a.ready;
                    live = a.source.starts_with("Live");
                    limits = a.limits.len();
                    days = a.days.len();
                    desktop_engine =
                        a.engine.contains("WindowsApps") || a.engine.contains("OpenAI");
                }
                ai::Event::Models(m) => models = m.len(),
                ai::Event::Capabilities(m) => {
                    capabilities = m.iter().filter(|m| !m.efforts.is_empty()).count()
                }
                _ => {}
            }
        }
        let value = serde_json::json!({"cost_records":cost_records,"provider_value_records":provider_values,"partial_histories":partial_histories,"token_value_range":price_range,"priced_chats":cost_available,"effort_models":capabilities,"version":releases::VERSION,"passed":result.is_ok(),"ready":ready,"live_account":live,"limits_returned":limits,"daily_buckets_returned":days,"models_returned":models,"desktop_engine_found":desktop_engine,"generation_requested":false,"reset_consumed":false,"auth_tokens_read_by_notch":false,"error":result.err()});
        let _ = std::fs::write(report_path, serde_json::to_vec_pretty(&value).unwrap());
        return;
    }
    if let Some(report) = args.windows(2).find(|a| a[0] == "--storage-info") {
        let value = serde_json::json!({"version":releases::VERSION,"mode":format!("{:?}",storage::mode()),
            "data_root":storage::resolve(),"data_created":false,"startup_changed":false});
        let _ = std::fs::write(&report[1], serde_json::to_vec_pretty(&value).unwrap());
        return;
    }
    if let Some(report) = args.windows(2).find(|a| a[0] == "--ai-pc-self-test") {
        let path = std::path::Path::new(&report[1]);
        let root = path
            .parent()
            .unwrap_or(std::path::Path::new("."))
            .join("claude-readonly-fixture");
        let (tx, rx) = std::sync::mpsc::channel();
        let sink = ai::Sink {
            tx,
            ctx: egui::Context::default(),
            cancel: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        };
        let mut prefs = ai::Preferences::default();
        prefs.provider = ai::Provider::Claude;
        let result = ai_cli::account(&prefs, &root, &sink);
        let (mut models, mut efforts, mut chats, mut priced, mut ready) = (0, 0, 0, 0, false);
        for e in rx.try_iter() {
            match e {
                ai::Event::Models(m) => models = m.len(),
                ai::Event::Capabilities(m) => {
                    efforts = m.iter().filter(|m| !m.efforts.is_empty()).count()
                }
                ai::Event::Account(a) => {
                    ready = a.ready == Some(true);
                    chats = a.chats.len();
                    priced = a
                        .chats
                        .iter()
                        .filter(|c| ai_cost::chat_estimate(c).is_some())
                        .count();
                }
                _ => {}
            }
        }
        let codex = ai_local::scan(ai::Provider::Codex).unwrap_or_default();
        let codex_count = codex.len();
        let readable_titles = codex
            .iter()
            .filter(|c| !c.title.starts_with("Chat 01"))
            .count();
        let names = ai_local::root(ai::Provider::Codex)
            .map(|p| ai_titles::index(ai::Provider::Codex, &p))
            .unwrap_or_default();
        let native_titles = codex
            .iter()
            .filter(|c| names.get(&c.id) == Some(&c.title))
            .count();
        let value = serde_json::json!({"version":env!("CARGO_PKG_VERSION"),"passed":result.is_ok(),"claude_connected":ready,"claude_models":models,"effort_models":efforts,"claude_local_chats":chats,"claude_priced_chats":priced,"codex_local_chats":codex_count,"readable_codex_titles":readable_titles,"native_title_matches":native_titles,"generation_requested":false,"credentials_read_by_notch":false,"provider_history_modified":false});
        let _ = std::fs::write(path, serde_json::to_vec_pretty(&value).unwrap());
        std::process::exit(if result.is_ok() { 0 } else { 1 });
    }
    let local_feed = args.windows(2).find(|a| a[0] == "--check-release-folder");
    if local_feed.is_some() || args.iter().any(|a| a == "--check-release-server") {
        let result = if let Some(folder) = local_feed {
            releases::check_folder(std::path::Path::new(&folder[1]))
        } else {
            releases::check_online()
        };
        let passed = result.is_ok();
        if let Some(report) = args.windows(2).find(|a| a[0] == "--report") {
            let value = serde_json::json!({"passed":passed,"result":format!("{result:?}"),"packages_downloaded":false,"installed":false});
            let _ = std::fs::write(&report[1], serde_json::to_vec_pretty(&value).unwrap());
        }
        std::process::exit(if passed { 0 } else { 1 });
    }
    if let Some(report) = args.windows(2).find(|a| a[0] == "--keep-awake-self-test") {
        let result = keep_awake::self_test();
        let passed = result.is_ok();
        let value = result.unwrap_or_else(
            |error| serde_json::json!({"passed":false,"error":error,"sleep_invoked":false}),
        );
        let _ = std::fs::write(&report[1], serde_json::to_vec_pretty(&value).unwrap());
        std::process::exit(if passed { 0 } else { 1 });
    }
    if let Some(report) = args
        .windows(2)
        .find(|a| a[0] == "--screen-off-self-test" || a[0] == "--sleep-self-test")
    {
        let result = power::self_test();
        let passed = result.as_ref().is_ok_and(|value| value["passed"] == true);
        let value=result.unwrap_or_else(|error|serde_json::json!({"passed":false,"error":error,"suspend_api_called":false,"pc_suspended":false}));
        let _ = std::fs::write(&report[1], serde_json::to_vec_pretty(&value).unwrap());
        std::process::exit(if passed { 0 } else { 1 });
    }
    if let Some(report) = args.windows(2).find(|a| a[0] == "--volume-self-test") {
        let result = spotify_volume::self_test();
        let passed = result.is_ok();
        let value = result.unwrap_or_else(
            |error| serde_json::json!({"passed":false,"error":error,"real_audio_changed":false}),
        );
        let _ = std::fs::write(&report[1], serde_json::to_vec_pretty(&value).unwrap());
        std::process::exit(if passed { 0 } else { 1 });
    }
    if let Some(report) = args.windows(2).find(|a| a[0] == "--startup-self-test") {
        let result = crate::startup::read();
        let value = match result {
            Ok(state) => serde_json::json!({"readable":true,"state":state,"changed":false}),
            Err(error) => serde_json::json!({"readable":false,"error":error,"changed":false}),
        };
        let _ = std::fs::write(&report[1], serde_json::to_vec_pretty(&value).unwrap());
        return;
    }
    if let Some(report) = args.windows(2).find(|a| a[0] == "--controls-self-test") {
        let _ = std::fs::write(
            &report[1],
            serde_json::to_vec_pretty(&controls::read_only_probe()).unwrap(),
        );
        return;
    }
    if let Some(report) = args.windows(2).find(|a| a[0] == "--monitor-self-test") {
        let displays = monitors::list();
        let valid = !displays.is_empty()
            && displays
                .iter()
                .all(|m| m.size().iter().all(|n| n.is_finite() && *n > 0.0));
        let value = serde_json::json!({"passed":valid,"detected":displays.len(),"displays":displays,"note":"Read-only enumeration; no window was moved and no screenshot was taken."});
        let _ = std::fs::write(&report[1], serde_json::to_vec_pretty(&value).unwrap());
        std::process::exit(if valid { 0 } else { 1 });
    }
    if let Some(report) = args.windows(2).find(|a| a[0] == "--audio-self-test") {
        let result = app_audio::self_test();
        let success = result.is_ok();
        let report_value =
            result.unwrap_or_else(|error| serde_json::json!({"error": error.to_string()}));
        let _ = std::fs::write(
            &report[1],
            serde_json::to_vec_pretty(&report_value).unwrap_or_default(),
        );
        std::process::exit(if success { 0 } else { 1 });
    }
    let preview = args
        .windows(2)
        .find(|a| a[0] == "--preview-dir")
        .map(|a| std::path::PathBuf::from(&a[1]));
    let activation = preview.is_none().then(platform::Activation::new).flatten();
    let _instance = if preview.is_none() {
        use windows::{
            Win32::{Foundation::*, System::Threading::CreateMutexW},
            core::w,
        };
        let instance = unsafe { CreateMutexW(None, false, w!("Local\\NotchRust.Desktop.0.2")) };
        match instance {
            Ok(handle) if unsafe { GetLastError() } != ERROR_ALREADY_EXISTS => Some(handle),
            Ok(handle) => {
                if !activation.as_ref().is_some_and(|a| a.restore()) {
                    unsafe {
                        use windows::Win32::UI::WindowsAndMessaging::*;
                        MessageBoxW(
                            None,
                            w!(
                                "An older Notch is still running. Quit it from its system-tray menu, then open this updated version."
                            ),
                            w!("Open updated Notch"),
                            MB_OK | MB_ICONINFORMATION,
                        );
                    }
                }
                unsafe {
                    let _ = CloseHandle(handle);
                }
                return;
            }
            Err(_) => None,
        }
    } else {
        None
    };
    let root = if let Some(path) = &preview {
        path.join("fixture-data")
    } else {
        match storage::resolve() {
            Ok(root) => root,
            Err(error) => {
                startup_message(&error);
                return;
            }
        }
    };
    if preview.is_none() {
        if let Some(source) = args.windows(2).find(|a| a[0] == "--import-data") {
            if let Err(error) = storage::import(std::path::Path::new(&source[1]), &root) {
                startup_message(&error);
                return;
            }
        }
    }
    let scale = platform::primary_scale();
    let canvas = layout::NotchLayout::viewport([
        platform::primary_width() / scale,
        platform::primary_height() / scale,
    ]);
    let position = if preview.is_some() {
        egui::pos2(-3000.0, -3000.0)
    } else {
        egui::pos2((platform::primary_width() / scale - canvas[0]) / 2.0, 0.0)
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(canvas)
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_resizable(false)
            .with_taskbar(false)
            .with_active(false)
            .with_drag_and_drop(true)
            .with_position(position),
        renderer: eframe::Renderer::Glow,
        vsync: true,
        persist_window: false,
        ..Default::default()
    };
    if let Err(error) = eframe::run_native(
        "Notch Rust",
        options,
        Box::new(move |cc| Ok(Box::new(ui::Notch::new(cc, root, preview)))),
    ) {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(folder) = exe.parent() {
                let _ = std::fs::write(folder.join("notch-startup-error.txt"), error.to_string());
            }
        }
    }
}

fn startup_message(message: &str) {
    use windows::{
        Win32::UI::WindowsAndMessaging::*,
        core::{PCWSTR, w},
    };
    let text: Vec<u16> = message.encode_utf16().chain(Some(0)).collect();
    unsafe {
        MessageBoxW(
            None,
            PCWSTR(text.as_ptr()),
            w!("Notch"),
            MB_OK | MB_ICONINFORMATION,
        );
    }
}
