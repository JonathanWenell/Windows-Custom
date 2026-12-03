use crate::{
    model::*,
    platform,
    store::{self, Store},
};
use clipboard_win::{
    Clipboard, Getter, Setter,
    formats::{self, Format},
};
use std::{
    fs,
    path::PathBuf,
    sync::mpsc::{self, Receiver, Sender},
    thread,
    time::{Duration, Instant},
};

pub enum Command {
    Settings(Settings),
    Flush(Sender<()>),
    Backup,
    AddFiles(Vec<PathBuf>),
    ImportImages(Vec<PathBuf>),
    Remove(Kind, u64),
    Clear(Kind, bool),
    Pin(Kind, u64),
    Copy(Entry),
    Open(Entry),
    Thumbnail(Entry),
    Capture([i32; 4]),
    Snip,
    OpenImages,
    Lock,
    Startup(bool),
    Stop,
}
pub enum Event {
    History(History),
    Backup(Result<PathBuf, String>),
    Picture(u64, Pixels),
    Status(String),
    Copied(Kind, u64),
    ScreenOffFinished(Result<(), String>),
    KeepAwake(Result<bool, String>),
    LockFinished(Result<(), String>),
    Microphone(Option<bool>),
    MicApplied(Result<bool, String>),
    Startup(Result<crate::startup::State, String>),
    Media(Media, Battery, Option<AppAudio>),
    Audio(String, Option<AppAudio>),
    AudioApplied(String, u64, Option<AppAudio>, Result<(), String>),
    Search(Vec<(String, PathBuf)>),
    PlaybackApplied(u64, bool),
    WaveSample(crate::seek::Track, f64, f64, f32),
}
pub enum MediaCommand {
    Refresh,
    Action(&'static str, f64),
    Volume(String, f32, u64),
    Mute(String, u64),
    Microphone(bool),
    Stop,
}
pub enum PowerCommand {
    ScreenOff,
    KeepAwake(bool),
    Stop,
}
pub struct Workers {
    pub tx: Sender<Command>,
    pub media: Sender<MediaCommand>,
    pub playback: Sender<crate::playback::Request>,
    pub power: Sender<PowerCommand>,
    pub search: Sender<String>,
    pub rx: Receiver<Event>,
}

impl Workers {
    pub fn flush_settings(&self, settings: Settings) {
        let (done, completed) = mpsc::channel();
        if self.tx.send(Command::Settings(settings)).is_ok()
            && self.tx.send(Command::Flush(done)).is_ok()
        {
            let _ = completed.recv_timeout(Duration::from_secs(2));
        }
    }
    pub fn spawn(root: PathBuf, ctx: egui::Context) -> (Self, Settings, History, bool) {
        let store = Store::open(root);
        let settings = store.settings.clone();
        let history = store.history.clone();
        let read_only = store.read_only;
        let (tx, rx) = mpsc::channel();
        let (media_tx, media_rx) = mpsc::channel();
        let (playback_tx, playback_rx) = mpsc::channel();
        let (power_tx, power_rx) = mpsc::channel();
        let (events, erx) = mpsc::channel();
        let (search_tx, search_rx) = mpsc::channel();
        let worker_events = events.clone();
        let worker_ctx = ctx.clone();
        let log = store.root.join("screen-off-last-result.json");
        thread::Builder::new()
            .name("notch-power".into())
            .spawn(move || {
                power_loop(
                    power_rx,
                    worker_events,
                    worker_ctx,
                    Some(log),
                    crate::power::Controller::new(crate::power::Native::new()),
                )
            })
            .expect("Couldn't start the power worker");
        let worker_events = events.clone();
        let worker_ctx = ctx.clone();
        thread::spawn(move || storage_loop(store, rx, worker_events, worker_ctx));
        let worker_events = events.clone();
        let worker_ctx = ctx.clone();
        let refresh = media_tx.clone();
        let control_events = events.clone();
        let control_ctx = ctx.clone();
        thread::Builder::new()
            .name("notch-playback".into())
            .spawn(move || {
                let mut player = platform::Player::new();
                let _ = player.source_id();
                crate::playback::run(player, playback_rx, |request, ok| {
                    emit(
                        &control_events,
                        &control_ctx,
                        Event::PlaybackApplied(request.id, ok),
                    );
                    let _ = refresh.send(MediaCommand::Refresh);
                })
            })
            .expect("Couldn’t start playback controls");
        let (wave_tx, wave_rx) = mpsc::channel();
        let wave_events = events.clone();
        let wave_ctx = ctx.clone();
        thread::Builder::new()
            .name("notch-waveform-meter".into())
            .spawn(move || crate::waveform_meter::run(wave_rx, wave_events, wave_ctx))
            .expect("Couldn't start audio metering");
        thread::spawn(move || media_loop(media_rx, worker_events, worker_ctx, wave_tx));
        thread::spawn(move || search_loop(search_rx, events, ctx));
        (
            Self {
                tx,
                media: media_tx,
                playback: playback_tx,
                power: power_tx,
                search: search_tx,
                rx: erx,
            },
            settings,
            history,
            read_only,
        )
    }
}
impl Drop for Workers {
    fn drop(&mut self) {
        let _ = self.tx.send(Command::Stop);
        let _ = self.media.send(MediaCommand::Stop);
        let _ = self.power.send(PowerCommand::Stop);
    }
}

fn emit(tx: &Sender<Event>, ctx: &egui::Context, event: Event) {
    if tx.send(event).is_ok() {
        ctx.request_repaint();
    }
}
fn power_loop(
    rx: Receiver<PowerCommand>,
    tx: Sender<Event>,
    ctx: egui::Context,
    log: Option<PathBuf>,
    mut power: crate::power::Controller<impl crate::power::Backend>,
) {
    loop {
        let command = match rx.recv_timeout(Duration::from_millis(500)) {
            Ok(command) => command,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if let Some(result) = power.poll_unlock() {
                    emit(&tx, &ctx, Event::KeepAwake(result));
                }
                continue;
            }
        };
        match command {
            PowerCommand::Stop => break,
            PowerCommand::KeepAwake(enabled) => {
                emit(&tx, &ctx, Event::KeepAwake(power.set_awake(enabled)));
                continue;
            }
            PowerCommand::ScreenOff => {}
        }
        let requested = chrono::Utc::now().to_rfc3339();
        let started = Instant::now();
        let record = |result: Option<&Result<(), String>>| {
            if let Some(path) = &log {
                let value = serde_json::json!({"action":"lock-and-screen-off","requested_at":requested,"state":if result.is_some(){"returned"}else{"requested"},"request_succeeded":result.map(Result::is_ok),"error":result.and_then(|r|r.as_ref().err()),"elapsed_ms":started.elapsed().as_millis(),"suspend_requested":false,"logoff_requested":false});
                if let Ok(bytes) = serde_json::to_vec_pretty(&value) {
                    let _ = fs::write(path, bytes);
                }
            }
        };
        record(None);
        let result = power.lock_and_dark();
        emit(&tx, &ctx, Event::KeepAwake(Ok(power.awake())));
        record(Some(&result));
        emit(&tx, &ctx, Event::ScreenOffFinished(result));
    }
}
#[cfg(test)]
mod power_dispatch_tests {
    use super::*;
    struct FakePower {
        failed: bool,
    }
    impl crate::power::Backend for FakePower {
        fn mode(&mut self, _: crate::keep_awake::Mode) -> Result<(), String> {
            Ok(())
        }
        fn lock(&mut self) -> Result<(), String> {
            if self.failed {
                Err("Mock refusal".into())
            } else {
                Ok(())
            }
        }
        fn locked(&mut self) -> Result<bool, String> {
            Ok(true)
        }
        fn display_off(&mut self) -> Result<(), String> {
            Ok(())
        }
        fn pause(&mut self, _: u64) {}
    }
    #[test]
    fn worker_acknowledges_lock_errors_and_screen_off_without_real_power_actions() {
        for failed in [false, true] {
            let (send, commands) = mpsc::channel();
            let (events, receive) = mpsc::channel();
            let thread = thread::spawn(move || {
                power_loop(
                    commands,
                    events,
                    egui::Context::default(),
                    None,
                    crate::power::Controller::new(FakePower { failed }),
                )
            });
            send.send(PowerCommand::KeepAwake(true)).unwrap();
            assert!(matches!(
                receive.recv_timeout(Duration::from_secs(2)).unwrap(),
                Event::KeepAwake(Ok(true))
            ));
            send.send(PowerCommand::ScreenOff).unwrap();
            assert!(
                matches!(receive.recv_timeout(Duration::from_secs(2)).unwrap(), Event::KeepAwake(Ok(on)) if on==failed)
            );
            assert!(
                matches!(receive.recv_timeout(Duration::from_secs(2)).unwrap(), Event::ScreenOffFinished(result) if result.is_err()==failed)
            );
            send.send(PowerCommand::Stop).unwrap();
            thread.join().unwrap();
        }
    }
}
fn storage_loop(mut store: Store, rx: Receiver<Command>, tx: Sender<Event>, ctx: egui::Context) {
    fn cleanup(store: &mut Store, tx: &Sender<Event>, ctx: &egui::Context) {
        match store.expire(chrono::Utc::now().timestamp()) {
            Ok(false) => {}
            Ok(true) => emit(tx, ctx, Event::History(store.history.clone())),
            Err(error) => {
                emit(tx, ctx, Event::Status(error));
                emit(tx, ctx, Event::History(store.history.clone()));
            }
        }
    }
    cleanup(&mut store, &tx, &ctx);
    emit(&tx, &ctx, Event::Startup(crate::startup::read()));
    let mut last_cleanup = Instant::now();
    let mut sequence = platform::sequence(); // Ignore whatever was on the clipboard before launch.
    let mut capture_pending: Option<(u32, u8)> = None;
    loop {
        match rx.recv_timeout(Duration::from_millis(350)) {
            Ok(Command::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Ok(command) => {
                let result = match command {
                    Command::Settings(s) => store.save_settings(s),
                    Command::Backup => {
                        emit(
                            &tx,
                            &ctx,
                            Event::Backup(crate::storage::backup(&store.root)),
                        );
                        Ok(())
                    }
                    Command::Startup(enabled) => {
                        emit(
                            &tx,
                            &ctx,
                            Event::Startup(crate::startup::set_enabled(enabled)),
                        );
                        Ok(())
                    }
                    Command::Lock => {
                        emit(&tx, &ctx, Event::LockFinished(crate::power::lock_pc()));
                        Ok(())
                    }
                    Command::Flush(done) => {
                        let _ = done.send(());
                        Ok(())
                    }
                    Command::AddFiles(paths) => store.add_files(paths),
                    Command::ImportImages(paths) => {
                        paths.iter().try_for_each(|p| store.import_picture(p))
                    }
                    Command::Remove(kind, id) => store.remove(kind, id),
                    Command::Clear(kind, include_pinned) => store.clear(kind, include_pinned),
                    Command::Pin(kind, id) => store.pin(kind, id),
                    Command::Copy(entry) => {
                        let result = match entry.kind {
                            Kind::Text => {
                                clipboard_win::set_clipboard(formats::Unicode, &entry.text)
                                    .map_err(|_| "Clipboard is busy.".to_string())
                            }
                            Kind::File => Clipboard::new_attempts(3)
                                .and_then(|_clip| {
                                    clipboard_win::empty()?;
                                    formats::FileList.write_clipboard(&[entry
                                        .path
                                        .to_string_lossy()
                                        .to_string()])
                                })
                                .map_err(|_| "Clipboard is busy.".to_string()),
                            Kind::Image => copy_image(&store, &entry),
                        };
                        sequence = platform::sequence();
                        capture_pending = None;
                        if result.is_ok() {
                            emit(&tx, &ctx, Event::Copied(entry.kind.clone(), entry.id));
                        }
                        result
                    }
                    Command::Open(entry) => {
                        let path = if entry.kind == Kind::Image {
                            store.image_path(&entry)
                        } else {
                            Some(entry.path)
                        };
                        if path.is_some_and(|p| platform::open_path(&p)) {
                            Ok(())
                        } else {
                            Err("That file is no longer available.".into())
                        }
                    }
                    Command::Thumbnail(entry) => {
                        let path = if entry.kind == Kind::Image {
                            store.image_path(&entry)
                        } else {
                            Some(entry.path)
                        };
                        if let Some(path) = path {
                            if fs::metadata(&path).is_ok_and(|m| m.len() <= store::MAX_IMAGE) {
                                if let Ok(bytes) = fs::read(path) {
                                    if let Some(pixels) = store::thumbnail(&bytes) {
                                        emit(&tx, &ctx, Event::Picture(entry.id, pixels));
                                    }
                                }
                            }
                        }
                        continue;
                    }
                    Command::Capture(bounds) => {
                        thread::sleep(Duration::from_millis(180));
                        platform::capture_monitor(bounds).and_then(|bytes| {
                            store.picture(
                                &bytes,
                                &format!(
                                    "Screenshot {}",
                                    chrono::Local::now().format("%d %b %H.%M.%S")
                                ),
                            )
                        })
                    }
                    Command::Snip => {
                        platform::shell(
                            "ms-screenclip://capture/image?rectangle&api-version=1.2&enabledModes=RectangleSnip,WindowSnip,FreeformSnip,FullscreenSnip",
                        );
                        emit(
                            &tx,
                            &ctx,
                            Event::Status(
                                "Select a region. The copied snip will appear in Images.".into(),
                            ),
                        );
                        Ok(())
                    }
                    Command::OpenImages => {
                        platform::open_path(&store.root.join("Images"));
                        Ok(())
                    }
                    Command::Stop => break,
                };
                if let Err(message) = result {
                    emit(&tx, &ctx, Event::Status(message));
                }
                emit(&tx, &ctx, Event::History(store.history.clone()));
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        let current = platform::sequence();
        if last_cleanup.elapsed() > Duration::from_secs(60) {
            cleanup(&mut store, &tx, &ctx);
            last_cleanup = Instant::now();
        }
        if current != sequence {
            sequence = current;
            capture_pending = Some((current, 0));
        }
        if let Some((seq, tries)) = capture_pending {
            if !store.settings.capture_text && !store.settings.capture_images {
                capture_pending = None;
                continue;
            }
            match read_capture(&store.settings) {
                Ok(Some(Capture::Text(text))) => {
                    capture_pending = None;
                    if let Err(e) = store.text(text) {
                        emit(&tx, &ctx, Event::Status(e));
                    }
                    emit(&tx, &ctx, Event::History(store.history.clone()));
                }
                Ok(Some(Capture::Image(bytes))) => {
                    capture_pending = None;
                    let name = format!("Capture {}", chrono::Local::now().format("%d %b %H.%M.%S"));
                    if let Err(e) = store.picture(&bytes, &name) {
                        emit(&tx, &ctx, Event::Status(e));
                    }
                    emit(&tx, &ctx, Event::History(store.history.clone()));
                }
                Ok(None) => capture_pending = None,
                Err(_) if tries < 3 => capture_pending = Some((seq, tries + 1)),
                Err(_) => capture_pending = None,
            }
        }
    }
}
enum Capture {
    Text(String),
    Image(Vec<u8>),
}
fn read_capture(settings: &Settings) -> Result<Option<Capture>, ()> {
    if !settings.excluded_apps.is_empty()
        && !crate::privacy::allowed(&settings.excluded_apps, &crate::privacy::sources())
    {
        return Ok(None);
    }
    let _clipboard = Clipboard::new_attempts(2).map_err(|_| ())?;
    if !settings.excluded_apps.is_empty()
        && !crate::privacy::allowed(&settings.excluded_apps, &crate::privacy::sources())
    {
        return Ok(None);
    }
    if platform::clipboard_excluded() {
        return Ok(None);
    }
    if settings.capture_images
        && formats::Bitmap.is_format_avail()
        && platform::clipboard_bitmap_size_ok()
    {
        let mut data = Vec::new();
        formats::Bitmap.read_clipboard(&mut data).map_err(|_| ())?;
        if data.len() as u64 <= store::MAX_IMAGE {
            return Ok(Some(Capture::Image(data)));
        }
    }
    if settings.capture_text
        && formats::Unicode.is_format_avail()
        && platform::clipboard_text_size_ok()
    {
        let mut text = String::new();
        formats::Unicode.read_clipboard(&mut text).map_err(|_| ())?;
        return Ok(Some(Capture::Text(text)));
    }
    Ok(None)
}
fn copy_image(store: &Store, entry: &Entry) -> Result<(), String> {
    let path = store.image_path(entry).ok_or("Invalid saved image.")?;
    let bytes = fs::read(path).map_err(|_| "Image is unavailable.")?;
    crate::image_clipboard::copy(&bytes)
}

fn coalesce_volume(
    mut command: MediaCommand,
    rx: &Receiver<MediaCommand>,
    pending: &mut std::collections::VecDeque<MediaCommand>,
) -> MediaCommand {
    if matches!(command, MediaCommand::Volume(..)) {
        for _ in 0..128 {
            let Ok(next) = rx.try_recv() else { break };
            match (&mut command, next) {
                (
                    MediaCommand::Volume(source, value, request),
                    MediaCommand::Volume(next_source, next_value, next_request),
                ) if *source == next_source => {
                    *value = next_value;
                    *request = next_request;
                }
                (_, other) => {
                    pending.push_back(other);
                    break;
                }
            }
        }
    }
    command
}
fn media_loop(
    rx: Receiver<MediaCommand>,
    tx: Sender<Event>,
    ctx: egui::Context,
    waves: Sender<Media>,
) {
    let mut audio = platform::Audio::new();
    let mut player = platform::Player::new();
    let mut next = Instant::now();
    let mut next_audio = Instant::now();
    let mut current_source = String::new();
    let mut pending = std::collections::VecDeque::new();
    loop {
        let received = if let Some(command) = pending.pop_front() {
            Ok(command)
        } else {
            rx.recv_timeout(Duration::from_millis(100))
        };
        match received.map(|command| coalesce_volume(command, &rx, &mut pending)) {
            Ok(MediaCommand::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Ok(MediaCommand::Action(action, position)) => {
                if !player.action(action, position) {
                    emit(
                        &tx,
                        &ctx,
                        Event::Status("The media app didn't accept that command.".into()),
                    );
                }
                next = Instant::now();
            }
            Ok(MediaCommand::Refresh) => {
                next = Instant::now();
            }
            Ok(MediaCommand::Volume(source, value, request)) => {
                let result = if player.source_id().as_deref() == Some(&source) {
                    audio.set(&source, value)
                } else {
                    Err("The playback app changed. Try again.".into())
                };
                let snapshot = audio.read(&source);
                emit(
                    &tx,
                    &ctx,
                    Event::AudioApplied(source, request, snapshot, result),
                );
            }
            Ok(MediaCommand::Mute(source, request)) => {
                let result = if player.source_id().as_deref() == Some(&source) {
                    audio.mute(&source)
                } else {
                    Err("The playback app changed. Try again.".into())
                };
                let snapshot = audio.read(&source);
                emit(
                    &tx,
                    &ctx,
                    Event::AudioApplied(source, request, snapshot, result),
                );
            }
            Ok(MediaCommand::Microphone(muted)) => emit(
                &tx,
                &ctx,
                Event::MicApplied(crate::controls::set_microphone_muted(muted)),
            ),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        if Instant::now() >= next {
            let media = player.read().unwrap_or_default();
            let _ = waves.send(media.clone());
            current_source = media.source_id.clone();
            let app_audio = audio.read(&current_source);
            emit(
                &tx,
                &ctx,
                Event::Microphone(crate::controls::microphone_muted()),
            );
            emit(
                &tx,
                &ctx,
                Event::Media(media, platform::battery(), app_audio),
            );
            next = Instant::now() + Duration::from_secs(2);
            next_audio = Instant::now() + Duration::from_millis(500);
        } else if Instant::now() >= next_audio {
            if player.source_id().unwrap_or_default() != current_source {
                // Revoke the old control immediately, ahead of the media refresh.
                emit(&tx, &ctx, Event::Audio(current_source.clone(), None));
                next = Instant::now();
            } else {
                let snapshot = audio.read(&current_source);
                emit(&tx, &ctx, Event::Audio(current_source.clone(), snapshot));
            }
            next_audio = Instant::now() + Duration::from_millis(500);
        }
    }
}

#[cfg(test)]
mod volume_queue_tests {
    use super::*;
    #[test]
    fn drag_updates_coalesce_without_reordering_mute_or_other_apps() {
        let (tx, rx) = mpsc::channel();
        let mut pending = std::collections::VecDeque::new();
        tx.send(MediaCommand::Volume("Spotify".into(), 0.3, 2))
            .unwrap();
        tx.send(MediaCommand::Volume("Spotify".into(), 0.6, 3))
            .unwrap();
        tx.send(MediaCommand::Mute("Spotify".into(), 4)).unwrap();
        tx.send(MediaCommand::Volume("Spotify".into(), 0.8, 5))
            .unwrap();
        let latest = coalesce_volume(
            MediaCommand::Volume("Spotify".into(), 0.1, 1),
            &rx,
            &mut pending,
        );
        assert!(matches!(latest,MediaCommand::Volume(_,value,3) if value==0.6));
        assert!(matches!(
            pending.pop_front(),
            Some(MediaCommand::Mute(_, 4))
        ));
        assert!(matches!(rx.try_recv(), Ok(MediaCommand::Volume(_, _, 5))));
        tx.send(MediaCommand::Volume("VLC".into(), 0.4, 7)).unwrap();
        let latest = coalesce_volume(
            MediaCommand::Volume("Spotify".into(), 0.2, 6),
            &rx,
            &mut pending,
        );
        assert!(matches!(latest, MediaCommand::Volume(_, _, 6)));
        assert!(
            matches!(pending.pop_front(),Some(MediaCommand::Volume(source,_,7)) if source=="VLC")
        );
    }
}

fn search_loop(rx: Receiver<String>, tx: Sender<Event>, ctx: egui::Context) {
    let mut apps = Vec::new();
    let mut files = None;
    for (variable, suffix) in [
        ("APPDATA", "Microsoft/Windows/Start Menu/Programs"),
        ("PROGRAMDATA", "Microsoft/Windows/Start Menu/Programs"),
    ] {
        if let Ok(root) = std::env::var(variable) {
            walk(PathBuf::from(root).join(suffix), 7, 3000, &mut apps, true);
        }
    }
    if let Ok(windows) = std::env::var("WINDIR") {
        apps.push((
            "File Explorer".into(),
            PathBuf::from(&windows).join("explorer.exe"),
        ));
        apps.push((
            "Calculator".into(),
            PathBuf::from(windows).join("System32/calc.exe"),
        ));
    }
    while let Ok(mut query) = rx.recv() {
        while let Ok(newer) = rx.try_recv() {
            query = newer;
        }
        let query = query.trim().to_lowercase();
        let find = |items: &Vec<(String, PathBuf)>| -> Vec<(String, PathBuf)> {
            items
                .iter()
                .filter(|(name, _)| name.to_lowercase().contains(&query))
                .take(30)
                .cloned()
                .collect()
        };
        emit(&tx, &ctx, Event::Search(find(&apps)));
        if query.len() >= 2 {
            if files.is_none() {
                let mut index = Vec::new();
                if let Ok(user) = std::env::var("USERPROFILE") {
                    for folder in ["Desktop", "Documents", "Downloads"] {
                        walk(
                            PathBuf::from(&user).join(folder),
                            5,
                            8000,
                            &mut index,
                            false,
                        );
                    }
                }
                files = Some(index);
            }
            let mut result = find(&apps);
            result.extend(find(files.as_ref().unwrap()));
            result.truncate(40);
            emit(&tx, &ctx, Event::Search(result));
        }
    }
}
fn walk(
    root: PathBuf,
    depth: usize,
    cap: usize,
    result: &mut Vec<(String, PathBuf)>,
    shortcuts: bool,
) {
    use std::os::windows::fs::MetadataExt;
    let mut pending = vec![(root, 0)];
    let mut visited = 0;
    while let Some((dir, level)) = pending.pop() {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for item in entries.flatten() {
            visited += 1;
            if visited > cap {
                return;
            }
            let Ok(meta) = item.metadata() else {
                continue;
            };
            if meta.file_attributes() & (0x400 | 0x2 | 0x4 | 0x1000) != 0 {
                continue;
            }
            let path = item.path();
            if meta.is_dir() {
                if level < depth
                    && !["node_modules", "bin", "obj", ".git"]
                        .iter()
                        .any(|n| item.file_name() == *n)
                {
                    pending.push((path, level + 1));
                }
            } else if !shortcuts
                || path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
            {
                let name = if shortcuts {
                    path.file_stem()
                } else {
                    path.file_name()
                }
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
                result.push((name, path));
            }
        }
    }
}
