//! Account metadata RPC. Reset credits are consumed only on explicit user action.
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
    match rpc(&path, root, sink, prefs, None) {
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
pub fn reset(prefs: &Preferences, root: &Path, sink: &Sink, key: &str) -> Result<(), String> {
    let path = crate::ai_discovery::find(prefs)?;
    std::fs::create_dir_all(root.join("AI")).map_err(|_| "Couldn’t save the reset retry ID.")?;
    crate::store::atomic_write(&root.join("AI/reset-pending.txt"), key.as_bytes())?;
    let result = rpc(&path, root, sink, prefs, Some(key));
    result
}
fn base(input: &mut impl Write, pending: &mut Vec<u64>, prefs: &Preferences) -> Result<(), String> {
    for (id, method, params) in [
        (1, "account/read", json!({"refreshToken":false})),
        (2, "model/list", json!({"limit":64})),
        (3, "account/rateLimits/read", json!({})),
        (
            4,
            "account/usage/read",
            prefs
                .scope_thread
                .as_ref()
                .map(|id| json!({"threadId":id}))
                .unwrap_or(json!({})),
        ),
    ] {
        send(input, json!({"id":id,"method":method,"params":params}))?;
        pending.push(id);
    }
    send(
        input,
        json!({"id":5,"method":"thread/list","params":{"limit":prefs.history_limit,"sortKey":"updated_at","sortDirection":"desc"}}),
    )?;
    pending.push(5);
    Ok(())
}
fn rpc(
    path: &Path,
    root: &Path,
    sink: &Sink,
    prefs: &Preferences,
    reset_key: Option<&str>,
) -> Result<(), String> {
    let scratch = root.join("AI/Workspace");
    std::fs::create_dir_all(&scratch).map_err(|_| "Couldn’t create the connection workspace.")?;
    let mut command = Command::new(path);
    #[cfg(test)]
    let fixture = std::env::current_exe().ok().as_deref() == Some(path);
    #[cfg(not(test))]
    let fixture = false;
    if fixture {
        command.args([
            "--ignored",
            "--exact",
            "ai_codex::tests::provider_fixture_entrypoint",
            "--nocapture",
        ]);
        command.env("NOTCH_RPC_FIXTURE", root);
    } else {
        command.args([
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
        ]);
    }
    let mut child = command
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
    let mut history = std::collections::VecDeque::new();
    let mut in_flight: std::collections::HashMap<u64, ChatUsage> = std::collections::HashMap::new();
    let mut history_sequence = 100u64;
    while (!pending.is_empty() || !history.is_empty())
        && started.elapsed() < Duration::from_secs(40)
        && !sink.cancelled()
    {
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
            if let Some(key) = reset_key {
                send(
                    &mut input,
                    json!({"id":50,"method":"account/rateLimitResetCredit/consume","params":{"idempotencyKey":key}}),
                )?;
                pending.push(50);
            } else {
                base(&mut input, &mut pending, prefs)?;
            }
        } else if let Some(data) = value.get("result") {
            match id {
                1 => {
                    parse_identity(data, &mut result);
                    got_account = true;
                }
                2 => {
                    let options = crate::ai_account_data::models(data);
                    sink.send(Event::Models(
                        options.iter().map(|m| m.id.clone()).collect(),
                    ));
                    sink.send(Event::Capabilities(options));
                }
                3 => parse_limits(data, &mut result),
                4 => {
                    if let Some(id) = &prefs.scope_thread {
                        let mut chat = ChatUsage {
                            id: id.clone(),
                            title: "Selected chat".into(),
                            ..Default::default()
                        };
                        if crate::ai_account_data::usage(data, &mut chat) {
                            result.selected_chat = Some(chat);
                        } else {
                            result.data_note =
                                "This chat’s cost breakdown was not returned by the provider."
                                    .into();
                        }
                    } else {
                        parse_activity(data, &mut result);
                    }
                }
                5 => {
                    for chat in crate::ai_account_data::chats(data, prefs.history_limit) {
                        if prefs.scope_thread.is_some() {
                            result.chats.push(chat);
                        } else {
                            history.push_back(chat);
                        }
                    }
                }
                50 => {
                    let message=match data["outcome"].as_str(){Some("reset")=>"Reset applied. Your limits have been refreshed.",Some("alreadyRedeemed")=>"This reset was already applied. Your limits have been refreshed.",Some("nothingToReset")=>"No eligible limit window currently needs resetting.",Some("noCredit")=>"No reset credit is available.",_=>return Err("The provider returned an unknown reset result. Refresh before retrying.".into())};
                    let _ = std::fs::remove_file(root.join("AI/reset-pending.txt"));
                    sink.send(Event::ResetOutcome(message.into()));
                    base(&mut input, &mut pending, prefs)?;
                }
                id if id >= 100 => {
                    if let Some(mut chat) = in_flight.remove(&id) {
                        if !crate::ai_account_data::usage(data, &mut chat) {
                            result.data_note="Cost data is unavailable for some listed chats; account activity and limits are still shown.".into();
                        }
                        result.chats.push(chat);
                    }
                }
                _ => {}
            }
        } else if value.get("error").is_some() {
            if id == 50 {
                return Err("The reset request could not be confirmed. Refresh your limits; Retry uses the same reset request ID.".into());
            }
            if id >= 100 {
                if let Some(chat) = in_flight.remove(&id) {
                    result.chats.push(chat);
                }
            }
            if id == 3 || id == 4 || id == 5 {
                result.data_note="Some account details were not returned. Available data is shown; missing costs are not estimated from account-wide totals.".into();
            }
        }
        while in_flight.len() < 4 {
            let Some(chat) = history.pop_front() else {
                break;
            };
            let id = history_sequence;
            history_sequence += 1;
            send(
                &mut input,
                json!({"id":id,"method":"account/usage/read","params":{"threadId":chat.id}}),
            )?;
            pending.push(id);
            in_flight.insert(id, chat);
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
    if result.selected_chat.is_none() {
        if let Some(id) = &prefs.scope_thread {
            result.selected_chat = result.chats.iter().find(|c| &c.id == id).cloned();
        }
    }
    crate::ai_log_usage::apply(&mut result.chats, &mut result.selected_chat);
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
    #[ignore = "child process fixture, invoked by the RPC integration test"]
    fn provider_fixture_entrypoint() {
        let Some(root) = std::env::var_os("NOTCH_RPC_FIXTURE") else {
            return;
        };
        use std::io::BufRead;
        let root = std::path::PathBuf::from(root);
        let mut output = std::io::stdout().lock();
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            let Ok(v) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            let Some(id) = v["id"].as_u64() else {
                continue;
            };
            let result = match v["method"].as_str().unwrap_or("") {
                "initialize" => json!({}),
                "account/read" => json!({"account":{"type":"chatgpt","planType":"pro"}}),
                "model/list" => {
                    json!({"data":[{"model":"gpt-6.2-sol","isDefault":true,"supportedReasoningEfforts":[{"reasoningEffort":"low"},{"reasoningEffort":"high"}]}]})
                }
                "account/rateLimits/read" => {
                    json!({"rateLimits":{"primary":{"usedPercent":if root.join("redeemed").exists(){0}else{99},"windowDurationMins":300}},"rateLimitResetCredits":{"availableCount":if root.join("redeemed").exists(){0}else{1}}})
                }
                "thread/list" => {
                    json!({"data":[{"id":"fixture-a","name":"A","cwd":"C:/Projects/A"}]})
                }
                "account/usage/read" if v["params"]["threadId"].is_string() => {
                    json!({"threadUsage":{"threadId":v["params"]["threadId"],"estimatedUsageUsdMicros":2500000,"groups":[{"model":"gpt-6.2-sol","inputTokens":100,"cachedInputTokens":60,"outputTokens":20}]}})
                }
                "account/usage/read" => {
                    json!({"summary":{"lifetimeTokens":1234},"dailyUsageBuckets":[]})
                }
                "account/rateLimitResetCredit/consume" => {
                    let key = v["params"]["idempotencyKey"].as_str().unwrap();
                    let previous =
                        std::fs::read_to_string(root.join("redeemed")).unwrap_or_default();
                    let outcome = if previous == key {
                        "alreadyRedeemed"
                    } else if previous.is_empty() {
                        std::fs::write(root.join("redeemed"), key).unwrap();
                        "reset"
                    } else {
                        "noCredit"
                    };
                    json!({"outcome":outcome})
                }
                _ => panic!("Unexpected provider method"),
            };
            send(&mut output, json!({"id":id,"result":result})).unwrap();
        }
    }
    #[test]
    fn real_stdio_transport_is_read_only_until_reset_and_retries_do_not_spend_twice() {
        let root = std::env::temp_dir().join(format!(
            "notch-rpc-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap()
        ));
        let (tx, rx) = std::sync::mpsc::channel();
        let sink = Sink {
            tx,
            ctx: egui::Context::default(),
            cancel: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        };
        let path = std::env::current_exe().unwrap();
        let prefs = Preferences::default();
        rpc(&path, &root, &sink, &prefs, None).unwrap();
        assert!(!root.join("redeemed").exists());
        let events: Vec<_> = rx.try_iter().collect();
        assert!(
            events
                .iter()
                .any(|e| matches!(e, Event::Capabilities(m) if m[0].efforts == ["low", "high"]))
        );
        assert!(events.iter().any(|e| matches!(e, Event::Account(a) if a.chats[0].estimated_usd == Some(2.5) && a.reset_credits == Some(1))));
        for expected in ["Reset applied", "already applied"] {
            rpc(&path, &root, &sink, &prefs, Some("stable-fixture-key")).unwrap();
            let events: Vec<_> = rx.try_iter().collect();
            assert!(
                events
                    .iter()
                    .any(|e| matches!(e, Event::ResetOutcome(s) if s.contains(expected)))
            );
            assert!(events.iter().any(|e| matches!(e, Event::Account(a) if a.reset_credits == Some(0) && a.limits[0].used == Some(0.))));
        }
        assert_eq!(
            std::fs::read_to_string(root.join("redeemed")).unwrap(),
            "stable-fixture-key"
        );
        std::fs::remove_dir_all(root).unwrap();
    }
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
