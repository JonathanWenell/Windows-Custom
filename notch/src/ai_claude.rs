//! Initialization only: no user prompt, model generation, tools or credential reads.
use crate::ai::*;
use serde_json::{Value, json};
use std::os::windows::process::CommandExt;
use std::{
    io::{BufReader, Write},
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
pub fn models(v: &Value) -> Vec<ModelOption> {
    v["models"]
        .as_array()
        .into_iter()
        .flatten()
        .take(64)
        .filter_map(|m| {
            Some(ModelOption {
                id: m["value"].as_str()?.into(),
                default: m["value"] == "default",
                efforts: m["supportedEffortLevels"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .filter(|s| {
                        s.len() < 32 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                    })
                    .map(str::to_owned)
                    .collect(),
            })
        })
        .collect()
}
pub fn metadata(prefs: &Preferences, root: &Path, sink: &Sink) -> Result<Account, String> {
    let workspace = root.join("AI/Workspace");
    std::fs::create_dir_all(&workspace).map_err(|_| "Couldn’t create the connection workspace.")?;
    let mut child = Command::new(crate::ai_discovery::find(prefs)?)
        .args([
            "--print",
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--verbose",
            "--no-session-persistence",
            "--safe-mode",
            "--tools",
            "",
            "--strict-mcp-config",
            "--mcp-config",
            "{\"mcpServers\":{}}",
            "--setting-sources",
            "",
        ])
        .env("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1")
        .current_dir(workspace)
        .creation_flags(0x08000000)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "Couldn’t start Claude’s model discovery.")?;
    let job = crate::ai_cli::Job::attach(&child);
    if job.is_err() {
        let _ = child.kill();
        let _ = child.wait();
        return Err("Couldn’t protect Claude’s connection process.".into());
    }
    let _job = job.unwrap();
    let mut input = child
        .stdin
        .take()
        .ok_or("Claude’s connection input is unavailable.")?;
    let value = json!({"type":"control_request","request_id":"notch-models","request":{"subtype":"initialize","hooks":{}}});
    writeln!(input, "{value}").map_err(|_| "Claude’s connection closed.")?;
    let _ = input.flush();
    let output = child
        .stdout
        .take()
        .ok_or("Claude’s connection output is unavailable.")?;
    let (tx, rx) = std::sync::mpsc::sync_channel(8);
    std::thread::spawn(move || {
        let mut r = BufReader::new(output);
        while let Ok(Some(line)) = crate::ai_http::read_line(&mut r) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let start = Instant::now();
    let mut result =
        Err("Claude’s model discovery timed out. You can still enter a model ID.".into());
    while start.elapsed() < Duration::from_secs(12) && !sink.cancelled() {
        let line = match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(line) => line,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            Err(_) => continue,
        };
        let Ok(v) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if v["type"] != "control_response" || v["response"]["request_id"] != "notch-models" {
            continue;
        }
        if v["response"]["subtype"] != "success" {
            break;
        }
        let data = &v["response"]["response"];
        let options = models(data);
        sink.send(Event::Models(
            options.iter().map(|m| m.id.clone()).collect(),
        ));
        sink.send(Event::Capabilities(options));
        let mut account = Account {
            status: "Claude connected".into(),
            ready: Some(data["account"].is_object()),
            plan: data["account"]["subscriptionType"]
                .as_str()
                .unwrap_or("")
                .chars()
                .take(40)
                .collect(),
            observed: Some(chrono::Utc::now().timestamp()),
            ..Default::default()
        };
        account.engine = "Claude Code · initialized without a prompt".into();
        result = Ok(account);
        break;
    }
    let _ = child.kill();
    let _ = child.wait();
    result
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn advertised_models_keep_their_own_effort_levels() {
        let m = models(
            &json!({"models":[{"value":"sonnet","supportedEffortLevels":["low","high"]},{"value":"haiku"}]}),
        );
        assert_eq!(m[0].efforts, vec!["low", "high"]);
        assert!(m[1].efforts.is_empty());
    }
}
