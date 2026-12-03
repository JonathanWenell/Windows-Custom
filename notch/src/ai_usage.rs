use crate::ai::{Account, Limit};
use serde_json::Value;
use std::{
    fs,
    io::{BufReader, Seek, SeekFrom},
    path::{Path, PathBuf},
};

fn latest(
    root: &Path,
    depth: usize,
    visited: &mut usize,
    best: &mut Option<(std::time::SystemTime, PathBuf)>,
) {
    use std::os::windows::fs::MetadataExt;
    if depth > 4 || *visited >= 4096 {
        return;
    }
    let Ok(items) = fs::read_dir(root) else {
        return;
    };
    let mut items: Vec<_> = items.flatten().take(4096).collect();
    items.sort_by_key(|item| std::cmp::Reverse(item.file_name()));
    for item in items {
        *visited += 1;
        if *visited >= 4096 {
            break;
        }
        let Ok(meta) = item.path().symlink_metadata() else {
            continue;
        };
        if meta.file_attributes() & 0x400 != 0 {
            continue;
        }
        if meta.is_dir() {
            latest(&item.path(), depth + 1, visited, best);
        } else if item.path().extension().is_some_and(|e| e == "jsonl") {
            if let Ok(time) = meta.modified() {
                if best.as_ref().is_none_or(|(old, _)| time > *old) {
                    *best = Some((time, item.path()));
                }
            }
        }
    }
}
pub fn codex() -> Account {
    let root = std::env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join(".codex")));
    let mut account = Account {
        status: "Codex is available".into(),
        source: "No recent Codex limit snapshot is available.".into(),
        ..Default::default()
    };
    let Some(root) = root else {
        return account;
    };
    let mut best = None;
    latest(&root.join("sessions"), 0, &mut 0, &mut best);
    let Some((_, path)) = best else {
        return account;
    };
    let Ok(mut file) = fs::File::open(path) else {
        return account;
    };
    let offset = file
        .metadata()
        .map(|m| m.len().saturating_sub(1024 * 1024))
        .unwrap_or(0);
    if file.seek(SeekFrom::Start(offset)).is_err() {
        return account;
    }
    let mut reader = BufReader::new(file);
    if offset > 0 {
        let _ = crate::ai_http::read_line(&mut reader);
    }
    while let Ok(Some(line)) = crate::ai_http::read_line(&mut reader) {
        let Ok(value) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if let Some(snapshot) = parse_codex(&value) {
            account = snapshot;
        }
    }
    account
}
pub fn parse_codex(value: &Value) -> Option<Account> {
    if value["type"] != "event_msg" || value.pointer("/payload/type")?.as_str()? != "token_count" {
        return None;
    }
    let limits = value.pointer("/payload/rate_limits")?.as_object()?;
    let mut result = Vec::new();
    for key in ["primary", "secondary"] {
        if let Some(window) = limits.get(key).filter(|v| v.is_object()) {
            let used = window["used_percent"]
                .as_f64()
                .filter(|n| n.is_finite() && (0.0..=100.0).contains(n));
            if used.is_none() {
                continue;
            }
            let minutes = window["window_minutes"].as_u64();
            let label = match minutes {
                Some(300) => "5-hour window".into(),
                Some(10080) => "Weekly window".into(),
                Some(m) => format!("{}-minute window", m),
                None => format!("{key} window"),
            };
            result.push(Limit {
                label,
                used: used.map(|v| v as f32),
                resets: window["resets_at"].as_i64(),
                ..Default::default()
            });
        }
    }
    if result.is_empty() {
        return None;
    }
    let observed = value["timestamp"]
        .as_str()
        .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
        .map(|d| d.timestamp());
    Some(Account {
        status: "Codex limit snapshot".into(),
        source: "Last reported by local Codex activity · not a live account poll".into(),
        limits: result,
        observed,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn reads_only_reported_windows_and_preserves_the_observation_time() {
        let value = json!({"type":"event_msg","timestamp":"2026-12-03T10:00:00Z","payload":{"type":"token_count","rate_limits":{"primary":{"used_percent":24.0,"window_minutes":300,"resets_at":1796300000},"secondary":null}}});
        let account = parse_codex(&value).unwrap();
        assert_eq!(account.limits.len(), 1);
        assert_eq!(account.limits[0].used, Some(24.0));
        assert!(account.observed.is_some());
    }
    #[test]
    fn absent_or_invalid_limits_do_not_become_zero_percent() {
        assert!(
            parse_codex(
                &json!({"type":"event_msg","payload":{"type":"token_count","rate_limits":null}})
            )
            .is_none()
        );
        assert!(parse_codex(&json!({"type":"event_msg","payload":{"type":"token_count","rate_limits":{"primary":{"used_percent":200}}}})).is_none());
        assert!(parse_codex(&json!({"type":"response_item","content":"not usage"})).is_none());
    }
}
