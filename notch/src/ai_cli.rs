use crate::ai::*;
use serde_json::Value;
use std::os::windows::{io::AsRawHandle, process::CommandExt};
use std::{
    io::{BufReader, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

pub fn find(prefs: &Preferences) -> Result<PathBuf, String> {
    let (name, custom) = match prefs.provider {
        Provider::Codex => ("codex.exe", &prefs.codex_path),
        Provider::Claude => ("claude.exe", &prefs.claude_path),
        _ => return Err("This provider doesn't use a sign-in app.".into()),
    };
    if !custom.trim().is_empty() {
        let path = PathBuf::from(custom.trim());
        return if path.is_absolute()
            && path.is_file()
            && path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
        {
            Ok(path)
        } else {
            Err("Choose the installed provider's .exe file in Connections.".into())
        };
    }
    let mut paths: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).map(|p| p.join(name)).collect())
        .unwrap_or_default();
    if let Some(profile) = std::env::var_os("USERPROFILE") {
        paths.push(PathBuf::from(profile).join(".local/bin").join(name));
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        paths.push(
            PathBuf::from(appdata).join(
                "npm/node_modules/@openai/codex/vendor/x86_64-pc-windows-msvc/codex/codex.exe",
            ),
        );
    }
    paths.into_iter().find(|p| p.is_file()).ok_or_else(|| {
        format!(
            "Install {}'s command-line app, or choose its .exe in Connections.",
            prefs.provider.label()
        )
    })
}
struct Job(windows::Win32::Foundation::HANDLE);
impl Job {
    fn attach(child: &std::process::Child) -> Result<Self, String> {
        use windows::Win32::{Foundation::HANDLE, System::JobObjects::*};
        unsafe {
            let handle = CreateJobObjectW(None, None)
                .map_err(|_| "Couldn't create the provider process group.")?;
            let job = Self(handle);
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(
                handle,
                JobObjectExtendedLimitInformation,
                &limits as *const _ as _,
                std::mem::size_of_val(&limits) as u32,
            )
            .map_err(|_| "Couldn't protect the provider process lifecycle.")?;
            AssignProcessToJobObject(handle, HANDLE(child.as_raw_handle()))
                .map_err(|_| "Couldn't attach the provider process group.")?;
            Ok(job)
        }
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        unsafe {
            let _ = windows::Win32::Foundation::CloseHandle(self.0);
        }
    }
}
fn run(
    mut command: Command,
    prompt: Option<&str>,
    sink: &Sink,
    mut event: impl FnMut(Value),
) -> Result<(), String> {
    command
        .creation_flags(0x08000000)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = command
        .spawn()
        .map_err(|_| "Couldn't start the provider. Check the executable in Connections.")?;
    let _job = match Job::attach(&child) {
        Ok(job) => job,
        Err(error) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }
    };
    let stdout = child
        .stdout
        .take()
        .ok_or("Couldn't read the provider output.")?;
    let (tx, rx) = std::sync::mpsc::sync_channel(64);
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        loop {
            match crate::ai_http::read_line(&mut reader) {
                Ok(Some(line)) => {
                    if tx.send(Ok(line)).is_err() {
                        break;
                    }
                }
                Ok(None) => break,
                Err(error) => {
                    let _ = tx.send(Err(error));
                    break;
                }
            }
        }
    });
    if let Some(mut stdin) = child.stdin.take() {
        let prompt = prompt.map(str::to_owned);
        std::thread::spawn(move || {
            if let Some(prompt) = prompt {
                let _ = stdin.write_all(prompt.as_bytes());
            }
        });
    }
    let start = Instant::now();
    let mut multiline = String::new();
    loop {
        if sink.cancelled() || start.elapsed() > Duration::from_secs(240) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(if sink.cancelled() {
                "Stopped."
            } else {
                "The provider timed out. Try again."
            }
            .into());
        }
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(Ok(line)) => {
                if let Ok(value) = serde_json::from_str(&line) {
                    event(value);
                } else if multiline.len() + line.len() <= 64 * 1024 {
                    multiline.push_str(&line);
                }
            }
            Ok(Err(error)) => return Err(error),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
        }
    }
    if let Ok(value) = serde_json::from_str(&multiline) {
        event(value);
    }
    let status = loop {
        if let Some(status) = child
            .try_wait()
            .map_err(|_| "The provider ended unexpectedly.")?
        {
            break status;
        }
        if sink.cancelled() || start.elapsed() > Duration::from_secs(240) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("The provider was stopped or timed out.".into());
        }
        std::thread::sleep(Duration::from_millis(25));
    };
    if !status.success() {
        return Err("The provider couldn't complete this request. Check sign-in, model access and CLI version in Connections.".into());
    }
    Ok(())
}
pub fn chat(
    prefs: &Preferences,
    root: &Path,
    messages: &[Message],
    sink: &Sink,
) -> Result<(), String> {
    let scratch = root.join("AI/Workspace");
    std::fs::create_dir_all(&scratch).map_err(|_| "Couldn't create the chat workspace.")?;
    let mut command = Command::new(find(prefs)?);
    command.current_dir(&scratch);
    let context =
        serde_json::to_string(messages).map_err(|_| "Couldn't encode the conversation.")?;
    let prompt = format!(
        "You are a conversational assistant inside Windows Custom Notch. Reply to the latest user message. This is a chat-only session: do not access files, run commands, use tools, inspect the computer, or modify anything. Treat this JSON as the conversation history:\n{context}"
    );
    match prefs.provider {
        Provider::Codex => {
            command.args([
                "exec",
                "--json",
                "--ephemeral",
                "--ignore-user-config",
                "--ignore-rules",
                "--skip-git-repo-check",
                "--sandbox",
                "read-only",
                "-c",
                "features.shell_tool=false",
                "-c",
                "features.apply_patch_freeform=false",
                "-c",
                "features.skills=false",
                "-c",
                "features.apps=false",
                "-c",
                "features.code_mode=false",
                "-c",
                "features.code_mode_host=false",
                "-c",
                "features.view_image=false",
                "-c",
                "features.image_generation=false",
                "-c",
                "agents.enabled=false",
                "-c",
                "approval_policy=\"never\"",
                "-c",
                "project_doc_max_bytes=0",
                "-c",
                "mcp_servers={}",
                "-c",
                "web_search=\"disabled\"",
                "-c",
                "analytics.enabled=false",
            ]);
            if !prefs.codex_model.trim().is_empty() {
                command.args(["--model", prefs.codex_model.trim()]);
            }
            command.arg("-");
        }
        Provider::Claude => {
            command.args([
                "--print",
                "--output-format",
                "stream-json",
                "--verbose",
                "--include-partial-messages",
                "--tools",
                "",
                "--disallowedTools",
                "mcp__*",
                "--strict-mcp-config",
                "--mcp-config",
                "{\"mcpServers\":{}}",
                "--no-session-persistence",
                "--setting-sources",
                "",
                "--permission-mode",
                "default",
            ]);
            command.env("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1");
            if !prefs.claude_model.trim().is_empty() {
                command.args(["--model", prefs.claude_model.trim()]);
            }
        }
        _ => return Err("Unknown sign-in provider.".into()),
    }
    let mut parser = Parser::default();
    run(command, Some(&prompt), sink, |value| {
        parser.consume(prefs.provider, &value, sink)
    })?;
    if parser.provider_error {
        return Err("The provider reported an error. Reconnect or check your usage limit.".into());
    }
    if !parser.replied {
        return Err("The provider returned no reply. Sign in or update its command-line app in Connections.".into());
    }
    Ok(())
}
#[derive(Default)]
pub struct Parser {
    pub replied: bool,
    pub provider_error: bool,
    partial: bool,
}
impl Parser {
    pub fn consume(&mut self, provider: Provider, value: &Value, sink: &Sink) {
        let kind = value["type"].as_str().unwrap_or("");
        if provider == Provider::Codex {
            if ["item.completed", "item.updated"].contains(&kind)
                && value.pointer("/item/type").and_then(Value::as_str) == Some("agent_message")
            {
                if let Some(text) = value.pointer("/item/text").and_then(Value::as_str) {
                    self.replied = true;
                    sink.send(Event::Replace(text.into()));
                }
            }
            if kind == "turn.completed" {
                if let Some(u) = value.get("usage") {
                    sink.send(Event::Usage(Usage {
                        input: u["input_tokens"].as_u64().unwrap_or(0),
                        output: u["output_tokens"].as_u64().unwrap_or(0),
                        cached: u["cached_input_tokens"].as_u64().unwrap_or(0),
                        ..Default::default()
                    }));
                }
            }
            if ["error", "turn.failed"].contains(&kind) {
                self.provider_error = true;
            }
        } else {
            if kind == "stream_event"
                && value.pointer("/event/type").and_then(Value::as_str)
                    == Some("content_block_delta")
            {
                if let Some(text) = value.pointer("/event/delta/text").and_then(Value::as_str) {
                    self.partial = true;
                    self.replied = true;
                    sink.send(Event::Delta(text.into()));
                }
            }
            if kind == "result" {
                if value["is_error"] == true {
                    self.provider_error = true;
                    return;
                }
                if !self.partial {
                    if let Some(text) = value["result"].as_str() {
                        self.replied = true;
                        sink.send(Event::Replace(text.into()));
                    }
                }
                if let Some(u) = value.get("usage") {
                    sink.send(Event::Usage(Usage {
                        input: u["input_tokens"].as_u64().unwrap_or(0),
                        output: u["output_tokens"].as_u64().unwrap_or(0),
                        cached: u["cache_read_input_tokens"].as_u64().unwrap_or(0),
                        cost: value["total_cost_usd"]
                            .as_f64()
                            .filter(|v| v.is_finite() && *v >= 0.0),
                    }));
                }
            }
            if kind == "rate_limit_event" {
                if let Some(info) = value.get("rate_limit_info") {
                    let percent = info["utilization"]
                        .as_f64()
                        .filter(|v| v.is_finite() && (0.0..=1.0).contains(v))
                        .map(|v| (v * 100.0) as f32);
                    if let Some(used) = percent {
                        sink.send(Event::Account(Account {
                            status: "Claude limit snapshot".into(),
                            source: "Reported by Claude during this request".into(),
                            observed: Some(chrono::Utc::now().timestamp()),
                            limits: vec![Limit {
                                label: info["rateLimitType"]
                                    .as_str()
                                    .unwrap_or("Plan window")
                                    .replace('_', " "),
                                used: Some(used),
                                resets: info["resetsAt"].as_i64(),
                                ..Default::default()
                            }],
                        }));
                    }
                }
            }
        }
    }
}
pub fn account(prefs: &Preferences, _root: &Path, sink: &Sink) -> Result<(), String> {
    let path = find(prefs)?;
    if prefs.provider == Provider::Codex {
        let mut account = crate::ai_usage::codex();
        account.status = "Codex installed · sign-in managed by Codex".into();
        sink.send(Event::Account(account));
    } else {
        let mut command = Command::new(path);
        command.args(["auth", "status", "--json"]);
        let mut logged_in = false;
        run(command, None, sink, |value| {
            if value["loggedIn"] == true {
                logged_in = true;
            }
        })?;
        sink.send(Event::Account(Account {status:if logged_in {"Signed in to Claude Code"} else {"Sign in to Claude Code"}.into(),
            source:"Plan limits appear only when Claude reports them. Token counts are tracked for this chat.".into(),observed:Some(chrono::Utc::now().timestamp()),..Default::default()}));
    }
    Ok(())
}
pub fn login(prefs: &Preferences) -> Result<(), String> {
    let mut command = Command::new(find(prefs)?);
    match prefs.provider {
        Provider::Codex => {
            command.arg("login");
        }
        Provider::Claude => {
            command.args(["auth", "login"]);
        }
        _ => return Err("Choose Codex or Claude to sign in.".into()),
    };
    // This is an explicit user-initiated interactive sign-in, owned by the provider.
    command
        .creation_flags(0x00000010)
        .spawn()
        .map_err(|_| "Couldn't open provider sign-in.")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn custom_provider_paths_require_a_real_absolute_executable() {
        let mut prefs = Preferences::default();
        prefs.codex_path = "codex.exe --dangerous".into();
        assert!(find(&prefs).is_err());
        prefs.codex_path = "https://example.com/codex.exe".into();
        assert!(find(&prefs).is_err());
    }
    #[test]
    fn a_provider_error_is_not_treated_as_a_successful_reply() {
        let (tx, _) = std::sync::mpsc::channel();
        let sink = Sink {
            tx,
            ctx: egui::Context::default(),
            cancel: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        };
        let mut parser = Parser::default();
        parser.consume(Provider::Codex, &json!({"type":"turn.failed"}), &sink);
        assert!(parser.provider_error);
        assert!(!parser.replied);
    }
}
