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
pub const RESPONSE_STYLE: &str = "Use clear Markdown when it helps: short paragraphs, bullet or numbered lists for parallel points, bold key terms, fenced code blocks with a language, and labelled links when available. Keep simple answers simple, avoid decorative headings and repeated summaries, and follow the user's requested format.";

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
    pub chat_text_size: u8,
    pub codex_effort: String,
    pub claude_effort: String,
    pub openrouter_effort: String,
    pub history_limit: usize,
    #[serde(skip)]
    pub scope_thread: Option<String>,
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
            chat_text_size: 15,
            codex_effort: String::new(),
            claude_effort: String::new(),
            openrouter_effort: String::new(),
            history_limit: 20,
            scope_thread: None,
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
        self.chat_text_size = self.chat_text_size.clamp(13, 18);
        self.history_limit = self.history_limit.clamp(1, 100);
        for effort in [
            &mut self.codex_effort,
            &mut self.claude_effort,
            &mut self.openrouter_effort,
        ] {
            if effort.len() > 32
                || !effort
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
            {
                effort.clear();
            }
        }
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
    pub fn effort(&self) -> &str {
        match self.provider {
            Provider::Codex => &self.codex_effort,
            Provider::Claude => &self.claude_effort,
            Provider::OpenRouter => &self.openrouter_effort,
            Provider::Local => "",
        }
    }
    pub fn set_model(&mut self, model: String) {
        if self.model() == model {
            return;
        }
        match self.provider {
            Provider::Codex => {
                self.codex_model = model;
                self.codex_effort.clear();
            }
            Provider::Claude => {
                self.claude_model = model;
                self.claude_effort.clear();
            }
            Provider::OpenRouter => {
                self.openrouter_model = model;
                self.openrouter_effort.clear();
            }
            Provider::Local => self.local_model = model,
        }
    }
}
#[derive(Clone, Serialize)]
pub struct Message {
    pub role: &'static str,
    pub content: String,
}
#[derive(Default, Clone, Debug, Serialize, Deserialize)]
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
    pub chats: Vec<ChatUsage>,
    pub selected_chat: Option<ChatUsage>,
    pub data_note: String,
    pub reported_spend: Option<f64>,
    pub spend_scope: String,
}
#[derive(Default, Clone, Debug)]
pub struct UsageGroup {
    pub model: String,
    pub input: u64,
    pub cached: u64,
    pub cache_write: u64,
    pub cache_write_1h: u64,
    pub output: u64,
    pub speed: String,
    pub long_context: Option<bool>,
    pub cache_write_12h: u64,
    pub cache_write_known: bool,
    pub cache_ttl_known: bool,
}
#[derive(Default, Clone, Debug)]
pub struct ChatUsage {
    pub id: String,
    pub title: String,
    pub project: String,
    pub model: String,
    pub estimated_usd: Option<f64>,
    pub native_usd: Option<f64>,
    pub groups: Vec<UsageGroup>,
    pub incomplete: bool,
}
#[derive(Default, Clone)]
pub struct ModelOption {
    pub id: String,
    pub default: bool,
    pub efforts: Vec<String>,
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
#[derive(Default, Clone)]
pub struct Conversation {
    pub messages: Vec<Message>,
    pub usage: Usage,
    pub account: Account,
    pub draft: String,
    pub error: String,
    pub models: Vec<String>,
    pub metrics: Metrics,
    pub capabilities: Vec<ModelOption>,
}
#[derive(Clone, Copy, Default, PartialEq)]
pub enum Page {
    #[default]
    Chat,
    Usage,
    Connections,
    Archives,
}
pub enum Event {
    Delta(String),
    Replace(String),
    Usage(Usage),
    Account(Account),
    Models(Vec<String>),
    Capabilities(Vec<ModelOption>),
    ResetOutcome(String),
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
pub enum LocalEvent {
    Scanned(Provider, Result<Vec<crate::ai_local::LocalChat>, String>),
    Loaded(Result<crate::ai_local::Loaded, String>),
    Updated(
        Provider,
        String,
        Result<Option<crate::ai_local::Loaded>, String>,
    ),
}
pub struct Panel {
    pub tools: crate::ai_tools::Tools,
    pub library: [Vec<crate::ai_local::LocalChat>; 4],
    pub library_checked: [bool; 4],
    pub library_error: String,
    pub local_view: Option<Arc<crate::ai_local::Loaded>>,
    pub local_pending: Option<Arc<crate::ai_local::Loaded>>,
    pub local_jump_latest: bool,
    local_next_check: Instant,
    pub sidebar_open: bool,
    pub sidebar_narrow_open: bool,
    pub sidebar_pc: bool,
    pub sidebar_query: String,
    local_rx: Option<mpsc::Receiver<LocalEvent>>,
    archive_rx: Option<mpsc::Receiver<Result<Vec<crate::ai_archive::ArchivedChat>, String>>>,
    archive_clear: Option<usize>,
    pub login: Option<(std::process::Child, Preferences)>,
    pub root: PathBuf,
    pub conversations: [Conversation; 4],
    pub page: Page,
    pub key_input: String,
    pub connection_note: String,
    pub key_saved: bool,
    pub focus_draft: bool,
    pub checked: [bool; 4],
    pub refreshes: crate::ai_refresh::Refreshes,
    pub overview_checked: bool,
    pub overview_provider: Option<Provider>,
    pub overview_notch: bool,
    pub overview_archive: Option<u64>,
    pub reset_review: bool,
    pub reset_key: Option<String>,
    pub archives: Vec<crate::ai_archive::ArchivedChat>,
    pub archive_error: String,
    archive_read_only: bool,
    pub archive_view: Option<u64>,
    pub archive_cache: Option<Arc<crate::ai_archive::ArchivedChat>>,
    work: Option<Work>,
}
impl Panel {
    pub fn new(root: PathBuf) -> Self {
        let key_saved = root.join("Connections/openrouter.key.enc").is_file();
        let (archives, archive_error, archive_read_only) = match crate::ai_archive::load(&root) {
            Ok(chats) => (chats, String::new(), false),
            Err(e) => (Vec::new(), e, true),
        };
        Self {
            root: root.clone(),
            tools: Default::default(),
            library: std::array::from_fn(|_| vec![]),
            library_checked: [false; 4],
            library_error: String::new(),
            local_view: None,
            local_pending: None,
            local_jump_latest: false,
            local_next_check: Instant::now(),
            sidebar_open: true,
            sidebar_narrow_open: false,
            sidebar_pc: false,
            sidebar_query: String::new(),
            local_rx: None,
            conversations: std::array::from_fn(|_| Conversation::default()),
            page: Page::Chat,
            key_input: String::new(),
            connection_note: String::new(),
            key_saved,
            focus_draft: false,
            checked: [false; 4],
            refreshes: Default::default(),
            overview_checked: false,
            overview_provider: None,
            overview_notch: false,
            overview_archive: None,
            reset_review: false,
            reset_key: std::fs::read_to_string(root.join("AI/reset-pending.txt"))
                .ok()
                .filter(|s| s.len() < 200),
            archives,
            archive_error,
            archive_read_only,
            archive_view: None,
            archive_cache: None,
            archive_rx: None,
            archive_clear: None,
            login: None,
            work: None,
        }
    }
    pub fn cancel_local(&mut self) {
        self.local_rx = None;
        self.local_pending = None;
    }
    pub fn local_busy(&self) -> bool {
        self.local_rx.is_some()
    }
    pub fn scan_local(&mut self, provider: Provider, ctx: egui::Context) {
        if self.local_busy() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.local_rx = Some(rx);
        self.library_error.clear();
        std::thread::spawn(move || {
            let value = crate::ai_local::scan(provider);
            let _ = tx.send(LocalEvent::Scanned(provider, value));
            ctx.request_repaint();
        });
    }
    pub fn open_local(&mut self, chat: crate::ai_local::LocalChat, ctx: egui::Context) {
        self.cancel_local();
        let (tx, rx) = mpsc::channel();
        self.local_rx = Some(rx);
        self.library_error.clear();
        std::thread::spawn(move || {
            let _ = tx.send(LocalEvent::Loaded(crate::ai_local::load(chat)));
            ctx.request_repaint();
        });
    }
    fn following_local(ctx: &egui::Context) -> bool {
        ctx.data(|d| d.get_temp::<bool>(egui::Id::new("ai-scroll-at-bottom")))
            .unwrap_or(true)
            && !ctx.input(|i| i.pointer.any_down())
            && !egui::text_selection::LabelSelectionState::load(ctx).has_selection()
    }
    pub fn show_latest_local(&mut self, ctx: &egui::Context) {
        if let Some(view) = self.local_pending.take() {
            self.local_view = Some(view);
            self.local_jump_latest = true;
            ctx.request_repaint();
        }
    }
    pub fn sync_local(&mut self, ctx: egui::Context) {
        if self.local_pending.is_some() && Self::following_local(&ctx) {
            self.show_latest_local(&ctx);
        }
        ctx.request_repaint_after(std::time::Duration::from_secs(2));
        if self.local_busy() || Instant::now() < self.local_next_check {
            return;
        }
        let Some(view) = self
            .local_pending
            .clone()
            .or_else(|| self.local_view.clone())
        else {
            return;
        };
        self.local_next_check = Instant::now() + std::time::Duration::from_secs(2);
        let (tx, rx) = mpsc::channel();
        self.local_rx = Some(rx);
        std::thread::spawn(move || {
            let provider = view.chat.provider;
            let id = view.chat.id.clone();
            let result = crate::ai_transcript::refresh(&view);
            let _ = tx.send(LocalEvent::Updated(provider, id, result));
            ctx.request_repaint();
        });
    }
    pub fn busy(&self) -> bool {
        self.work.is_some() || self.tools.compare.busy()
    }
    pub fn import_export(&mut self, path: PathBuf, ctx: egui::Context) {
        if self.archive_busy() || self.archive_read_only {
            return;
        }
        let mut existing = self.archives.clone();
        let root = self.root.clone();
        let (tx, rx) = mpsc::channel();
        self.archive_rx = Some(rx);
        self.archive_clear = None;
        std::thread::spawn(move || {
            let result = crate::ai_import::read(&path).and_then(|mut incoming| {
                incoming.append(&mut existing);
                crate::ai_archive::save(&root, &incoming)?;
                Ok(incoming)
            });
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }
    pub fn archive_writable(&self) -> bool {
        !self.archive_read_only && !self.archive_busy()
    }
    pub fn archive_busy(&self) -> bool {
        self.archive_rx.is_some()
    }
    pub(crate) fn save_archives(
        &mut self,
        chats: Vec<crate::ai_archive::ArchivedChat>,
        ctx: egui::Context,
    ) {
        let root = self.root.clone();
        let (tx, rx) = mpsc::channel();
        self.archive_rx = Some(rx);
        std::thread::spawn(move || {
            let result = crate::ai_archive::save(&root, &chats).map(|_| chats);
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }
    pub fn archive_current(&mut self, prefs: &Preferences, ctx: egui::Context) {
        if self.archive_read_only {
            return;
        }
        if self.busy() || self.archive_busy() {
            return;
        }
        let s = &self.conversations[prefs.provider.index()];
        if s.messages.is_empty() && s.draft.is_empty() {
            return;
        }
        let now = chrono::Utc::now();
        let id = now.timestamp_micros().max(0) as u64;
        let title = format!(
            "{}{}",
            crate::ai_titles::current(&s.messages),
            if self.tools.pending.is_some() {
                " · Earlier version"
            } else {
                ""
            }
        );
        let effort: &str = match prefs.provider {
            Provider::Codex => &prefs.codex_effort,
            Provider::Claude => &prefs.claude_effort,
            Provider::OpenRouter => &prefs.openrouter_effort,
            _ => "",
        };
        let chat = crate::ai_archive::ArchivedChat {
            id,
            provider: prefs.provider,
            title,
            model: prefs.model().into(),
            effort: effort.into(),
            created: now.timestamp(),
            messages: s
                .messages
                .iter()
                .map(|m| crate::ai_archive::SavedMessage {
                    role: m.role.into(),
                    content: m.content.clone(),
                })
                .collect(),
            draft: s.draft.clone(),
            usage: s.usage.clone(),
        };
        let mut chats = self.archives.clone();
        chats.insert(0, chat);
        self.archive_clear = Some(prefs.provider.index());
        self.save_archives(chats, ctx);
    }
    pub fn delete_archive(&mut self, id: u64, ctx: egui::Context) {
        if self.archive_read_only {
            return;
        }
        if self.archive_busy() {
            return;
        }
        let chats = self
            .archives
            .iter()
            .filter(|c| c.id != id)
            .cloned()
            .collect();
        self.save_archives(chats, ctx);
        self.archive_view = None;
    }
    pub fn sign_in(&mut self, prefs: &Preferences) {
        match crate::ai_cli::login(prefs) {
            Ok(child) => {
                self.login = Some((child, prefs.clone()));
                self.connection_note =
                    "Finish sign-in; the connection will refresh automatically.".into();
            }
            Err(e) => self.connection_note = e,
        }
    }
    pub fn use_reset(&mut self, prefs: &Preferences, ctx: egui::Context) {
        if self.busy() {
            return;
        }
        let key = self
            .reset_key
            .get_or_insert_with(|| {
                format!(
                    "notch-{}-{}",
                    std::process::id(),
                    chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
                )
            })
            .clone();
        let mut prefs = prefs.clone();
        prefs.scope_thread = None;
        let root = self.root.clone();
        let Some(sink) = self.start(prefs.clone(), ctx, false) else {
            return;
        };
        std::thread::spawn(move || {
            let result = crate::ai_codex::reset(&prefs, &root, &sink, &key);
            sink.send(Event::Finished(result));
        });
    }
    pub fn provider_changed(&mut self) {
        self.cancel_local();
        self.local_view = None;
        self.archive_view = None;
        self.sidebar_query.clear();
        self.connection_note.clear();
        self.key_input.zeroize();
    }
    pub fn generating(&self) -> bool {
        self.work.as_ref().is_some_and(|w| w.chat) || self.tools.compare.busy()
    }
    pub fn stopping(&self) -> bool {
        self.work
            .as_ref()
            .is_some_and(|w| w.cancel.load(Ordering::Relaxed))
    }
    pub fn cancel(&mut self) {
        self.tools.compare.cancel();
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
        for (provider, model, usage) in self.tools.compare.poll() {
            self.conversations[provider.index()]
                .metrics
                .record(&model, &usage);
        }
        for (provider, event) in self.refreshes.poll() {
            let session = &mut self.conversations[provider.index()];
            match event {
                Event::Account(account) => session.account = account,
                Event::Models(models) => session.models = models,
                Event::Capabilities(options) => session.capabilities = options,
                _ => {}
            }
        }
        if let Some(event) = self.local_rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.local_rx = None;
            match event {
                LocalEvent::Scanned(p, result) => {
                    self.library_checked[p.index()] = true;
                    match result {
                        Ok(chats) => {
                            let selected = self
                                .local_view
                                .as_ref()
                                .filter(|v| v.chat.provider == p)
                                .and_then(|v| chats.iter().find(|c| c.id == v.chat.id))
                                .cloned();
                            self.library[p.index()] = chats;
                            if let Some(chat) = selected {
                                self.open_local(chat, _ctx.clone());
                            }
                        }
                        Err(e) => self.library_error = e,
                    }
                }
                LocalEvent::Loaded(result) => match result {
                    Ok(chat) => {
                        self.local_view = Some(Arc::new(chat));
                        self.local_pending = None;
                        self.local_jump_latest = true;
                        self.local_next_check = Instant::now() + std::time::Duration::from_secs(2);
                        self.archive_view = None;
                    }
                    Err(e) => self.library_error = e,
                },
                LocalEvent::Updated(provider, id, result) => {
                    if self
                        .local_view
                        .as_ref()
                        .is_some_and(|v| v.chat.provider == provider && v.chat.id == id)
                    {
                        match result {
                            Ok(Some(next)) => {
                                let same =
                                    self.local_view.as_ref().is_some_and(|v| v.same_text(&next));
                                if same || Self::following_local(_ctx) {
                                    self.local_view = Some(Arc::new(next));
                                    self.local_pending = None;
                                } else {
                                    self.local_pending = Some(Arc::new(next));
                                }
                                self.library_error.clear();
                            }
                            Ok(None) => {
                                self.library_error.clear();
                            }
                            Err(error) => self.library_error = error,
                        }
                    }
                }
            }
        }
        if let Some(result) = self.archive_rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.archive_rx = None;
            match result {
                Ok(chats) => {
                    self.archives = chats;
                    if let Some(index) = self.archive_clear.take() {
                        let s = &mut self.conversations[index];
                        s.messages.clear();
                        s.draft.clear();
                        s.usage = Usage::default();
                    }
                    self.archive_error.clear();
                    if let Some(pending) = self.tools.pending.take() {
                        self.conversations[pending.prefs.provider.index()].messages =
                            pending.messages;
                        self.tools.edit = None;
                        self.start_reply(&pending.prefs, _ctx.clone());
                    }
                }
                Err(e) => {
                    self.archive_clear = None;
                    self.archive_error = e;
                    self.tools.pending = None;
                }
            }
        }
        let login_done = self.login.as_mut().and_then(|(child, prefs)| {
            child
                .try_wait()
                .ok()
                .flatten()
                .map(|status| (status.success(), prefs.clone()))
        });
        if let Some((ok, prefs)) = login_done {
            self.login = None;
            if ok {
                self.checked[prefs.provider.index()] = false;
                self.connection_note = "Sign-in finished. Reading your account…".into();
                if !self.busy() {
                    self.refresh(&prefs, _ctx.clone());
                }
            } else {
                self.connection_note = "Sign-in did not finish. You can try again.".into();
            }
        }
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
                    Ok(Event::Account(account)) => {
                        if work.chat && work.provider == Provider::Claude {
                            for limit in account.limits {
                                if let Some(old) = session
                                    .account
                                    .limits
                                    .iter_mut()
                                    .find(|l| l.label == limit.label)
                                {
                                    *old = limit;
                                } else {
                                    session.account.limits.push(limit);
                                }
                            }
                            session.account.observed = account.observed;
                        } else {
                            session.account = account;
                        }
                    }
                    Ok(Event::Models(models)) => session.models = models,
                    Ok(Event::Capabilities(models)) => session.capabilities = models,
                    Ok(Event::ResetOutcome(message)) => {
                        self.connection_note = message;
                        self.reset_review = false;
                        self.reset_key = None;
                    }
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
        if self.archive_busy() {
            return;
        }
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
        self.start_reply(prefs, ctx);
    }
    fn start_reply(&mut self, prefs: &Preferences, ctx: egui::Context) {
        let session = &mut self.conversations[prefs.provider.index()];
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
    pub fn branch_reply(
        &mut self,
        prefs: &Preferences,
        index: usize,
        replacement: Option<String>,
        ctx: egui::Context,
    ) {
        if self.busy() || !self.archive_writable() {
            return;
        }
        let session = &mut self.conversations[prefs.provider.index()];
        if session.messages.get(index).is_none_or(|m| m.role != "user") {
            return;
        }
        if prefs.provider == Provider::Local && prefs.model().trim().is_empty() {
            session.error = "Choose a local model first.".into();
            return;
        }
        let mut messages = session.messages[..=index].to_vec();
        if let Some(text) = replacement {
            if text.trim().is_empty() || text.len() > 32 * 1024 {
                session.error = "Keep messages between 1 character and 32 KB.".into();
                return;
            }
            messages[index].content = text.trim().to_owned();
        }
        // The original, including any unsent draft, must be saved before branching.
        self.tools.pending = Some(crate::ai_tools::Pending {
            prefs: prefs.clone(),
            messages,
        });
        self.archive_current(prefs, ctx);
        if self.archive_busy() {
            self.archive_clear = None;
        } else {
            self.tools.pending = None;
        }
    }
    pub fn refresh(&mut self, prefs: &Preferences, ctx: egui::Context) {
        self.checked[prefs.provider.index()] = true;
        // Scope is a presentation filter. A refresh must never replace the
        // account snapshot with metadata for just the selected conversation.
        let mut connection = prefs.clone();
        connection.scope_thread = None;
        self.refreshes.start(connection, self.root.clone(), ctx);
    }
    pub fn refresh_all(&mut self, prefs: &Preferences, ctx: egui::Context) {
        self.overview_checked = true;
        for provider in Provider::ALL {
            let mut connection = prefs.clone();
            connection.provider = provider;
            connection.scope_thread = None;
            connection.history_limit = 100;
            let configured = match provider {
                Provider::Codex | Provider::Claude => {
                    crate::ai_discovery::find(&connection).is_ok()
                }
                Provider::OpenRouter => self.key_saved,
                Provider::Local => {
                    self.conversations[3].account.ready == Some(true)
                        || !prefs.local_model.is_empty()
                        || self.checked[3]
                }
            };
            if configured {
                self.refresh(&connection, ctx.clone());
            }
        }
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
    #[test]
    fn edited_branch_sends_only_the_revised_context_and_keeps_the_draft() {
        use std::{io::{BufRead,BufReader,Read,Write},net::TcpListener};
        let listener=TcpListener::bind("127.0.0.1:0").unwrap();let port=listener.local_addr().unwrap().port();listener.set_nonblocking(true).unwrap();
        let server=std::thread::spawn(move||{
            let until=std::time::Instant::now()+std::time::Duration::from_secs(5);
            let mut socket=loop{match listener.accept(){Ok((s,_))=>break s,Err(e)if e.kind()==std::io::ErrorKind::WouldBlock=>{assert!(std::time::Instant::now()<until);std::thread::sleep(std::time::Duration::from_millis(5));},Err(e)=>panic!("{e}")}};
            // Windows can inherit FIONBIO from this nonblocking listener. The
            // accepted stream must block while a request arrives in fragments.
            socket.set_nonblocking(false).unwrap();
            socket.set_read_timeout(Some(std::time::Duration::from_secs(2))).unwrap();let mut reader=BufReader::new(socket.try_clone().unwrap());let mut headers=String::new();
            loop{let mut line=String::new();assert!(reader.read_line(&mut line).unwrap()>0,"Client closed before completing the request headers");if line=="\r\n"{break;}headers.push_str(&line);}
            let size=headers.lines().find_map(|l|l.to_ascii_lowercase().strip_prefix("content-length:").and_then(|v|v.trim().parse::<usize>().ok())).unwrap();
            let mut body=vec![0;size];reader.read_exact(&mut body).unwrap();let body:serde_json::Value=serde_json::from_slice(&body).unwrap();assert_eq!(body["messages"].as_array().unwrap().len(),2);assert_eq!(body["messages"][1]["content"],"Revised prompt");
            let reply="{\"message\":{\"content\":\"New reply\"},\"done\":true,\"prompt_eval_count\":3,\"eval_count\":2}\n";
            write!(socket,"HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",reply.len()).unwrap();
        });
        let root=std::env::temp_dir().join(format!("notch-branch-stream-{}",std::process::id()));let mut panel=super::Panel::new(root.clone());
        let prefs=super::Preferences{provider:super::Provider::Local,local_url:format!("http://127.0.0.1:{port}"),local_model:"fixture".into(),..Default::default()};
        panel.conversations[3].messages=vec![super::Message{role:"user",content:"Original".into()},super::Message{role:"assistant",content:"Original reply".into()}];panel.conversations[3].draft="Unsent next message".into();
        panel.branch_reply(&prefs,0,Some("Revised prompt".into()),egui::Context::default());
        let deadline=std::time::Instant::now()+std::time::Duration::from_secs(5);
        while panel.archive_busy()||panel.busy(){panel.poll(&egui::Context::default());assert!(std::time::Instant::now()<deadline);std::thread::sleep(std::time::Duration::from_millis(5));}
        server.join().unwrap();assert_eq!(panel.conversations[3].draft,"Unsent next message");assert_eq!(panel.conversations[3].messages[1].content,"New reply");assert_eq!(panel.archives[0].messages[1].content,"Original reply");assert_eq!(panel.archives[0].draft,"Unsent next message");std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn edits_save_the_original_and_do_not_touch_an_unsent_draft_before_success() {
        let root = std::env::temp_dir().join(format!("notch-branch-safe-{}", std::process::id()));
        let mut p = super::Panel::new(root.clone());
        let prefs = super::Preferences::default();
        p.conversations[0].messages = vec![
            super::Message {
                role: "user",
                content: "Original".into(),
            },
            super::Message {
                role: "assistant",
                content: "Original reply".into(),
            },
        ];
        p.conversations[0].draft = "Keep this draft".into();
        p.branch_reply(&prefs, 0, Some("Edited".into()), egui::Context::default());
        assert_eq!(p.conversations[0].messages[0].content, "Original");
        assert_eq!(p.conversations[0].draft, "Keep this draft");
        let pending = p.tools.pending.take().unwrap();
        assert_eq!(pending.messages.len(), 1);
        assert_eq!(pending.messages[0].content, "Edited");
        let saved = p
            .archive_rx
            .take()
            .unwrap()
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap()
            .unwrap();
        assert_eq!(saved[0].messages[1].content, "Original reply");
        assert_eq!(saved[0].draft, "Keep this draft");
        assert!(saved[0].title.contains("Earlier version"));
        assert_eq!(crate::ai_archive::load(&root).unwrap().len(), 1);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn failed_branch_save_never_replaces_messages_or_starts_a_request() {
        let root =
            std::env::temp_dir().join(format!("notch-branch-failure-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let mut p = super::Panel::new(root.clone());
        std::fs::write(root.join("AI"), "blocked directory fixture").unwrap();
        p.conversations[0].messages = vec![super::Message {
            role: "user",
            content: "Original".into(),
        }];
        p.conversations[0].draft = "Draft".into();
        p.branch_reply(
            &super::Preferences::default(),
            0,
            Some("Changed".into()),
            egui::Context::default(),
        );
        for _ in 0..100 {
            p.poll(&egui::Context::default());
            if !p.archive_busy() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(!p.busy());
        assert!(p.tools.pending.is_none());
        assert!(!p.archive_error.is_empty());
        assert_eq!(p.conversations[0].messages[0].content, "Original");
        assert_eq!(p.conversations[0].draft, "Draft");
        std::fs::remove_dir_all(root).unwrap();
    }
    use super::*;
    use std::time::Duration;
    #[test]
    fn local_updates_wait_for_a_reader_then_apply_on_show_latest() {
        let ctx = egui::Context::default();
        let mut panel = Panel::new(std::env::temp_dir().join("notch-pending-chat-fixture"));
        let chat = crate::ai_local::preview_chat(Provider::Codex, "fixture", "A conversation");
        panel.local_view = Some(Arc::new(crate::ai_local::Loaded::preview(
            chat.clone(),
            vec![Message {
                role: "assistant",
                content: "Old text".into(),
            }],
        )));
        ctx.data_mut(|d| d.insert_temp(egui::Id::new("ai-scroll-at-bottom"), false));
        let (tx, rx) = mpsc::channel();
        panel.local_rx = Some(rx);
        tx.send(LocalEvent::Updated(
            Provider::Codex,
            "fixture".into(),
            Ok(Some(crate::ai_local::Loaded::preview(
                chat,
                vec![Message {
                    role: "assistant",
                    content: "Latest text".into(),
                }],
            ))),
        ))
        .unwrap();
        panel.poll(&ctx);
        assert_eq!(
            panel.local_view.as_ref().unwrap().messages[0].content,
            "Old text"
        );
        assert!(panel.local_pending.is_some());
        panel.show_latest_local(&ctx);
        assert!(panel.local_pending.is_none());
        assert_eq!(
            panel.local_view.as_ref().unwrap().messages[0].content,
            "Latest text"
        );
        assert!(panel.local_jump_latest);
    }
    #[test]
    fn refreshing_the_library_reloads_the_open_conversation_without_switching_pages() {
        use std::io::Write;
        let root = std::env::temp_dir().join(format!(
            "notch-open-refresh-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("one.jsonl");
        let record = |id, text| {
            format!(
                "{}\n",
                serde_json::json!({"type":"response_item","payload":{"type":"message","id":id,"role":"assistant","content":[{"type":"output_text","text":text}]}})
            )
        };
        std::fs::write(&path, record("first", "Old text")).unwrap();
        let chat = crate::ai_local::test_chat(Provider::Codex, &root, &path);
        let mut panel = Panel::new(root.join("app"));
        panel.local_view = Some(Arc::new(crate::ai_local::load(chat.clone()).unwrap()));
        std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap()
            .write_all(record("second", "Latest text").as_bytes())
            .unwrap();
        let (tx, rx) = mpsc::channel();
        panel.local_rx = Some(rx);
        tx.send(LocalEvent::Scanned(Provider::Codex, Ok(vec![chat])))
            .unwrap();
        let ctx = egui::Context::default();
        panel.poll(&ctx);
        panel.page = Page::Connections;
        let until = Instant::now() + Duration::from_secs(3);
        while panel.local_busy() {
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(5));
            panel.poll(&ctx);
        }
        assert_eq!(
            panel
                .local_view
                .as_ref()
                .unwrap()
                .messages
                .last()
                .unwrap()
                .content,
            "Latest text"
        );
        assert!(panel.page == Page::Connections);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn streamed_claude_limits_preserve_the_existing_local_history() {
        let mut p = Panel::new(PathBuf::new());
        let mut prefs = Preferences::default();
        prefs.provider = Provider::Claude;
        p.conversations[1].account.chats = vec![ChatUsage {
            id: "one".into(),
            ..Default::default()
        }];
        let sink = p.start(prefs, egui::Context::default(), true).unwrap();
        sink.send(Event::Account(Account {
            limits: vec![Limit {
                label: "Weekly".into(),
                used: Some(20.0),
                ..Default::default()
            }],
            ..Default::default()
        }));
        sink.send(Event::Finished(Ok(())));
        p.poll(&egui::Context::default());
        assert_eq!(p.conversations[1].account.chats[0].id, "one");
        assert_eq!(p.conversations[1].account.limits[0].used, Some(20.0));
    }
    #[test]
    fn failed_export_import_preserves_the_archive_and_current_draft() {
        let root = std::env::temp_dir().join(format!(
            "notch-import-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap()
        ));
        std::fs::create_dir_all(&root).unwrap();
        crate::ai_archive::save(&root, &[]).unwrap();
        let before = std::fs::read(root.join("AI/chats.enc")).unwrap();
        let path = root.join("bad.json");
        std::fs::write(&path, b"not json").unwrap();
        let mut p = Panel::new(root.clone());
        p.conversations[0].draft = "Keep this draft".into();
        let ctx = egui::Context::default();
        p.import_export(path, ctx.clone());
        let start = Instant::now();
        while p.archive_busy() && start.elapsed() < Duration::from_secs(3) {
            p.poll(&ctx);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!p.archive_error.is_empty());
        assert_eq!(p.conversations[0].draft, "Keep this draft");
        assert_eq!(before, std::fs::read(root.join("AI/chats.enc")).unwrap());
        drop(p);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn archiving_commits_before_clearing_and_a_damaged_vault_is_not_overwritten() {
        let root = std::env::temp_dir().join(format!(
            "notch-panel-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap()
        ));
        let ctx = egui::Context::default();
        let prefs = Preferences::default();
        let mut panel = Panel::new(root.clone());
        panel.conversations[0].messages.push(Message {
            role: "user",
            content: "Archive fixture".into(),
        });
        panel.conversations[0].draft = "Unsent draft".into();
        panel.archive_current(&prefs, ctx.clone());
        assert!(panel.archive_busy());
        assert_eq!(panel.conversations[0].draft, "Unsent draft");
        let start = Instant::now();
        while panel.archive_busy() && start.elapsed() < Duration::from_secs(3) {
            panel.poll(&ctx);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(panel.archive_error.is_empty());
        assert_eq!(panel.archives.len(), 1);
        assert!(panel.conversations[0].messages.is_empty());
        assert_eq!(
            crate::ai_archive::load(&root).unwrap()[0].draft,
            "Unsent draft"
        );
        drop(panel);
        std::fs::write(root.join("AI/chats.enc"), b"damaged fixture").unwrap();
        let mut panel = Panel::new(root.clone());
        panel.conversations[0].draft = "Keep me".into();
        panel.archive_current(&prefs, ctx);
        assert!(!panel.archive_busy());
        assert!(!panel.archive_error.is_empty());
        assert_eq!(panel.conversations[0].draft, "Keep me");
        assert_eq!(
            std::fs::read(root.join("AI/chats.enc")).unwrap(),
            b"damaged fixture"
        );
        drop(panel);
        std::fs::remove_dir_all(root).unwrap();
    }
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
