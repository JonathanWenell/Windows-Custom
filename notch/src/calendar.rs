//! Calendar sources and networking live on one bounded background worker.
use crate::calendar_parse::{self, Event};
use serde::{Deserialize, Serialize};
use std::{
    io::Read,
    path::{Path, PathBuf},
    sync::mpsc,
    time::{Duration, Instant},
};
#[derive(Clone, Serialize, Deserialize)]
pub struct Feed {
    pub id: u64,
    pub name: String,
    pub raw: String,
    pub subscription: bool,
    pub updated: i64,
    #[serde(default)]
    pub etag: String,
    #[serde(default)]
    pub modified: String,
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Data {
    pub feeds: Vec<Feed>,
}
#[derive(Clone, Default)]
pub struct Source {
    pub id: u64,
    pub name: String,
    pub subscription: bool,
    pub updated: i64,
    pub connected: bool,
    pub error: String,
}
#[derive(Default)]
pub struct View {
    pub sources: Vec<Source>,
    pub events: Vec<Event>,
    pub skipped: usize,
    pub readonly: bool,
    pub error: String,
}
pub enum Command {
    Import(PathBuf, String),
    Subscribe(Option<u64>, String, String),
    Remove(u64),
    Refresh,
}
struct Update {
    view: View,
    busy: bool,
    close_form: bool,
}
pub struct Calendar {
    pub view: View,
    pub busy: bool,
    pub adding: bool,
    pub reconnect: Option<u64>,
    pub name: String,
    pub link: String,
    pub show_link: bool,
    tx: mpsc::Sender<Command>,
    rx: mpsc::Receiver<Update>,
}
pub(crate) fn load(root: &Path) -> Result<Data, String> {
    let path = root.join("Calendar/calendars.enc");
    if !path.exists() {
        return Ok(Data::default());
    }
    if std::fs::metadata(&path)
        .map_err(|_| "Couldn't read calendars.")?
        .len()
        > 48 * 1024 * 1024
    {
        return Err("Calendar data exceeds the size limit; the original file was kept.".into());
    }
    let raw = std::fs::read(path).map_err(|_| "Couldn't read calendars.")?;
    let plain = zeroize::Zeroizing::new(
        crate::platform::unprotect(&raw)
            .map_err(|_| "This Windows user can't unlock the calendars.")?,
    );
    let data: Data = serde_json::from_slice(&plain)
        .map_err(|_| "Calendar data couldn't be opened; the original file was kept.")?;
    if data.feeds.len() > 8
        || data
            .feeds
            .iter()
            .any(|f| f.raw.len() > 5 * 1024 * 1024 || f.name.chars().count() > 120)
    {
        return Err("Calendar data exceeds the size limit.".into());
    }
    Ok(data)
}
fn save(root: &Path, data: &Data) -> Result<(), String> {
    let bytes = zeroize::Zeroizing::new(
        serde_json::to_vec(data).map_err(|_| "Couldn't encode calendars.")?,
    );
    if bytes.len() > 40 * 1024 * 1024 {
        return Err("Calendar storage is full.".into());
    }
    let bytes =
        crate::platform::protect(&bytes).map_err(|_| "Windows couldn't protect the calendars.")?;
    std::fs::create_dir_all(root.join("Calendar"))
        .map_err(|_| "Couldn't create the calendar folder.")?;
    crate::store::atomic_write(&root.join("Calendar/calendars.enc"), &bytes)
}
pub fn subscription_url(input: &str) -> Result<String, String> {
    let input = input.trim();
    let normalized = if input
        .get(..9)
        .is_some_and(|s| s.eq_ignore_ascii_case("webcal://"))
    {
        format!("https://{}", &input[9..])
    } else {
        input.to_owned()
    };
    let u =
        url::Url::parse(&normalized).map_err(|_| "Enter a valid calendar subscription link.")?;
    if input.len() > 4096
        || u.scheme() != "https"
        || u.host_str().is_none()
        || !u.username().is_empty()
        || u.password().is_some()
        || u.fragment().is_some()
    {
        return Err(
            "Calendar subscriptions need an HTTPS link without embedded sign-in details.".into(),
        );
    }
    Ok(u.into())
}
fn secret_path(root: &Path, id: u64) -> PathBuf {
    root.join(format!("Connections/calendar-{id}.enc"))
}
fn secret(root: &Path, id: u64) -> Option<zeroize::Zeroizing<String>> {
    let path = secret_path(root, id);
    if std::fs::metadata(&path).ok()?.len() > 32 * 1024 {
        return None;
    }
    let bytes = crate::platform::unprotect(&std::fs::read(path).ok()?).ok()?;
    let value = zeroize::Zeroizing::new(String::from_utf8(bytes).ok()?);
    subscription_url(&value).ok()?;
    Some(value)
}
fn set_secret(root: &Path, id: u64, url: &str) -> Result<(), String> {
    std::fs::create_dir_all(root.join("Connections"))
        .map_err(|_| "Couldn't save the calendar connection.")?;
    let bytes = crate::platform::protect(url.as_bytes())
        .map_err(|_| "Windows couldn't protect the calendar connection.")?;
    crate::store::atomic_write(&secret_path(root, id), &bytes)
}
fn fetch(url: &str, old: Option<&Feed>) -> Result<(Option<String>, String, String), String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .timeout_connect(Some(Duration::from_secs(5)))
        .max_redirects(0)
        .https_only(true)
        .build()
        .into();
    let mut request = agent.get(url);
    if let Some(feed) = old {
        if !feed.etag.is_empty() {
            request = request.header("If-None-Match", &feed.etag);
        }
        if !feed.modified.is_empty() {
            request = request.header("If-Modified-Since", &feed.modified);
        }
    }
    let mut response = request.call().map_err(|_| {
        "Couldn't refresh the subscription. Check its link or connection.".to_owned()
    })?;
    let etag = response
        .headers()
        .get("etag")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .chars()
        .take(1024)
        .collect();
    let modified = response
        .headers()
        .get("last-modified")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .chars()
        .take(1024)
        .collect();
    if response.status().as_u16() == 304 {
        return Ok((None, etag, modified));
    }
    let mut raw = String::new();
    response
        .body_mut()
        .as_reader()
        .take(5 * 1024 * 1024 + 1)
        .read_to_string(&mut raw)
        .map_err(|_| "Couldn't read this calendar subscription.")?;
    if raw.len() > 5 * 1024 * 1024 {
        return Err("Calendar subscriptions are limited to 5 MB.".into());
    }
    Ok((
        Some(raw.trim_start_matches('\u{feff}').to_owned()),
        etag,
        modified,
    ))
}
fn redact_link(raw: String, link: &str) -> String {
    raw.replace(link, "https://calendar.invalid/subscription")
        .replace(
            &link.replacen("https://", "webcal://", 1),
            "https://calendar.invalid/subscription",
        )
}
fn snapshot(
    root: &Path,
    data: &Data,
    errors: &std::collections::HashMap<u64, String>,
    readonly: bool,
    error: String,
) -> View {
    let now = chrono::Utc::now().timestamp();
    let mut view = View {
        readonly,
        error,
        ..Default::default()
    };
    for feed in &data.feeds {
        let mut source = Source {
            id: feed.id,
            name: feed.name.clone(),
            subscription: feed.subscription,
            updated: feed.updated,
            connected: !feed.subscription || secret(root, feed.id).is_some(),
            error: errors.get(&feed.id).cloned().unwrap_or_default(),
        };
        match calendar_parse::parse(&feed.raw, feed.id, now) {
            Ok(p) => {
                view.skipped += p.skipped;
                view.events.extend(p.events);
            }
            Err(e) => source.error = e,
        }
        view.sources.push(source);
    }
    view.events.sort_by_key(|e| (e.start, e.all_day));
    if view.events.len() > 4096 {
        view.skipped += view.events.len() - 4096;
        view.events.truncate(4096);
    }
    view
}
fn run(
    root: &Path,
    data: &mut Data,
    command: Command,
    errors: &mut std::collections::HashMap<u64, String>,
) -> Result<bool, String> {
    let now = chrono::Utc::now().timestamp();
    let mut next = data.clone();
    match command {
        Command::Import(path, name) => {
            if next.feeds.len() >= 8 {
                return Err("Keep at most eight calendar sources.".into());
            }
            if !std::fs::metadata(&path).is_ok_and(|m| m.is_file() && m.len() <= 5 * 1024 * 1024) {
                return Err("Choose an iCalendar file up to 5 MB.".into());
            }
            let raw =
                std::fs::read_to_string(&path).map_err(|_| "Couldn't read the calendar file.")?;
            let raw = raw.trim_start_matches('\u{feff}').to_owned();
            let id = next.feeds.iter().map(|f| f.id).max().unwrap_or(0) + 1;
            calendar_parse::parse(&raw, id, now)?;
            let name = if name.trim().is_empty() {
                path.file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Imported calendar")
                    .chars()
                    .take(120)
                    .collect()
            } else {
                name.trim().chars().take(120).collect()
            };
            next.feeds.push(Feed {
                id,
                name,
                raw,
                subscription: false,
                updated: now,
                etag: String::new(),
                modified: String::new(),
            });
            save(root, &next)?;
            *data = next;
            Ok(true)
        }
        Command::Subscribe(id, name, link) => {
            let link = zeroize::Zeroizing::new(subscription_url(&link)?);
            if id.is_none() && next.feeds.len() >= 8 {
                return Err("Keep at most eight calendar sources.".into());
            }
            let (raw, etag, modified) = fetch(&link, None)?;
            let raw = redact_link(
                raw.ok_or("This subscription returned no calendar data.")?,
                &link,
            );
            let id = id.unwrap_or_else(|| next.feeds.iter().map(|f| f.id).max().unwrap_or(0) + 1);
            calendar_parse::parse(&raw, id, now)?;
            let name = if name.trim().is_empty() {
                "Subscribed calendar".into()
            } else {
                name.trim().chars().take(120).collect()
            };
            let feed = Feed {
                id,
                name,
                raw,
                subscription: true,
                updated: now,
                etag,
                modified,
            };
            if let Some(old) = next.feeds.iter_mut().find(|f| f.id == id) {
                *old = feed;
            } else {
                next.feeds.push(feed);
            }
            let previous = secret(root, id);
            set_secret(root, id, &link)?;
            if let Err(e) = save(root, &next) {
                if let Some(old) = previous {
                    let _ = set_secret(root, id, &old);
                } else {
                    let _ = std::fs::remove_file(secret_path(root, id));
                }
                return Err(e);
            }
            *data = next;
            errors.remove(&id);
            Ok(true)
        }
        Command::Remove(id) => {
            next.feeds.retain(|f| f.id != id);
            save(root, &next)?;
            *data = next;
            let _ = std::fs::remove_file(secret_path(root, id));
            errors.remove(&id);
            Ok(false)
        }
        Command::Refresh => {
            let mut changed = false;
            for feed in &mut next.feeds {
                if feed.subscription {
                    let Some(link) = secret(root, feed.id) else {
                        errors.insert(feed.id,"Reconnect this subscription to refresh. Saved events are still available.".into());
                        continue;
                    };
                    match fetch(&link, Some(feed)).and_then(|(raw, e, m)| {
                        if let Some(raw) = raw {
                            calendar_parse::parse(&raw, feed.id, now)?;
                            feed.raw = redact_link(raw, &link);
                        }
                        if !e.is_empty() {
                            feed.etag = e;
                        }
                        if !m.is_empty() {
                            feed.modified = m;
                        }
                        feed.updated = now;
                        Ok(())
                    }) {
                        Ok(()) => {
                            changed = true;
                            errors.remove(&feed.id);
                        }
                        Err(e) => {
                            errors.insert(feed.id, e);
                        }
                    }
                }
            }
            if changed {
                save(root, &next)?;
            }
            *data = next;
            Ok(false)
        }
    }
}
impl Calendar {
    pub fn new(root: PathBuf, ctx: egui::Context) -> Self {
        let (tx, rx_work) = mpsc::channel();
        let (tx_update, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let (mut data, error, readonly) = match load(&root) {
                Ok(d) => (d, String::new(), false),
                Err(e) => (Data::default(), e, true),
            };
            let mut errors = std::collections::HashMap::new();
            let send = |data: &Data,
                        errors: &std::collections::HashMap<u64, String>,
                        error: String,
                        busy: bool,
                        close_form: bool| {
                let _ = tx_update.send(Update {
                    view: snapshot(&root, data, errors, readonly, error),
                    busy,
                    close_form,
                });
                ctx.request_repaint();
            };
            send(&data, &errors, error, false, false);
            let mut next_refresh = Instant::now()
                + Duration::from_secs(if data.feeds.iter().any(|f| f.subscription) {
                    0
                } else {
                    900
                });
            loop {
                let command = match rx_work
                    .recv_timeout(next_refresh.saturating_duration_since(Instant::now()))
                {
                    Ok(c) => c,
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(_) => Command::Refresh,
                };
                next_refresh = Instant::now() + Duration::from_secs(900);
                if readonly {
                    send(
                        &data,
                        &errors,
                        "Saved calendar data couldn't be opened; the original file was kept."
                            .into(),
                        false,
                        false,
                    );
                    continue;
                }
                send(&data, &errors, String::new(), true, false);
                let result = run(&root, &mut data, command, &mut errors);
                let (close, error) = match result {
                    Ok(c) => (c, String::new()),
                    Err(e) => (false, e),
                };
                send(&data, &errors, error, false, close);
                next_refresh = Instant::now() + Duration::from_secs(900);
            }
        });
        Self {
            view: View::default(),
            busy: true,
            adding: false,
            reconnect: None,
            name: String::new(),
            link: String::new(),
            show_link: false,
            tx,
            rx,
        }
    }
    pub fn tick(&mut self) {
        while let Ok(update) = self.rx.try_recv() {
            self.view = update.view;
            self.busy = update.busy;
            if update.close_form {
                use zeroize::Zeroize;
                self.link.zeroize();
                self.name.clear();
                self.adding = false;
                self.reconnect = None;
            }
        }
    }
    pub fn send(&mut self, command: Command) {
        if !self.busy && !self.view.readonly {
            self.busy = self.tx.send(command).is_ok();
        }
    }
    pub fn next_meeting(&self, now: i64) -> Option<&Event> {
        self.view
            .events
            .iter()
            .filter(|e| !e.all_day && e.end > now)
            .min_by_key(|e| e.start)
    }
    pub fn source_name(&self, id: u64) -> &str {
        self.view
            .sources
            .iter()
            .find(|s| s.id == id)
            .map(|s| s.name.as_str())
            .unwrap_or("Calendar")
    }
}
pub fn countdown(event: &Event, now: i64) -> String {
    if event.all_day {
        return "All day".into();
    }
    let delta = event.start - now;
    if delta <= 0 {
        return if event.end > now {
            format!("Now · {} min left", (event.end - now + 59) / 60)
        } else {
            "Now".into()
        };
    }
    if delta < 3600 {
        format!("In {}:{:02}", delta / 60, delta % 60)
    } else if delta < 86400 {
        format!("In {} hr {} min", delta / 3600, (delta % 3600) / 60)
    } else {
        format!("In {}d {}hr", delta / 86400, (delta % 86400) / 3600)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn next_meeting_skips_finished_and_all_day_events() {
        let mut calendar = Calendar::new(
            std::env::temp_dir().join(format!("notch-calendar-next-{}", std::process::id())),
            egui::Context::default(),
        );
        let event = |title: &str, start, end, all_day| Event {
            uid: title.into(),
            title: title.into(),
            location: String::new(),
            start,
            end,
            all_day,
            join: None,
            source: 1,
        };
        calendar.view.events = vec![
            event("Finished", 0, 100, false),
            event("All day", 0, 999, true),
            event("Current", 80, 150, false),
            event("Next", 160, 200, false),
        ];
        assert_eq!(calendar.next_meeting(100).unwrap().title, "Current");
        assert_eq!(calendar.next_meeting(150).unwrap().title, "Next");
    }
    #[test]
    fn subscriptions_require_https_and_never_embed_sign_in() {
        assert_eq!(
            subscription_url("webcal://example.com/private.ics").unwrap(),
            "https://example.com/private.ics"
        );
        for s in [
            "file:///x",
            "http://example.com/x",
            "https://user:pass@example.com/x",
            "javascript:alert(1)",
        ] {
            assert!(subscription_url(s).is_err());
        }
    }
    #[test]
    fn private_links_are_kept_separate_from_encrypted_calendar_data() {
        let root =
            std::env::temp_dir().join(format!("notch-calendar-privacy-{}", std::process::id()));
        let data = Data {
            feeds: vec![Feed {
                id: 1,
                name: "Work".into(),
                raw: "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nEND:VCALENDAR\r\n".into(),
                subscription: true,
                updated: 0,
                etag: String::new(),
                modified: String::new(),
            }],
        };
        save(&root, &data).unwrap();
        set_secret(&root, 1, "https://example.com/private-secret.ics").unwrap();
        assert_eq!(load(&root).unwrap().feeds[0].name, "Work");
        assert!(
            !serde_json::to_string(&load(&root).unwrap())
                .unwrap()
                .contains("private-secret")
        );
        assert_eq!(
            secret(&root, 1).unwrap().as_str(),
            "https://example.com/private-secret.ics"
        );
        std::fs::remove_dir_all(root).unwrap();
    }
}
