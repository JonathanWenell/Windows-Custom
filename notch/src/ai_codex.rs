//! Read-only account RPC. No threads, turns, auth tokens or reset mutations.
use crate::ai::*;
use serde_json::{Value, json};
use std::os::windows::process::CommandExt;
use std::{
    io::{BufReader, Write},
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

fn send(input: &mut impl Write, value: Value) -> Result<(), String> {
    serde_json::to_writer(&mut *input, &value)
        .map_err(|_| "Couldn’t write to the Codex engine.")?;
    input
        .write_all(b"\n")
        .and_then(|_| input.flush())
        .map_err(|_| "The Codex engine disconnected.".into())
}
pub fn account(prefs: &Preferences, root: &Path, sink: &Sink) -> Result<(), String> {
    let path = crate::ai_discovery::find(prefs)?;
    match rpc(&path, root, sink) {
        Ok(()) => Ok(()),
        Err(e) if sink.cancelled() => Err(e),
        Err(_) => {
            let ready = login_status(&path)?;
            let mut account = crate::ai_usage::codex();
            account.ready = Some(ready);
            account.engine = path.display().to_string();
            account.status = if ready {
                "Signed in · Codex engine"
            } else {
                "Sign in to ChatGPT"
            }
            .into();
            account.source=if ready{"Local sign-in verified. Live account details aren’t supported by this engine; any limits below are historical."}else{"The engine is installed. Sign in to connect your account."}.into();
            sink.send(Event::Account(account));
            Ok(())
        }
    }
}
fn rpc(path: &Path, root: &Path, sink: &Sink) -> Result<(), String> {
    let scratch = root.join("AI/Workspace");
    std::fs::create_dir_all(&scratch).map_err(|_| "Couldn’t create the connection workspace.")?;
    let mut child = Command::new(path)
        .args([
            "app-server",
            "--listen",
            "stdio://",
            "-c",
            "analytics.enabled=false",
            "-c",
            "mcp_servers={}",
            "-c",
            "features.apps=false",
            "-c",
            "features.skills=false",
        ])
        .current_dir(scratch)
        .creation_flags(0x08000000)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "Couldn’t start the Codex engine.")?;
    let job = crate::ai_cli::Job::attach(&child);
    if job.is_err() {
        let _ = child.kill();
        let _ = child.wait();
        return Err("Couldn’t protect the connection process.".into());
    }
    let _job = job.unwrap();
    let mut input = child.stdin.take().ok_or("Couldn’t open the connection.")?;
    let output = child.stdout.take().ok_or("Couldn’t read the connection.")?;
    let (tx, rx) = std::sync::mpsc::sync_channel(16);
    std::thread::spawn(move || {
        let mut reader = BufReader::new(output);
        while let Ok(Some(line)) = crate::ai_http::read_line(&mut reader) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    send(
        &mut input,
        json!({"id":0,"method":"initialize","params":{"clientInfo":{"name":"windows_custom_notch","title":"Windows Custom Notch","version":env!("CARGO_PKG_VERSION")},"capabilities":{"experimentalApi":true}}}),
    )?;
    let started = Instant::now();
    let mut pending = vec![0];
    let mut result = Account::default();
    let mut got_account = false;
    while !pending.is_empty() && started.elapsed() < Duration::from_secs(14) && !sink.cancelled() {
        let line = match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(l) => l,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            Err(_) => continue,
        };
        let Ok(value) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        let Some(id) = value["id"].as_u64() else {
            continue;
        };
        if !pending.contains(&id) {
            continue;
        }
        pending.retain(|p| *p != id);
        if id == 0 {
            if value.get("error").is_some() {
                break;
            }
            send(&mut input, json!({"method":"initialized","params":{}}))?;
            for (id, method, params) in [
                (1, "account/read", json!({"refreshToken":false})),
                (2, "model/list", json!({"limit":64})),
                (3, "account/rateLimits/read", json!({})),
                (4, "account/usage/read", json!({})),
            ] {
                send(&mut input, json!({"id":id,"method":method,"params":params}))?;
                pending.push(id);
            }
        } else if let Some(data) = value.get("result") {
            match id {
                1 => {
                    parse_identity(data, &mut result);
                    got_account = true;
                }
                2 => {
                    let models = data["data"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|m| m["model"].as_str().or_else(|| m["id"].as_str()))
                        .take(64)
                        .map(str::to_owned)
                        .collect();
                    sink.send(Event::Models(models));
                }
                3 => parse_limits(data, &mut result),
                4 => parse_activity(data, &mut result),
                _ => {}
            }
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    if sink.cancelled() {
        return Err("Connection check stopped.".into());
    }
    if !got_account {
        return Err("The Codex engine didn’t return its account state.".into());
    }
    result.engine = path.display().to_string();
    result.observed = Some(chrono::Utc::now().timestamp());
    result.source = "Live provider account · refreshed manually".into();
    sink.send(Event::Account(result));
    Ok(())
}
fn login_status(path: &Path) -> Result<bool, String> {
    let mut child = Command::new(path)
        .args(["login", "status"])
        .creation_flags(0x08000000)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "Couldn’t check Codex sign-in.")?;
    let job = crate::ai_cli::Job::attach(&child);
    if job.is_err() {
        let _ = child.kill();
        let _ = child.wait();
        return Err("Couldn’t protect the sign-in check.".into());
    }
    let _job = job.unwrap();
    let start = Instant::now();
    loop {
        if let Ok(Some(status)) = child.try_wait() {
            return Ok(status.success());
        }
        if start.elapsed() > Duration::from_secs(4) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(
                "Sign-in check timed out. Choose the Codex CLI engine, not the desktop launcher."
                    .into(),
            );
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}
pub fn parse_identity(v: &Value, a: &mut Account) {
    let account = &v["account"];
    let kind = account["type"].as_str().unwrap_or("");
    a.ready = Some(!account.is_null() && account.is_object());
    a.status = match kind {
        "chatgpt" => "ChatGPT connected",
        "apiKey" => "OpenAI API key connected",
        "amazonBedrock" => "Bedrock credentials configured",
        _ => {
            if a.ready == Some(true) {
                "Codex account connected"
            } else {
                "Sign in to ChatGPT"
            }
        }
    }
    .into();
    a.plan = account["planType"]
        .as_str()
        .unwrap_or("")
        .chars()
        .filter(|c| !c.is_control())
        .take(40)
        .collect();
}
pub fn parse_limits(v: &Value, a: &mut Account) {
    let mut buckets: Vec<(String, &Value)> = v["rateLimitsByLimitId"]
        .as_object()
        .into_iter()
        .flat_map(|m| m.iter().map(|(k, v)| (k.clone(), v)))
        .take(12)
        .collect();
    if buckets.is_empty() {
        buckets.push((String::new(), &v["rateLimits"]));
    }
    for (name, b) in buckets {
        for key in ["primary", "secondary"] {
            let w = &b[key];
            let Some(used) = w["usedPercent"]
                .as_f64()
                .filter(|n| n.is_finite() && (0.0..=100.0).contains(n))
            else {
                continue;
            };
            let window = match w["windowDurationMins"].as_u64() {
                Some(300) => "5 hours".into(),
                Some(10080) => "Weekly".into(),
                Some(m) if m < 1000000 => format!("{m} min"),
                _ => "Usage window".into(),
            };
            let label = if name.is_empty() || name == "codex" {
                window
            } else {
                format!("{} · {window}", b["limitName"].as_str().unwrap_or(&name))
            };
            a.limits.push(Limit {
                label,
                used: Some(used as f32),
                resets: w["resetsAt"].as_i64(),
                ..Default::default()
            });
        }
    }
    a.reset_credits = v
        .pointer("/rateLimitResetCredits/availableCount")
        .and_then(Value::as_u64);
    a.reset_expiry = v
        .pointer("/rateLimitResetCredits/credits")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|c| c["status"] == "available")
        .filter_map(|c| c["expiresAt"].as_i64())
        .filter(|t| *t > chrono::Utc::now().timestamp())
        .min();
}
pub fn parse_activity(v: &Value, a: &mut Account) {
    a.lifetime_tokens = v.pointer("/summary/lifetimeTokens").and_then(Value::as_u64);
    a.streak = v
        .pointer("/summary/currentStreakDays")
        .and_then(Value::as_u64);
    for d in v["dailyUsageBuckets"]
        .as_array()
        .into_iter()
        .flatten()
        .take(366)
    {
        let Some(date) = d["startDate"]
            .as_str()
            .filter(|d| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").is_ok())
        else {
            continue;
        };
        if let Some(tokens) = d["tokens"].as_u64() {
            if let Some(old) = a.days.iter_mut().find(|d| d.date == date) {
                old.tokens = old.tokens.saturating_add(tokens);
            } else {
                a.days.push(Daily {
                    date: date.into(),
                    tokens,
                });
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn identity_uses_reported_auth_and_plan_without_retaining_email() {
        let mut a = Account::default();
        parse_identity(
            &json!({"account":{"type":"chatgpt","email":"private@example.test","planType":"pro"}}),
            &mut a,
        );
        assert_eq!(a.ready, Some(true));
        assert_eq!(a.plan, "pro");
        assert!(!format!("{a:?}").contains("private@"));
        parse_identity(&json!({"account":null}), &mut a);
        assert_eq!(a.ready, Some(false));
    }
    #[test]
    fn multiple_limit_buckets_and_reset_counts_are_preserved() {
        let mut a = Account::default();
        parse_limits(
            &json!({"rateLimits":{"primary":{"usedPercent":99}},"rateLimitsByLimitId":{"codex":{"primary":{"usedPercent":25,"windowDurationMins":300}},"other":{"secondary":{"usedPercent":12,"windowDurationMins":10080}}},"rateLimitResetCredits":{"availableCount":2,"credits":null}}),
            &mut a,
        );
        assert_eq!(a.limits.len(), 2);
        assert_eq!(a.reset_credits, Some(2));
        assert_eq!(a.reset_expiry, None);
        assert!(!a.limits.iter().any(|l| l.used == Some(99.)));
    }
    #[test]
    fn missing_or_malformed_activity_and_limits_are_not_fabricated() {
        let mut a = Account::default();
        parse_limits(
            &json!({"rateLimits":{"primary":{"usedPercent":200}},"rateLimitResetCredits":null}),
            &mut a,
        );
        parse_activity(
            &json!({"dailyUsageBuckets":[{"startDate":"invalid","tokens":3},{"startDate":"2026-12-01","tokens":15},{"startDate":"2026-12-01","tokens":2},{"startDate":"2026-12-02","tokens":null}]}),
            &mut a,
        );
        assert!(a.limits.is_empty());
        assert_eq!(a.reset_credits, None);
        assert_eq!(a.days.len(), 1);
        assert_eq!(a.days[0].tokens, 17);
        assert_eq!(a.lifetime_tokens, None);
    }
}
