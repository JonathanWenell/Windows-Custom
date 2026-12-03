use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Instant,
};
use zeroize::Zeroize;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Provider {
    #[default]
    Codex,
    Claude,
    OpenRouter,
    Local,
}
impl Provider {
    pub const ALL: [Self; 4] = [Self::Codex, Self::Claude, Self::OpenRouter, Self::Local];
    pub fn label(self) -> &'static str {
        match self {
            Self::Codex => "ChatGPT",
            Self::Claude => "Claude",
            Self::OpenRouter => "OpenRouter",
            Self::Local => "Local model",
        }
    }
    pub fn index(self) -> usize {
        match self {
            Self::Codex => 0,
            Self::Claude => 1,
            Self::OpenRouter => 2,
            Self::Local => 3,
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LocalApi {
    #[default]
    Ollama,
    OpenAi,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub provider: Provider,
    pub codex_path: String,
    pub claude_path: String,
    pub codex_model: String,
    pub claude_model: String,
    pub openrouter_model: String,
    pub local_model: String,
    pub local_url: String,
    pub local_api: LocalApi,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            provider: Provider::Codex,
            codex_path: String::new(),
            claude_path: String::new(),
            codex_model: String::new(),
            claude_model: String::new(),
            openrouter_model: "openrouter/auto".into(),
            local_model: String::new(),
            local_url: "http://127.0.0.1:11434".into(),
            local_api: LocalApi::Ollama,
        }
    }
}
impl Preferences {
    pub fn normalize(&mut self) {
        for value in [
            &mut self.codex_model,
            &mut self.claude_model,
            &mut self.openrouter_model,
            &mut self.local_model,
        ] {
            *value = value
                .chars()
                .filter(|c| !c.is_control())
                .take(200)
                .collect();
        }
        self.local_url = self
            .local_url
            .chars()
            .filter(|c| !c.is_control())
            .take(512)
            .collect();
        self.codex_path = self.codex_path.chars().take(4096).collect();
        self.claude_path = self.claude_path.chars().take(4096).collect();
    }
    pub fn model(&self) -> &str {
        match self.provider {
            Provider::Codex => &self.codex_model,
            Provider::Claude => &self.claude_model,
            Provider::OpenRouter => &self.openrouter_model,
            Provider::Local => &self.local_model,
        }
    }
}
#[derive(Clone, Serialize)]
pub struct Message {
    pub role: &'static str,
    pub content: String,
}
#[derive(Default, Clone, Debug)]
pub struct Usage {
    pub input: u64,
    pub output: u64,
    pub cached: u64,
    pub cost: Option<f64>,
}
#[derive(Default, Clone, Debug)]
pub struct Limit {
    pub label: String,
    pub used: Option<f32>,
    pub remaining: Option<f64>,
    pub total: Option<f64>,
    pub resets: Option<i64>,
}
#[derive(Default, Clone, Debug)]
pub struct Account {
    pub status: String,
    pub limits: Vec<Limit>,
    pub source: String,
    pub observed: Option<i64>,
    pub ready: Option<bool>,
    pub plan: String,
    pub engine: String,
    pub days: Vec<Daily>,
    pub lifetime_tokens: Option<u64>,
    pub streak: Option<u64>,
    pub reset_credits: Option<u64>,
    pub reset_expiry: Option<i64>,
}
#[derive(Default, Clone, Debug)]
pub struct Daily {
    pub date: String,
    pub tokens: u64,
}
#[derive(Default, Clone)]
pub struct ModelUsage {
    pub model: String,
    pub tokens: u64,
    pub requests: u64,
    pub cost: Option<f64>,
}
#[derive(Default, Clone)]
pub struct Metrics {
    pub models: Vec<ModelUsage>,
    pub days: Vec<Daily>,
    pub reports: u64,
}
impl Metrics {
    fn record(&mut self, model: &str, usage: &Usage) {
        self.reports = self.reports.saturating_add(1);
        let tokens = usage.input.saturating_add(usage.output);
        let model = if model.is_empty() {
            "Provider default"
        } else {
            model
        };
        if !self.models.iter().any(|m| m.model == model) && self.models.len() < 64 {
            self.models.push(ModelUsage {
                model: model.into(),
                ..Default::default()
            });
        }
        if let Some(m) = self.models.iter_mut().find(|m| m.model == model) {
            m.tokens = m.tokens.saturating_add(tokens);
            m.requests = m.requests.saturating_add(1);
            if let Some(c) = usage.cost {
                m.cost = Some(m.cost.unwrap_or(0.0) + c);
            }
        }
        let date = chrono::Local::now().format("%Y-%m-%d").to_string();
        if let Some(d) = self.days.iter_mut().find(|d| d.date == date) {
            d.tokens = d.tokens.saturating_add(tokens);
        } else {
            self.days.push(Daily { date, tokens });
        }
        if self.days.len() > 91 {
            self.days.remove(0);
        }
    }
}
#[derive(Default)]
pub struct Conversation {
    pub messages: Vec<Message>,
    pub usage: Usage,
    pub account: Account,
    pub draft: String,
    pub error: String,
    pub models: Vec<String>,
    pub metrics: Metrics,
}
#[derive(Clone, Copy, Default, PartialEq)]
pub enum Page {
    #[default]
    Chat,
    Usage,
    Connections,
}
pub enum Event {
    Delta(String),
    Replace(String),
    Usage(Usage),
    Account(Account),
    Models(Vec<String>),
    Finished(Result<(), String>),
}
pub struct Sink {
    pub(crate) tx: mpsc::Sender<Event>,
    pub(crate) ctx: egui::Context,
    pub cancel: Arc<AtomicBool>,
}
impl Sink {
    pub fn send(&self, event: Event) {
        let _ = self.tx.send(event);
        self.ctx.request_repaint();
    }
    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}
struct Work {
    provider: Provider,
    rx: mpsc::Receiver<Event>,
    cancel: Arc<AtomicBool>,
    chat: bool,
    started: Instant,
    model: String,
}
pub struct Panel {
    pub root: PathBuf,
    pub conversations: [Conversation; 4],
    pub page: Page,
    pub key_input: String,
    pub connection_note: String,
    pub key_saved: bool,
    pub focus_draft: bool,
    pub checked: [bool; 4],
    work: Option<Work>,
}
impl Panel {
    pub fn new(root: PathBuf) -> Self {
        let key_saved = root.join("Connections/openrouter.key.enc").is_file();
        Self {
            root,
            conversations: std::array::from_fn(|_| Conversation::default()),
            page: Page::Usage,
            key_input: String::new(),
            connection_note: String::new(),
            key_saved,
            focus_draft: false,
            checked: [false; 4],
            work: None,
        }
    }
    pub fn busy(&self) -> bool {
        self.work.is_some()
    }
    pub fn provider_changed(&mut self) {
        self.connection_note.clear();
        self.key_input.zeroize();
    }
    pub fn generating(&self) -> bool {
        self.work.as_ref().is_some_and(|w| w.chat)
    }
    pub fn stopping(&self) -> bool {
        self.work
            .as_ref()
            .is_some_and(|w| w.cancel.load(Ordering::Relaxed))
    }
    pub fn cancel(&mut self) {
        if let Some(work) = &self.work {
            work.cancel.store(true, Ordering::Relaxed);
        }
    }
    fn start(&mut self, prefs: Preferences, ctx: egui::Context, chat: bool) -> Option<Sink> {
        if self.busy() {
            return None;
        }
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        self.work = Some(Work {
            provider: prefs.provider,
            rx,
            cancel: cancel.clone(),
            chat,
            started: Instant::now(),
            model: prefs.model().to_owned(),
        });
        self.conversations[prefs.provider.index()].error.clear();
        Some(Sink { tx, ctx, cancel })
    }
    pub fn poll(&mut self, _ctx: &egui::Context) {
        let mut done = false;
        if let Some(work) = &self.work {
            let session = &mut self.conversations[work.provider.index()];
            for _ in 0..256 {
                match work.rx.try_recv() {
                    Ok(Event::Delta(text)) => {
                        if let Some(last) = session
                            .messages
                            .last_mut()
                            .filter(|m| m.role == "assistant")
                        {
                            if last.content.len() + text.len() <= 256 * 1024 {
                                last.content.push_str(&text);
                            } else {
                                work.cancel.store(true, Ordering::Relaxed);
                                session.error="Response reached the size limit. Start a new chat to continue.".into();
                            }
                        }
                    }
                    Ok(Event::Replace(text)) => {
                        if let Some(last) = session
                            .messages
                            .last_mut()
                            .filter(|m| m.role == "assistant")
                        {
                            last.content = text.chars().take(128 * 1024).collect();
                        }
                    }
                    Ok(Event::Usage(usage)) => {
                        session.metrics.record(&work.model, &usage);
                        session.usage.input = session.usage.input.saturating_add(usage.input);
                        session.usage.output = session.usage.output.saturating_add(usage.output);
                        session.usage.cached = session.usage.cached.saturating_add(usage.cached);
                        if let Some(cost) = usage.cost {
                            session.usage.cost = Some(session.usage.cost.unwrap_or(0.0) + cost);
                        }
                    }
                    Ok(Event::Account(account)) => session.account = account,
                    Ok(Event::Models(models)) => session.models = models,
                    Ok(Event::Finished(result)) => {
                        if result.is_ok() && work.chat {
                            session.account.ready = Some(true);
                            if session.account.status.is_empty() {
                                session.account.status =
                                    format!("{} connected", work.provider.label());
                            }
                        }
                        if let Err(error) = result {
                            session.error = error;
                            if !work.chat {
                                session.account.ready = Some(false);
                            }
                        }
                        if work.cancel.load(Ordering::Relaxed) {
                            session.error = "Stopped. The partial reply is kept.".into();
                        }
                        done = true;
                        break;
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        session.error = "The provider connection ended. Try reconnecting.".into();
                        done = true;
                        break;
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                }
            }
            if work.started.elapsed().as_secs() > 300 {
                work.cancel.store(true, Ordering::Relaxed);
            }
        }
        if done {
            self.work = None;
        }
    }
    pub fn send_chat(&mut self, prefs: &Preferences, ctx: egui::Context) {
        if self.busy() {
            return;
        }
        if prefs.provider == Provider::Local && prefs.local_model.trim().is_empty() {
            self.conversations[3].error = "Choose a model from your local server first.".into();
            self.page = Page::Connections;
            return;
        }
        let session = &mut self.conversations[prefs.provider.index()];
        let draft = session.draft.trim().to_owned();
        if draft.is_empty() {
            return;
        }
        if draft.len() > 32 * 1024 {
            session.error = "Keep messages below 32 KB.".into();
            return;
        }
        session.draft.clear();
        session.messages.push(Message {
            role: "user",
            content: draft,
        });
        let messages = bounded_history(&session.messages);
        session.messages.push(Message {
            role: "assistant",
            content: String::new(),
        });
        let prefs = prefs.clone();
        let root = self.root.clone();
        let Some(sink) = self.start(prefs.clone(), ctx, true) else {
            return;
        };
        std::thread::spawn(move || {
            let result = match prefs.provider {
                Provider::Codex | Provider::Claude => {
                    crate::ai_cli::chat(&prefs, &root, &messages, &sink)
                }
                Provider::OpenRouter | Provider::Local => {
                    crate::ai_http::chat(&prefs, &root, &messages, &sink)
                }
            };
            sink.send(Event::Finished(result));
        });
    }
    pub fn refresh(&mut self, prefs: &Preferences, ctx: egui::Context) {
        self.checked[prefs.provider.index()] = true;
        let prefs = prefs.clone();
        let root = self.root.clone();
        let Some(sink) = self.start(prefs.clone(), ctx, false) else {
            return;
        };
        std::thread::spawn(move || {
            let result = match prefs.provider {
                Provider::Codex | Provider::Claude => crate::ai_cli::account(&prefs, &root, &sink),
                Provider::OpenRouter | Provider::Local => {
                    crate::ai_http::account(&prefs, &root, &sink)
                }
            };
            sink.send(Event::Finished(result));
        });
    }
    pub fn save_key(&mut self) -> Result<(), String> {
        let key = self.key_input.trim();
        if key.is_empty() || key.len() > 1024 || key.chars().any(|c| c.is_control()) {
            return Err("Enter a valid OpenRouter API key.".into());
        }
        let path = self.root.join("Connections");
        std::fs::create_dir_all(&path).map_err(|_| "Couldn't create the connection folder.")?;
        let encrypted = crate::platform::protect(key.as_bytes())
            .map_err(|_| "Windows couldn't protect this API key.")?;
        crate::store::atomic_write(&path.join("openrouter.key.enc"), &encrypted)?;
        self.key_input.zeroize();
        self.key_saved = true;
        self.connection_note = "Key saved for your Windows user.".into();
        Ok(())
    }
    pub fn remove_key(&mut self) -> Result<(), String> {
        match std::fs::remove_file(self.root.join("Connections/openrouter.key.enc")) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err("Couldn't remove the saved key.".into()),
        }
        self.key_input.zeroize();
        self.key_saved = false;
        self.connection_note = "Saved key removed.".into();
        Ok(())
    }
}
impl Drop for Panel {
    fn drop(&mut self) {
        self.cancel();
        self.key_input.zeroize();
    }
}
pub fn bounded_history(messages: &[Message]) -> Vec<Message> {
    let mut total = 0;
    let mut result = Vec::new();
    for message in messages.iter().rev().take(40) {
        if total + message.content.len() > 64 * 1024 {
            break;
        }
        total += message.content.len();
        result.push(message.clone());
    }
    result.reverse();
    result
}
pub fn read_key(root: &std::path::Path) -> Result<zeroize::Zeroizing<String>, String> {
    let bytes = std::fs::read(root.join("Connections/openrouter.key.enc"))
        .map_err(|_| "Add an OpenRouter API key in Connections.")?;
    let plain = zeroize::Zeroizing::new(
        crate::platform::unprotect(&bytes)
            .map_err(|_| "Reconnect OpenRouter. This key can't be opened by your Windows user.")?,
    );
    String::from_utf8(plain.to_vec())
        .map(zeroize::Zeroizing::new)
        .map_err(|_| "The saved key is invalid. Add it again.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn provider_switch_clears_transient_key_text_but_keeps_each_providers_models_and_usage() {
        let mut p = Panel::new(PathBuf::new());
        p.key_input = "fixture-key".into();
        p.connection_note = "Old provider note".into();
        p.conversations[0].models = vec!["codex-model".into()];
        p.conversations[3].models = vec!["local-model".into()];
        p.conversations[0].metrics.record(
            "codex-model",
            &Usage {
                input: 10,
                output: 3,
                ..Default::default()
            },
        );
        p.provider_changed();
        assert!(p.key_input.is_empty() && p.connection_note.is_empty());
        assert_eq!(p.conversations[3].models, vec!["local-model"]);
        assert_eq!(p.conversations[0].metrics.models[0].tokens, 13);
        assert_eq!(p.conversations[3].metrics.reports, 0);
    }
    #[test]
    fn local_model_selection_is_required_without_losing_the_draft() {
        let mut p = Panel::new(PathBuf::new());
        p.conversations[3].draft = "Keep this draft".into();
        let mut prefs = Preferences::default();
        prefs.provider = Provider::Local;
        p.send_chat(&prefs, egui::Context::default());
        assert!(!p.busy());
        assert_eq!(p.conversations[3].draft, "Keep this draft");
        assert!(p.conversations[3].messages.is_empty());
        assert!(p.page == Page::Connections);
    }
    #[test]
    fn saved_openrouter_key_is_encrypted_and_not_kept_in_the_input() {
        let root = std::env::temp_dir().join(format!(
            "notch-key-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut panel = Panel::new(root.clone());
        panel.key_input = "sk-or-v1-fixture-only-not-a-real-key".into();
        panel.save_key().unwrap();
        assert!(panel.key_input.is_empty());
        let bytes = std::fs::read(root.join("Connections/openrouter.key.enc")).unwrap();
        assert!(!bytes.windows(12).any(|w| w == b"sk-or-v1-fixt"));
        assert_eq!(
            read_key(&root).unwrap().as_str(),
            "sk-or-v1-fixture-only-not-a-real-key"
        );
        panel.remove_key().unwrap();
        assert!(read_key(&root).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn history_is_bounded_and_keeps_recent_roles_in_order() {
        let input: Vec<_> = (0..60)
            .map(|i| Message {
                role: if i % 2 == 0 { "user" } else { "assistant" },
                content: format!("message {i}"),
            })
            .collect();
        let output = bounded_history(&input);
        assert_eq!(output.len(), 40);
        assert_eq!(output[0].content, "message 20");
        assert_eq!(output[39].content, "message 59");
        let large: Vec<_> = (0..8)
            .map(|_| Message {
                role: "user",
                content: "x".repeat(16 * 1024),
            })
            .collect();
        assert_eq!(bounded_history(&large).len(), 4);
    }
    #[test]
    fn replies_and_usage_route_to_the_provider_that_started_the_request() {
        let mut panel = Panel::new(PathBuf::new());
        let prefs = Preferences::default();
        panel.conversations[0].messages.push(Message {
            role: "assistant",
            content: String::new(),
        });
        let sink = panel.start(prefs, egui::Context::default(), true).unwrap();
        sink.send(Event::Delta("hello".into()));
        sink.send(Event::Finished(Ok(())));
        panel.poll(&egui::Context::default());
        assert_eq!(panel.conversations[0].messages[0].content, "hello");
        assert!(panel.conversations[1].messages.is_empty());
        assert!(!panel.busy());
    }
    #[test]
    fn cancellation_keeps_partial_text_and_does_not_claim_success() {
        let mut panel = Panel::new(PathBuf::new());
        panel.conversations[0].messages.push(Message {
            role: "assistant",
            content: String::new(),
        });
        let sink = panel
            .start(Preferences::default(), egui::Context::default(), true)
            .unwrap();
        sink.send(Event::Delta("partial".into()));
        panel.cancel();
        sink.send(Event::Finished(Ok(())));
        panel.poll(&egui::Context::default());
        assert_eq!(panel.conversations[0].messages[0].content, "partial");
        assert!(panel.conversations[0].error.contains("Stopped"));
    }
}
