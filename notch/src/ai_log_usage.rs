//! Bounded metadata-only fallback. Never retains prompt/reply content.
use crate::ai::*;
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    hash::{Hash, Hasher},
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
};
#[derive(Default, Clone, Copy, PartialEq, Eq, Hash)]
struct Counts {
    input: u64,
    cached: u64,
    output: u64,
}
fn counts(v: &Value) -> Option<Counts> {
    Some(Counts {
        input: v["input_tokens"].as_u64()?,
        cached: v["cached_input_tokens"].as_u64()?,
        output: v["output_tokens"].as_u64()?,
    })
}
#[derive(Default)]
struct Session {
    id: String,
    model: String,
    speed: String,
    project: String,
    previous: Counts,
    groups: Vec<UsageGroup>,
}
fn consume(v: &Value, s: &mut Session, seen: &mut HashSet<u64>) {
    match v["type"].as_str() {
        Some("session_meta") => {
            let p = &v["payload"];
            if let Some(id) = p["id"].as_str() {
                s.id = id.into();
            }
            if let Some(cwd) = p["cwd"].as_str() {
                s.project = Path::new(cwd)
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string();
            }
        }
        Some("turn_context") => {
            let p = &v["payload"];
            if let Some(m) = p["model"].as_str() {
                s.model = m.into();
            }
            s.speed = p["service_tier"].as_str().unwrap_or("").into();
        }
        Some("event_msg")
            if v.pointer("/payload/type").and_then(Value::as_str) == Some("token_count") =>
        {
            let info = &v["payload"]["info"];
            let Some(total) = counts(&info["total_token_usage"]) else {
                return;
            };
            if total == s.previous {
                return;
            }
            let delta = if total.input >= s.previous.input
                && total.cached >= s.previous.cached
                && total.output >= s.previous.output
            {
                Counts {
                    input: total.input - s.previous.input,
                    cached: total.cached - s.previous.cached,
                    output: total.output - s.previous.output,
                }
            } else {
                counts(&info["last_token_usage"]).unwrap_or(total)
            };
            s.previous = total;
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            if let Some(timestamp) = v["timestamp"].as_str() {
                timestamp.hash(&mut hasher);
            } else {
                s.id.hash(&mut hasher);
            }
            total.hash(&mut hasher);
            s.model.hash(&mut hasher);
            if !seen.insert(hasher.finish()) || s.model.is_empty() {
                return;
            }
            if !s
                .groups
                .iter()
                .any(|g| g.model == s.model && g.speed == s.speed)
            {
                s.groups.push(UsageGroup {
                    model: s.model.clone(),
                    speed: s.speed.clone(),
                    ..Default::default()
                });
            }
            if let Some(g) = s
                .groups
                .iter_mut()
                .find(|g| g.model == s.model && g.speed == s.speed)
            {
                g.input = g.input.saturating_add(delta.input);
                g.cached = g.cached.saturating_add(delta.cached);
                g.output = g.output.saturating_add(delta.output);
            }
        }
        _ => {}
    }
}
fn paths(root: &Path, depth: usize, visited: &mut usize, out: &mut Vec<PathBuf>) {
    use std::os::windows::fs::MetadataExt;
    if depth > 4 || *visited >= 4096 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten().take(4096) {
        *visited += 1;
        if *visited >= 4096 {
            break;
        }
        let path = entry.path();
        let Ok(meta) = path.symlink_metadata() else {
            continue;
        };
        if meta.file_attributes() & 0x400 != 0 {
            continue;
        }
        if meta.is_dir() {
            paths(&path, depth + 1, visited, out);
        } else if path.extension().is_some_and(|e| e == "jsonl") {
            out.push(path);
        }
    }
}
pub fn apply(chats: &mut [ChatUsage], selected: &mut Option<ChatUsage>) {
    if !chats.iter().any(|c| c.groups.is_empty())
        && selected.as_ref().is_none_or(|c| !c.groups.is_empty())
    {
        return;
    }
    let Some(root) = std::env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join(".codex")))
    else {
        return;
    };
    let mut files = vec![];
    paths(&root.join("sessions"), 0, &mut 0, &mut files);
    files.sort();
    if files.len() > 128 {
        files = files.split_off(files.len() - 128);
    }
    let mut budget = 192u64 * 1024 * 1024;
    let mut found: HashMap<String, Session> = HashMap::new();
    let mut seen = HashSet::new();
    for path in files {
        if budget == 0 {
            break;
        }
        let Ok(file) = std::fs::File::open(path) else {
            continue;
        };
        let size = file.metadata().map(|m| m.len()).unwrap_or(0).min(budget);
        budget -= size;
        let mut reader = BufReader::new(file.take(size));
        let mut session = Session::default();
        loop {
            let mut line = Vec::new();
            let mut any = false;
            loop {
                let Ok(buffer) = reader.fill_buf() else {
                    break;
                };
                if buffer.is_empty() {
                    break;
                }
                any = true;
                let n = buffer
                    .iter()
                    .position(|b| *b == b'\n')
                    .map(|i| i + 1)
                    .unwrap_or(buffer.len());
                if line.len() < 128 * 1024 {
                    line.extend_from_slice(&buffer[..n.min(128 * 1024 - line.len())]);
                }
                let end = buffer[n - 1] == b'\n';
                reader.consume(n);
                if end {
                    break;
                }
            }
            if !any {
                break;
            }
            // Only small metadata events are parsed. Large message/image lines are discarded.
            if line.len() >= 128 * 1024 {
                continue;
            }
            if !(line.windows(12).any(|w| w == b"session_meta")
                || line.windows(12).any(|w| w == b"turn_context")
                || line.windows(11).any(|w| w == b"token_count"))
            {
                continue;
            }
            if let Ok(value) = serde_json::from_slice::<Value>(&line) {
                consume(&value, &mut session, &mut seen);
            }
        }
        if !session.id.is_empty() {
            found.insert(session.id.clone(), session);
        }
    }
    for chat in chats.iter_mut().chain(selected.iter_mut()) {
        if chat.groups.is_empty() {
            if let Some(s) = found.get(&chat.id) {
                chat.groups = s.groups.clone();
                if chat.project.is_empty() {
                    chat.project = s.project.clone();
                }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn repeated_cumulative_snapshots_are_not_charged_twice_and_model_changes_keep_deltas() {
        let mut s = Session::default();
        let mut seen = HashSet::new();
        consume(
            &json!({"type":"turn_context","payload":{"model":"gpt-6.2-sol"}}),
            &mut s,
            &mut seen,
        );
        let event = json!({"type":"event_msg","timestamp":"t1","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":100,"cached_input_tokens":60,"output_tokens":20}}}});
        consume(&event, &mut s, &mut seen);
        consume(&event, &mut s, &mut seen);
        assert_eq!(s.groups[0].input, 100);
        consume(
            &json!({"type":"turn_context","payload":{"model":"gpt-6.1-sol"}}),
            &mut s,
            &mut seen,
        );
        consume(
            &json!({"type":"event_msg","timestamp":"t2","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":130,"cached_input_tokens":70,"output_tokens":25}}}}),
            &mut s,
            &mut seen,
        );
        assert_eq!(s.groups[1].input, 30);
        assert_eq!(s.groups[1].cached, 10);
    }
}
