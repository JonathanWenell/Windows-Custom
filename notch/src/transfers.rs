//! Explicit Notch downloads and copies. Streaming I/O stays off the UI thread.
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
const MAX_BYTES: u64 = 64 * 1024 * 1024 * 1024;
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum State {
    Queued,
    Running,
    Complete,
    Cancelled,
    Failed,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Record {
    pub id: u64,
    pub name: String,
    pub kind: String,
    pub state: State,
    pub done: u64,
    pub total: Option<u64>,
    pub path: Option<PathBuf>,
    pub error: String,
    pub at: i64,
}
impl Record {
    pub fn active(&self) -> bool {
        matches!(self.state, State::Queued | State::Running)
    }
    pub fn fraction(&self) -> Option<f32> {
        if self.state == State::Complete {
            return Some(1.);
        }
        self.total
            .filter(|n| *n > 0)
            .map(|n| (self.done as f64 / n as f64).clamp(0., 1.) as f32)
    }
    pub fn detail(&self) -> String {
        match self.state {
            State::Queued => "Queued".into(),
            State::Cancelled => "Cancelled".into(),
            State::Failed => self.error.clone(),
            State::Complete => bytes(self.done),
            State::Running => match self.total {
                Some(n) => format!("{} / {}", bytes(self.done), bytes(n)),
                None => bytes(self.done),
            },
        }
    }
}
pub fn bytes(n: u64) -> String {
    if n >= 1024 * 1024 * 1024 {
        format!("{:.1} GB", n as f64 / (1024. * 1024. * 1024.))
    } else if n >= 1024 * 1024 {
        format!("{:.1} MB", n as f64 / (1024. * 1024.))
    } else if n >= 1024 {
        format!("{:.0} KB", n as f64 / 1024.)
    } else {
        format!("{n} B")
    }
}
#[derive(Clone)]
enum Source {
    Download(String),
    Local(PathBuf, bool),
}
struct Job {
    source: Source,
    folder: PathBuf,
    cancel: Arc<AtomicBool>,
}
#[derive(Debug)]
struct Outcome {
    path: PathBuf,
    bytes: u64,
    source_removed: bool,
    warning: String,
}
struct Rate {
    at: Instant,
    done: u64,
    speed: Option<f64>,
}
impl Rate {
    fn new(now: Instant) -> Self {
        Self {
            at: now,
            done: 0,
            speed: None,
        }
    }
    fn observe(&mut self, done: u64, now: Instant) {
        let elapsed = now.saturating_duration_since(self.at).as_secs_f64();
        if elapsed < 0.2 {
            return;
        }
        let speed = done.saturating_sub(self.done) as f64 / elapsed;
        self.speed = Some(self.speed.map_or(speed, |old| old * 0.65 + speed * 0.35));
        self.at = now;
        self.done = done;
    }
    fn detail(&self, total: Option<u64>, done: u64) -> Option<String> {
        let speed = self.speed.filter(|s| *s >= 1.)?;
        let mut text = format!("{}/s", bytes(speed as u64));
        if let Some(total) = total.filter(|n| *n > done) {
            let seconds = ((total - done) as f64 / speed).ceil() as u64;
            let eta = if seconds < 60 {
                format!("{seconds}s left")
            } else if seconds < 3600 {
                format!("{}m {}s left", seconds / 60, seconds % 60)
            } else {
                format!("{}h {}m left", seconds / 3600, seconds % 3600 / 60)
            };
            text.push_str(" · ");
            text.push_str(&eta);
        }
        Some(text)
    }
}
enum Command {
    Start(Record, Job),
    Save(Vec<Record>),
    Shutdown(Vec<Record>, mpsc::Sender<()>),
}
enum Update {
    Progress(u64, u64, Option<u64>),
    Finished(u64, Result<Outcome, String>),
    Saved(Result<(), String>),
}
pub struct Transfers {
    pub records: Vec<Record>,
    pub error: String,
    pub url: String,
    pub folder: Option<PathBuf>,
    pub adding: bool,
    pub readonly: bool,
    pub filter: u8,
    jobs: HashMap<u64, Job>,
    active: Option<u64>,
    finished: Option<(u64, Instant)>,
    rates: HashMap<u64, Rate>,
    tx: mpsc::Sender<Command>,
    rx: mpsc::Receiver<Update>,
}
pub(crate) fn load(root: &Path) -> Result<Vec<Record>, String> {
    let path = root.join("Transfers/history.enc");
    if !path.exists() {
        return Ok(vec![]);
    }
    if fs::metadata(&path)
        .map_err(|_| "Couldn't read transfer history.")?
        .len()
        > 1024 * 1024
    {
        return Err("Transfer history exceeds its size limit; the original was kept.".into());
    }
    let raw = fs::read(path).map_err(|_| "Couldn't read transfer history.")?;
    let plain = zeroize::Zeroizing::new(
        crate::platform::unprotect(&raw)
            .map_err(|_| "This Windows user can't unlock transfer history.")?,
    );
    let records: Vec<Record> = serde_json::from_slice(&plain)
        .map_err(|_| "Transfer history couldn't be opened; the original was kept.")?;
    if records.len() > 100
        || records.iter().any(|r| {
            r.name.len() > 1024
                || r.kind.len() > 32
                || r.error.len() > 2048
                || r.path.as_ref().is_some_and(|p| p.as_os_str().len() > 32768)
        })
    {
        return Err("Transfer history exceeds its size limit.".into());
    }
    Ok(records)
}
fn save(root: &Path, records: &[Record]) -> Result<(), String> {
    let plain = zeroize::Zeroizing::new(
        serde_json::to_vec(records).map_err(|_| "Couldn't encode transfer history.")?,
    );
    if plain.len() > 900 * 1024 || records.len() > 100 {
        return Err("Transfer history is full. Clear finished entries to save more.".into());
    }
    let raw = crate::platform::protect(&plain)
        .map_err(|_| "Windows couldn't protect transfer history.")?;
    fs::create_dir_all(root.join("Transfers"))
        .map_err(|_| "Couldn't create transfer history folder.")?;
    crate::store::atomic_write(&root.join("Transfers/history.enc"), &raw)
}
pub fn download_url(raw: &str) -> Result<url::Url, String> {
    let u =
        url::Url::parse(raw.trim()).map_err(|_| "Enter a complete HTTP or HTTPS download link.")?;
    if raw.len() > 8192
        || !matches!(u.scheme(), "http" | "https")
        || u.host_str().is_none()
        || !u.username().is_empty()
        || u.password().is_some()
    {
        return Err("Use an HTTP or HTTPS link without embedded sign-in details.".into());
    }
    Ok(u)
}
pub fn filename(raw: &str) -> String {
    let raw = raw.rsplit(['/', '\\']).next().unwrap_or("");
    let mut name: String = raw
        .chars()
        .filter(|c| {
            !c.is_control() && !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
        })
        .take(160)
        .collect();
    name = name.trim().trim_end_matches(['.', ' ']).to_owned();
    if name.is_empty() || name == "." || name == ".." {
        name = "Download".into()
    }
    let base = name.split('.').next().unwrap_or("").to_ascii_uppercase();
    if ["CON", "PRN", "AUX", "NUL", "CLOCK$", "CONIN$", "CONOUT$"].contains(&base.as_str())
        || ["COM", "LPT"].iter().any(|p| {
            base.strip_prefix(p).is_some_and(|n| {
                matches!(
                    n,
                    "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            })
        })
    {
        name.insert(0, '_')
    }
    name
}
fn percent_name(raw: &str) -> Option<String> {
    let b = raw.as_bytes();
    let mut result = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let hi = (*b.get(i + 1)? as char).to_digit(16)?;
            let lo = (*b.get(i + 2)? as char).to_digit(16)?;
            result.push((hi * 16 + lo) as u8);
            i += 3;
        } else {
            result.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(result).ok()
}
fn suggested_name(header: Option<&str>, fallback: &str) -> String {
    let Some(header) = header.filter(|s| s.len() <= 8192) else {
        return fallback.into();
    };
    let mut parts = Vec::new();
    let (mut start, mut quoted, mut escape) = (0, false, false);
    for (i, b) in header.bytes().enumerate() {
        if escape {
            escape = false;
            continue;
        }
        if quoted && b == b'\\' {
            escape = true;
        } else if b == b'"' {
            quoted = !quoted;
        } else if b == b';' && !quoted {
            parts.push(&header[start..i]);
            start = i + 1;
        }
    }
    parts.push(&header[start..]);
    let mut simple = None;
    for part in parts.into_iter().skip(1) {
        let Some((key, value)) = part.trim().split_once('=') else {
            continue;
        };
        let value = value.trim();
        let value = value
            .strip_prefix('"')
            .and_then(|v| v.strip_suffix('"'))
            .unwrap_or(value)
            .replace("\\\"", "\"")
            .replace("\\\\", "\\");
        if key.trim().eq_ignore_ascii_case("filename*") {
            let mut pieces = value.splitn(3, '\'');
            if pieces
                .next()
                .is_some_and(|s| s.eq_ignore_ascii_case("utf-8"))
            {
                let _ = pieces.next();
                if let Some(name) = pieces
                    .next()
                    .and_then(percent_name)
                    .filter(|s| !s.trim().is_empty())
                {
                    return filename(&name);
                }
            }
        } else if key.trim().eq_ignore_ascii_case("filename") && !value.trim().is_empty() {
            simple = Some(filename(&value));
        }
    }
    simple.unwrap_or_else(|| fallback.into())
}
fn url_name(u: &url::Url) -> String {
    let raw = u
        .path_segments()
        .and_then(|mut s| s.next_back())
        .unwrap_or("");
    // URL decoding without treating a literal '+' as a space.
    let bytes = raw.as_bytes();
    let mut decoded = vec![];
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(n) = u8::from_str_radix(&raw[i + 1..i + 3], 16) {
                decoded.push(n);
                i += 3;
                continue;
            }
        }
        decoded.push(bytes[i]);
        i += 1
    }
    filename(&String::from_utf8_lossy(&decoded))
}
struct Partial {
    path: PathBuf,
    file: Option<File>,
}
impl Drop for Partial {
    fn drop(&mut self) {
        drop(self.file.take());
        let _ = fs::remove_file(&self.path);
    }
}
fn move_new(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    let from: Vec<u16> = from.as_os_str().encode_wide().chain(Some(0)).collect();
    let to: Vec<u16> = to.as_os_str().encode_wide().chain(Some(0)).collect();
    unsafe {
        windows::Win32::Storage::FileSystem::MoveFileW(
            windows::core::PCWSTR(from.as_ptr()),
            windows::core::PCWSTR(to.as_ptr()),
        )
    }
    .map_err(|_| std::io::Error::last_os_error())
}
fn commit(part: &Path, folder: &Path, name: &str) -> Result<PathBuf, String> {
    let file = Path::new(name);
    let stem = file
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Download");
    let ext = file.extension().and_then(|s| s.to_str());
    for i in 0..10000 {
        let name = if i == 0 {
            name.to_owned()
        } else {
            format!(
                "{stem} ({i}){}",
                ext.map(|s| format!(".{s}")).unwrap_or_default()
            )
        };
        let path = folder.join(name);
        match move_new(part, &path) {
            Ok(()) => return Ok(path),
            Err(e) if matches!(e.raw_os_error(), Some(80 | 183)) => continue,
            Err(_) => {
                return Err(
                    "Couldn't finish saving the file. Check the destination folder.".into(),
                );
            }
        }
    }
    Err("Too many files with the same name in this folder.".into())
}
fn stream(
    mut input: impl Read,
    folder: &Path,
    name: &str,
    id: u64,
    total: Option<u64>,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u64, Option<u64>),
) -> Result<(PathBuf, u64), String> {
    if cancel.load(Ordering::Relaxed) {
        return Err("Cancelled".into());
    }
    if total.is_some_and(|n| n > MAX_BYTES) {
        return Err("Transfers are limited to 64 GB per file.".into());
    }
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let part = folder.join(format!(".notch-{id}-{nonce}.part"));
    let output = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&part)
        .map_err(|_| "Couldn't create a file in this folder.")?;
    let mut guard = Partial {
        path: part,
        file: Some(output),
    };
    let mut buffer = vec![0u8; 256 * 1024];
    let mut done = 0;
    let mut last = Instant::now() - Duration::from_secs(1);
    progress(0, total);
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("Cancelled".into());
        }
        let n = input
            .read(&mut buffer)
            .map_err(|_| "The transfer stopped while reading. Check the source or connection.")?;
        if n == 0 {
            break;
        }
        done += n as u64;
        if done > MAX_BYTES {
            return Err("Transfers are limited to 64 GB per file.".into());
        }
        guard
            .file
            .as_mut()
            .unwrap()
            .write_all(&buffer[..n])
            .map_err(|_| "Couldn't write the file. Check free space and the destination folder.")?;
        if last.elapsed() >= Duration::from_millis(100) {
            progress(done, total.filter(|n| *n >= done));
            last = Instant::now();
        }
    }
    if cancel.load(Ordering::Relaxed) {
        return Err("Cancelled".into());
    }
    if total.is_some_and(|n| n != done) {
        return Err(
            "The source ended at an unexpected size; the incomplete file was removed.".into(),
        );
    }
    guard
        .file
        .as_mut()
        .unwrap()
        .sync_all()
        .map_err(|_| "Couldn't finish writing this file.")?;
    drop(guard.file.take());
    let path = commit(&guard.path, folder, name)?;
    progress(done, Some(done));
    Ok((path, done))
}
fn run(
    record: &Record,
    job: &Job,
    progress: impl FnMut(u64, Option<u64>),
) -> Result<Outcome, String> {
    match &job.source {
        Source::Local(path, remove) => {
            let mut file = File::open(path).map_err(|_| "Couldn't open the source file.")?;
            let before = file
                .metadata()
                .map_err(|_| "Couldn't read the source file.")?;
            if !before.is_file() {
                return Err("Choose a regular file to transfer.".into());
            }
            let result = stream(
                &mut file,
                &job.folder,
                &record.name,
                record.id,
                Some(before.len()),
                &job.cancel,
                progress,
            )?;
            drop(file);
            // Preserve Windows' downloaded-file zone when copying or moving a file.
            let mut zone = path.as_os_str().to_os_string();
            zone.push(":Zone.Identifier");
            if let Ok(file) = File::open(PathBuf::from(zone)) {
                let mut text = String::new();
                if file.take(4096).read_to_string(&mut text).is_ok()
                    && text.starts_with("[ZoneTransfer]")
                {
                    write_zone(&result.0, &text);
                }
            }
            let mut outcome = Outcome {
                path: result.0,
                bytes: result.1,
                source_removed: false,
                warning: String::new(),
            };
            if *remove {
                let same = fs::metadata(path).is_ok_and(|after| {
                    after.len() == before.len() && after.modified().ok() == before.modified().ok()
                });
                if !same || fs::remove_file(path).is_err() {
                    outcome.warning="Copy saved. The source changed or couldn't be removed; both files were kept.".into();
                } else {
                    outcome.source_removed = true;
                }
            }
            Ok(outcome)
        }
        Source::Download(link) => {
            let u = download_url(link)?;
            let agent: ureq::Agent = ureq::Agent::config_builder()
                .timeout_global(Some(Duration::from_secs(3 * 60 * 60)))
                .timeout_connect(Some(Duration::from_secs(5)))
                .timeout_recv_response(Some(Duration::from_secs(5)))
                .timeout_recv_body(Some(Duration::from_secs(5)))
                .max_redirects(5)
                .build()
                .into();
            let mut response = agent
                .get(u.as_str())
                .header("Accept-Encoding", "identity")
                .call()
                .map_err(|_| "Couldn't start this download. Check the link or connection.")?;
            if response.status().as_u16() != 200 {
                return Err("This server didn't return a complete downloadable file.".into());
            }
            let name = suggested_name(
                response
                    .headers()
                    .get("content-disposition")
                    .and_then(|h| h.to_str().ok()),
                &record.name,
            );
            let total = if response
                .headers()
                .get("content-encoding")
                .and_then(|v| v.to_str().ok())
                .is_none_or(|v| v.eq_ignore_ascii_case("identity"))
            {
                response
                    .headers()
                    .get("content-length")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.parse().ok())
            } else {
                None
            };
            let result = stream(
                response.body_mut().as_reader(),
                &job.folder,
                &name,
                record.id,
                total,
                &job.cancel,
                progress,
            )?;
            write_zone(&result.0, "[ZoneTransfer]\r\nZoneId=3\r\n");
            Ok(Outcome {
                path: result.0,
                bytes: result.1,
                source_removed: false,
                warning: String::new(),
            })
        }
    }
}
fn write_zone(path: &Path, text: &str) {
    let mut zone = path.as_os_str().to_os_string();
    zone.push(":Zone.Identifier");
    let _ = fs::write(PathBuf::from(zone), text);
}
impl Transfers {
    pub fn new(root: PathBuf, ctx: egui::Context) -> Self {
        let (mut records, error, readonly) = match load(&root) {
            Ok(r) => (r, String::new(), false),
            Err(e) => (vec![], e, true),
        };
        for r in &mut records {
            if r.active() {
                r.state = State::Failed;
                r.error =
                    "Interrupted when Notch closed. Start a new transfer to try again.".into();
            }
        }
        let (tx, work) = mpsc::channel();
        let (done, rx) = mpsc::channel();
        std::thread::spawn(move || {
            while let Ok(command) = work.recv() {
                match command {
                    Command::Start(record, job) => {
                        let result = run(&record, &job, |n, total| {
                            let _ = done.send(Update::Progress(record.id, n, total));
                            ctx.request_repaint();
                        });
                        let _ = done.send(Update::Finished(record.id, result));
                        ctx.request_repaint();
                    }
                    Command::Save(records) => {
                        let _ = done.send(Update::Saved(save(&root, &records)));
                        ctx.request_repaint();
                    }
                    Command::Shutdown(records, ack) => {
                        let _ = save(&root, &records);
                        let _ = ack.send(());
                        break;
                    }
                }
            }
        });
        Self {
            records,
            error,
            url: String::new(),
            folder: None,
            adding: false,
            readonly,
            filter: 0,
            jobs: HashMap::new(),
            active: None,
            finished: None,
            rates: HashMap::new(),
            tx,
            rx,
        }
    }
    fn persist(&self) {
        if !self.readonly {
            let _ = self.tx.send(Command::Save(self.records.clone()));
        }
    }
    fn add(&mut self, source: Source, folder: PathBuf, name: String, kind: &str) -> bool {
        if self.readonly {
            return false;
        }
        if self.records.iter().filter(|r| r.active()).count() >= 16 {
            self.error = "The queue is full. Wait for a transfer to finish.".into();
            return false;
        }
        if !folder.is_dir() {
            self.error = "Choose an existing destination folder.".into();
            return false;
        }
        while self.records.len() >= 100 {
            if let Some(i) = self.records.iter().rposition(|r| !r.active()) {
                self.records.remove(i);
            } else {
                return false;
            }
        }
        let id = self
            .records
            .iter()
            .map(|r| r.id)
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        self.records.insert(
            0,
            Record {
                id,
                name: filename(&name),
                kind: kind.into(),
                state: State::Queued,
                done: 0,
                total: None,
                path: None,
                error: String::new(),
                at: chrono::Utc::now().timestamp(),
            },
        );
        self.jobs.insert(
            id,
            Job {
                source,
                folder,
                cancel: Arc::new(AtomicBool::new(false)),
            },
        );
        self.error.clear();
        self.persist();
        true
    }
    pub fn download(&mut self) -> bool {
        let u = match download_url(&self.url) {
            Ok(u) => u,
            Err(e) => {
                self.error = e;
                return false;
            }
        };
        let Some(folder) = self.folder.clone() else {
            self.error = "Choose a destination folder.".into();
            return false;
        };
        let name = url_name(&u);
        if self.add(Source::Download(u.into()), folder, name, "Download") {
            use zeroize::Zeroize;
            self.url.zeroize();
            self.adding = false;
            true
        } else {
            false
        }
    }
    pub fn copy(&mut self, path: PathBuf, folder: PathBuf, remove: bool) -> bool {
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        self.add(
            Source::Local(path, remove),
            folder,
            name,
            if remove { "Move" } else { "Copy" },
        )
    }
    pub fn cancel(&mut self, id: u64) {
        if let Some(job) = self.jobs.get(&id) {
            job.cancel.store(true, Ordering::Relaxed);
        }
        if self.active != Some(id) {
            self.jobs.remove(&id);
            if let Some(r) = self.records.iter_mut().find(|r| r.id == id && r.active()) {
                r.state = State::Cancelled;
            }
            self.persist();
        }
    }
    pub fn tick(&mut self) {
        let mut changed = false;
        while let Ok(update) = self.rx.try_recv() {
            match update {
                Update::Progress(id, done, total) => {
                    self.rates
                        .entry(id)
                        .or_insert_with(|| Rate::new(Instant::now()))
                        .observe(done, Instant::now());
                    if let Some(r) = self.records.iter_mut().find(|r| r.id == id) {
                        r.done = done;
                        r.total = total;
                    }
                }
                Update::Saved(result) => {
                    if let Err(e) = result {
                        self.error = e;
                    }
                }
                Update::Finished(id, result) => {
                    if let Ok(outcome) = &result {
                        if let Some(Job {
                            source: Source::Local(source, true),
                            ..
                        }) = self.jobs.get(&id)
                        {
                            for record in &mut self.records {
                                if outcome.source_removed && record.path.as_ref() == Some(source) {
                                    record.path = Some(outcome.path.clone());
                                    record.name = outcome
                                        .path
                                        .file_name()
                                        .unwrap_or_default()
                                        .to_string_lossy()
                                        .to_string();
                                }
                            }
                        }
                    }
                    if let Some(r) = self.records.iter_mut().find(|r| r.id == id) {
                        match result {
                            Ok(outcome) => {
                                r.state = State::Complete;
                                r.done = outcome.bytes;
                                r.total = Some(outcome.bytes);
                                r.name = outcome
                                    .path
                                    .file_name()
                                    .unwrap_or_default()
                                    .to_string_lossy()
                                    .to_string();
                                r.path = Some(outcome.path);
                                r.error = outcome.warning;
                                self.finished = Some((id, Instant::now()));
                            }
                            Err(e) => {
                                r.state = if e == "Cancelled" {
                                    State::Cancelled
                                } else {
                                    State::Failed
                                };
                                r.error = e;
                            }
                        }
                    }
                    self.jobs.remove(&id);
                    self.rates.remove(&id);
                    self.active = None;
                    changed = true;
                }
            }
        }
        if changed {
            self.persist()
        }
        if self.active.is_none() {
            if let Some(record) = self
                .records
                .iter_mut()
                .rev()
                .find(|r| r.state == State::Queued)
            {
                if let Some(job) = self.jobs.get(&record.id) {
                    record.state = State::Running;
                    self.active = Some(record.id);
                    let request = Job {
                        source: job.source.clone(),
                        folder: job.folder.clone(),
                        cancel: job.cancel.clone(),
                    };
                    if self
                        .tx
                        .send(Command::Start(record.clone(), request))
                        .is_err()
                    {
                        record.state = State::Failed;
                        record.error =
                            "The transfer worker stopped. Restart Notch to try again.".into();
                        self.active = None;
                    }
                }
            }
        }
    }
    pub fn glance(&self) -> Option<&Record> {
        self.records
            .iter()
            .find(|r| r.state == State::Running)
            .or_else(|| self.records.iter().rev().find(|r| r.state == State::Queued))
            .or_else(|| {
                self.finished
                    .filter(|(_, at)| at.elapsed() < Duration::from_secs(8))
                    .and_then(|(id, _)| self.records.iter().find(|r| r.id == id))
            })
    }
    pub fn cancelling(&self, id: u64) -> bool {
        self.jobs
            .get(&id)
            .is_some_and(|j| j.cancel.load(Ordering::Relaxed))
    }
    pub fn live_detail(&self, id: u64) -> Option<String> {
        let record = self
            .records
            .iter()
            .find(|r| r.id == id && r.state == State::Running)?;
        self.rates.get(&id)?.detail(record.total, record.done)
    }
    pub fn preview_rate(&mut self, id: u64) {
        let now = Instant::now();
        let mut rate = Rate::new(now - Duration::from_secs(1));
        rate.observe(8 * 1024 * 1024, now);
        self.rates.insert(id, rate);
    }
    pub fn clear_finished(&mut self) {
        self.records.retain(|r| r.active());
        self.persist();
    }
    pub fn shutdown(&mut self) {
        if self.readonly {
            return;
        }
        for job in self.jobs.values() {
            job.cancel.store(true, Ordering::Relaxed);
        }
        for r in &mut self.records {
            if r.state == State::Queued {
                r.state = State::Cancelled;
            }
        }
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            self.tick();
            if self.active.is_none() || Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        for r in &mut self.records {
            if r.active() {
                r.state = State::Cancelled;
            }
        }
        let (tx, rx) = mpsc::channel();
        let _ = self.tx.send(Command::Shutdown(self.records.clone(), tx));
        let _ = rx.recv_timeout(Duration::from_secs(3));
    }
}
impl Drop for Transfers {
    fn drop(&mut self) {
        for job in self.jobs.values() {
            job.cancel.store(true, Ordering::Relaxed);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn server_filenames_are_decoded_and_sanitized_without_losing_quoted_semicolons() {
        assert_eq!(
            suggested_name(Some("attachment; filename=\"a;b.pdf\""), "download"),
            "a;b.pdf"
        );
        assert_eq!(
            suggested_name(
                Some("attachment; filename=old.pdf; filename*=UTF-8''%C3%85rsrapport.pdf"),
                "download"
            ),
            "Årsrapport.pdf"
        );
        assert_eq!(
            suggested_name(Some("attachment; filename=../../CON.txt"), "download"),
            "_CON.txt"
        );
        assert_eq!(
            suggested_name(
                Some("attachment; filename*=UTF-8''%ZZ; filename=safe.txt"),
                "download"
            ),
            "safe.txt"
        );
        assert_eq!(suggested_name(None, "original.bin"), "original.bin");
    }
    #[test]
    fn transfer_speed_uses_measured_samples_and_unknown_sizes_have_no_eta() {
        let now = Instant::now();
        let mut rate = Rate::new(now);
        assert!(rate.detail(Some(1000), 0).is_none());
        rate.observe(1000, now + Duration::from_secs(1));
        assert_eq!(rate.detail(Some(3000), 1000).unwrap(), "1000 B/s · 2s left");
        assert_eq!(rate.detail(None, 1000).unwrap(), "1000 B/s");
    }
    #[test]
    fn moving_a_changed_source_keeps_both_files_and_returns_the_saved_copy() {
        let dir = root();
        let source = dir.join("source.txt");
        fs::write(&source, b"original").unwrap();
        let target = dir.join("target");
        fs::create_dir(&target).unwrap();
        let record = Record {
            id: 1,
            name: "source.txt".into(),
            kind: "Move".into(),
            state: State::Running,
            done: 0,
            total: None,
            path: None,
            error: String::new(),
            at: 0,
        };
        let job = Job {
            source: Source::Local(source.clone(), true),
            folder: target.clone(),
            cancel: Arc::new(AtomicBool::new(false)),
        };
        let outcome = run(&record, &job, |_, _| {
            let file = OpenOptions::new().write(true).open(&source).unwrap();
            file.set_times(
                std::fs::FileTimes::new()
                    .set_modified(std::time::SystemTime::now() + Duration::from_secs(10)),
            )
            .unwrap();
        })
        .unwrap();
        assert!(!outcome.source_removed && !outcome.warning.is_empty());
        assert!(source.exists() && outcome.path.exists());
        assert_eq!(fs::read(outcome.path).unwrap(), b"original");
        fs::remove_dir_all(dir).unwrap();
    }
    fn root() -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "notch-transfer-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&p).unwrap();
        p
    }
    #[test]
    fn safe_names_and_links() {
        assert_eq!(filename("../../CON.txt"), "_CON.txt");
        assert_eq!(filename(".."), "Download");
        assert_eq!(filename("a:b?.mp3. "), "ab.mp3");
        assert_eq!(
            url_name(&download_url("https://example.com/a%20song.mp3?private=123").unwrap()),
            "a song.mp3"
        );
        for bad in [
            "file:///C:/Windows/a",
            "ftp://example.com/file",
            "https://name:secret@example.com/a",
        ] {
            assert!(download_url(bad).is_err());
        }
    }
    #[test]
    fn copy_never_replaces_and_cancellation_removes_only_own_partial() {
        let dir = root();
        fs::write(dir.join("demo.txt"), b"original").unwrap();
        let stop = AtomicBool::new(false);
        let (path, n) = stream(
            &b"new file"[..],
            &dir,
            "demo.txt",
            1,
            Some(8),
            &stop,
            |_, _| {},
        )
        .unwrap();
        assert_eq!(path, dir.join("demo (1).txt"));
        assert_eq!(n, 8);
        assert_eq!(fs::read(dir.join("demo.txt")).unwrap(), b"original");
        let result = stream(
            &b"cancel me"[..],
            &dir,
            "cancel.txt",
            2,
            None,
            &stop,
            |_, _| stop.store(true, Ordering::Relaxed),
        );
        assert_eq!(result.unwrap_err(), "Cancelled");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
        let result = stream(
            &b"short"[..],
            &dir,
            "short.txt",
            3,
            Some(8),
            &AtomicBool::new(false),
            |_, _| {},
        );
        assert!(result.is_err());
        assert!(!dir.join("short.txt").exists());
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn real_loopback_download_reports_bytes_and_encrypts_only_metadata() {
        use std::net::TcpListener;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!(
            "http://{}/sample.bin?private_token=secret",
            listener.local_addr().unwrap()
        );
        let server = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let mut request = [0; 4096];
            let _ = socket.read(&mut request);
            socket
                .write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 6\r\nContent-Disposition: attachment; filename*=UTF-8''A%20recording.bin\r\nConnection: close\r\n\r\nabcdef",
                )
                .unwrap();
        });
        let dir = root();
        let mut transfers = Transfers::new(dir.clone(), egui::Context::default());
        transfers.url = url;
        transfers.folder = Some(dir.clone());
        assert!(transfers.download());
        for _ in 0..500 {
            transfers.tick();
            if transfers.records[0].state == State::Complete {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        server.join().unwrap();
        assert_eq!(transfers.records[0].state as u8, State::Complete as u8);
        assert_eq!(transfers.records[0].done, 6);
        assert_eq!(fs::read(dir.join("A recording.bin")).unwrap(), b"abcdef");
        assert_eq!(transfers.records[0].name, "A recording.bin");
        transfers.shutdown();
        let protected = fs::read(dir.join("Transfers/history.enc")).unwrap();
        let plain = crate::platform::unprotect(&protected).unwrap();
        assert!(!String::from_utf8_lossy(&plain).contains("private_token"));
        assert_eq!(load(&dir).unwrap().len(), 1);
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn io_failures_close_before_removing_partial_and_moves_preserve_sources_until_commit() {
        struct Broken;
        impl Read for Broken {
            fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                Err(std::io::Error::other("broken"))
            }
        }
        let dir = root();
        assert!(
            stream(
                Broken,
                &dir,
                "bad.bin",
                1,
                None,
                &AtomicBool::new(false),
                |_, _| {}
            )
            .is_err()
        );
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        let source = dir.join("source.txt");
        fs::write(&source, b"preserve until committed").unwrap();
        let target = dir.join("target");
        fs::create_dir(&target).unwrap();
        fs::write(target.join("source.txt"), b"existing").unwrap();
        let record = Record {
            id: 1,
            name: "source.txt".into(),
            kind: "Move".into(),
            state: State::Running,
            done: 0,
            total: None,
            path: None,
            error: String::new(),
            at: 0,
        };
        let job = Job {
            source: Source::Local(source.clone(), true),
            folder: target.clone(),
            cancel: Arc::new(AtomicBool::new(false)),
        };
        let outcome = run(&record, &job, |_, _| {}).unwrap();
        assert!(outcome.source_removed);
        assert_eq!(outcome.path, target.join("source (1).txt"));
        assert!(!source.exists());
        assert_eq!(fs::read(target.join("source.txt")).unwrap(), b"existing");
        fs::write(&source, b"original").unwrap();
        let job = Job {
            source: Source::Local(source.clone(), true),
            folder: target,
            cancel: Arc::new(AtomicBool::new(true)),
        };
        assert!(run(&record, &job, |_, _| {}).is_err());
        assert_eq!(fs::read(source).unwrap(), b"original");
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn corrupt_history_is_preserved_even_on_shutdown() {
        let dir = root();
        fs::create_dir(dir.join("Transfers")).unwrap();
        let path = dir.join("Transfers/history.enc");
        fs::write(&path, b"original corrupt history").unwrap();
        let mut transfers = Transfers::new(dir.clone(), egui::Context::default());
        assert!(transfers.readonly);
        transfers.shutdown();
        assert_eq!(fs::read(path).unwrap(), b"original corrupt history");
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn queued_cancel_never_starts_and_unknown_size_finishes_with_real_bytes() {
        let dir = root();
        let source = dir.join("a.txt");
        fs::write(&source, b"test").unwrap();
        let mut transfers = Transfers::new(dir.clone(), egui::Context::default());
        assert!(transfers.copy(source, dir.clone(), false));
        let id = transfers.records[0].id;
        transfers.cancel(id);
        transfers.tick();
        assert!(!dir.join("a (1).txt").exists());
        assert!(transfers.records[0].state == State::Cancelled);
        let (mut actual, mut total) = (0, None);
        let (path, n) = stream(
            &b"unknown total"[..],
            &dir,
            "unknown.txt",
            4,
            None,
            &AtomicBool::new(false),
            |a, b| {
                actual = a;
                total = b
            },
        )
        .unwrap();
        assert_eq!(n, 13);
        assert_eq!((actual, total), (13, Some(13)));
        assert_eq!(fs::read(path).unwrap(), b"unknown total");
        transfers.shutdown();
        fs::remove_dir_all(dir).unwrap();
    }
}
