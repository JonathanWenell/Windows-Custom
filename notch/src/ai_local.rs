//! Bounded, read-only discovery of local provider transcripts. No credentials or tools.
use crate::ai::*;
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
};
#[derive(Clone, Debug)]
pub struct LocalChat {
    pub id: String,
    pub provider: Provider,
    pub title: String,
    pub project: String,
    pub modified: i64,
    pub usage: ChatUsage,
    pub days: Vec<Daily>,
    path: PathBuf,
    root: PathBuf,
}
pub struct Loaded {
    pub chat: LocalChat,
    pub messages: Vec<Message>,
    pub note: String,
}
pub fn preview_chat(provider: Provider, id: &str, title: &str) -> LocalChat {
    LocalChat {
        id: id.into(),
        provider,
        title: title.into(),
        project: "Workspace".into(),
        modified: chrono::Utc::now().timestamp(),
        usage: ChatUsage::default(),
        days: vec![],
        path: PathBuf::new(),
        root: PathBuf::new(),
    }
}
pub fn root(provider: Provider) -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from)?;
    match provider {
        Provider::Claude => Some(
            std::env::var_os("CLAUDE_CONFIG_DIR")
                .map(PathBuf::from)
                .unwrap_or(home.join(".claude"))
                .join("projects"),
        ),
        Provider::Codex => Some(
            std::env::var_os("CODEX_HOME")
                .map(PathBuf::from)
                .unwrap_or(home.join(".codex"))
                .join("sessions"),
        ),
        _ => None,
    }
}
fn ordinary(path: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    path.symlink_metadata()
        .is_ok_and(|m| m.file_attributes() & 0x400 == 0)
}
fn files(root: &Path, depth: usize, seen: &mut usize, out: &mut Vec<PathBuf>) {
    if depth > 5 || *seen >= 4096 || !ordinary(root) {
        return;
    }
    let Ok(entries) = root.read_dir() else {
        return;
    };
    for e in entries.flatten().take(4096) {
        *seen += 1;
        if *seen > 4096 {
            break;
        }
        let p = e.path();
        if !ordinary(&p) {
            continue;
        }
        if p.is_dir() {
            files(&p, depth + 1, seen, out);
        } else if p.extension().is_some_and(|e| e == "jsonl") {
            out.push(p);
        }
    }
}
fn lines(path: &Path, budget: &mut u64, visit: impl FnMut(Value)) -> Result<bool, String> {
    lines_cap(path, budget, 64 * 1024 * 1024, visit)
}
fn lines_cap(
    path: &Path,
    budget: &mut u64,
    max_file: u64,
    mut visit: impl FnMut(Value),
) -> Result<bool, String> {
    let file = std::fs::File::open(path).map_err(|_| "Couldn’t open this local chat.")?;
    let size = file
        .metadata()
        .map_err(|_| "Couldn’t inspect this chat.")?
        .len();
    let cap = size.min(*budget).min(max_file);
    *budget = budget.saturating_sub(cap);
    let mut reader = BufReader::new(file.take(cap));
    let mut limited = cap < size;
    loop {
        let mut line = Vec::new();
        let mut any = false;
        loop {
            let b = reader
                .fill_buf()
                .map_err(|_| "Couldn’t read this local chat.")?;
            if b.is_empty() {
                break;
            }
            any = true;
            let n = b
                .iter()
                .position(|v| *v == b'\n')
                .map_or(b.len(), |i| i + 1);
            let end = b[n - 1] == b'\n';
            if line.len() < 256 * 1024 {
                line.extend_from_slice(&b[..n.min(256 * 1024 - line.len())]);
            }
            reader.consume(n);
            if end {
                break;
            }
        }
        if !any {
            break;
        }
        if line.len() >= 256 * 1024 {
            limited = true;
            continue;
        }
        if let Ok(v) = serde_json::from_slice(&line) {
            visit(v);
        }
    }
    Ok(limited)
}
fn plain(v: &Value) -> String {
    if let Some(s) = v.as_str() {
        return s.chars().take(128 * 1024).collect();
    }
    v.as_array()
        .into_iter()
        .flatten()
        .filter(|x| {
            matches!(
                x["type"].as_str(),
                Some("text" | "input_text" | "output_text")
            )
        })
        .filter_map(|x| x["text"].as_str())
        .collect::<Vec<_>>()
        .join("\n")
        .chars()
        .take(128 * 1024)
        .collect()
}
fn project(v: &Value) -> String {
    v.as_str()
        .and_then(|s| Path::new(s).file_name())
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default()
}
pub fn scan(provider: Provider) -> Result<Vec<LocalChat>, String> {
    let Some(root) = root(provider) else {
        return Ok(vec![]);
    };
    scan_root(provider, &root)
}
pub fn scan_root(provider: Provider, root: &Path) -> Result<Vec<LocalChat>, String> {
    let mut paths = vec![];
    files(root, 0, &mut 0, &mut paths);
    paths.sort_by_key(|p| std::cmp::Reverse(p.metadata().and_then(|m| m.modified()).ok()));
    paths.truncate(256);
    let mut budget = 192 * 1024 * 1024;
    let mut result = vec![];
    let mut global_requests: HashMap<String, UsageGroup> = HashMap::new();
    let mut names = crate::ai_titles::index(provider, root);
    if provider == Provider::Claude {
        let parents: HashSet<_> = paths.iter().filter_map(|p| p.parent()).collect();
        for parent in parents {
            names.extend(crate::ai_titles::claude_index(parent));
        }
    }
    for path in paths {
        if budget == 0 {
            break;
        }
        let mut id = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        if provider == Provider::Codex {
            if let Some(candidate) = id.get(id.len().saturating_sub(36)..) {
                if candidate.len() == 36
                    && candidate.bytes().enumerate().all(|(i, b)| {
                        if [8, 13, 18, 23].contains(&i) {
                            b == b'-'
                        } else {
                            b.is_ascii_hexdigit()
                        }
                    })
                {
                    id = candidate.into();
                }
            }
        }
        let mut title = String::new();
        let mut proj = String::new();
        let mut requests: HashMap<String, UsageGroup> = HashMap::new();
        let mut dates: HashMap<String, String> = HashMap::new();
        lines_cap(
            &path,
            &mut budget,
            if provider == Provider::Codex {
                512 * 1024
            } else {
                64 * 1024 * 1024
            },
            |v| {
                if provider == Provider::Claude {
                    if let Some(s) = v["sessionId"].as_str() {
                        id = s.into();
                    }
                    if proj.is_empty() {
                        proj = project(&v["cwd"]);
                    }
                    if let Some(t) = v["aiTitle"].as_str().or_else(|| v["customTitle"].as_str()) {
                        title = t.chars().take(100).collect();
                    }
                    if v["type"] == "summary" {
                        if let Some(name) = v["summary"].as_str().and_then(crate::ai_titles::clean)
                        {
                            title = name;
                        }
                    }
                    if title.is_empty() && v["type"] == "user" {
                        let text = plain(&v["message"]["content"]);
                        title = crate::ai_titles::clean(&text).unwrap_or_default();
                    }
                    if v["type"] == "assistant" {
                        let m = &v["message"];
                        let u = &m["usage"];
                        let Some(model) = m["model"].as_str().filter(|s| !s.starts_with('<'))
                        else {
                            return;
                        };
                        let Some(key) = m["id"].as_str().or_else(|| v["requestId"].as_str()) else {
                            return;
                        };
                        let (Some(input), Some(output), Some(cached), Some(writes)) = (
                            u["input_tokens"].as_u64(),
                            u["output_tokens"].as_u64(),
                            u["cache_read_input_tokens"].as_u64(),
                            u["cache_creation_input_tokens"].as_u64(),
                        ) else {
                            return;
                        };
                        let request_key = format!("{key}|{model}");
                        if let Some(date) = v["timestamp"]
                            .as_str()
                            .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
                        {
                            dates.insert(
                                request_key.clone(),
                                date.with_timezone(&chrono::Local)
                                    .format("%Y-%m-%d")
                                    .to_string(),
                            );
                        }
                        let g = requests.entry(request_key).or_insert_with(|| UsageGroup {
                            model: model.into(),
                            ..Default::default()
                        });
                        g.cache_write_known = true;
                        g.cache_ttl_known |= writes == 0
                            || u.pointer("/cache_creation/ephemeral_1h_input_tokens")
                                .and_then(Value::as_u64)
                                .is_some();
                        g.input = g
                            .input
                            .max(input.saturating_add(cached).saturating_add(writes));
                        g.output = g.output.max(output);
                        g.cached = g.cached.max(cached);
                        g.cache_write = g.cache_write.max(writes);
                        g.cache_write_1h = g.cache_write_1h.max(
                            u.pointer("/cache_creation/ephemeral_1h_input_tokens")
                                .and_then(Value::as_u64)
                                .unwrap_or(0),
                        );
                        g.speed = u["speed"].as_str().unwrap_or("").into();
                    }
                } else {
                    if v["type"] == "session_meta" {
                        if let Some(s) = v["payload"]["id"].as_str() {
                            id = s.into();
                        }
                        proj = project(&v["payload"]["cwd"]);
                    }
                    if title.is_empty()
                        && v["type"] == "event_msg"
                        && v["payload"]["type"] == "user_message"
                    {
                        title =
                            crate::ai_titles::clean(v["payload"]["message"].as_str().unwrap_or(""))
                                .unwrap_or_default();
                    }
                    if title.is_empty()
                        && v["type"] == "response_item"
                        && v["payload"]["type"] == "message"
                        && v["payload"]["role"] == "user"
                    {
                        title = crate::ai_titles::clean(&plain(&v["payload"]["content"]))
                            .unwrap_or_default();
                    }
                }
            },
        )?;
        if let Some(name) = names.get(&id) {
            title = name.clone();
        }
        if title.trim().is_empty() {
            title = crate::ai_titles::fallback(&proj);
        }
        let mut groups: Vec<UsageGroup> = vec![];
        let mut days: Vec<Daily> = vec![];
        for (key, mut g) in requests {
            g.long_context = Some(crate::ai_cost::long_prompt(&g.model, g.input));
            let old = global_requests.entry(key.clone()).or_default();
            let full = g.clone();
            g.input = full.input.saturating_sub(old.input);
            g.output = full.output.saturating_sub(old.output);
            g.cached = full.cached.saturating_sub(old.cached);
            g.cache_write = full.cache_write.saturating_sub(old.cache_write);
            g.cache_write_1h = full.cache_write_1h.saturating_sub(old.cache_write_1h);
            old.input = old.input.max(full.input);
            old.output = old.output.max(full.output);
            old.cached = old.cached.max(full.cached);
            old.cache_write = old.cache_write.max(full.cache_write);
            old.cache_write_1h = old.cache_write_1h.max(full.cache_write_1h);
            if g.input == 0 && g.output == 0 && g.cached == 0 && g.cache_write == 0 {
                continue;
            }
            if let Some(date) = dates.get(&key) {
                let tokens = g.input.saturating_add(g.output);
                if let Some(d) = days.iter_mut().find(|d| &d.date == date) {
                    d.tokens = d.tokens.saturating_add(tokens);
                } else {
                    days.push(Daily {
                        date: date.clone(),
                        tokens,
                    });
                }
            }
            if let Some(old) = groups.iter_mut().find(|x| {
                x.model == g.model && x.speed == g.speed && x.long_context == g.long_context
            }) {
                old.input = old.input.saturating_add(g.input);
                old.output = old.output.saturating_add(g.output);
                old.cached = old.cached.saturating_add(g.cached);
                old.cache_write_known &= g.cache_write_known;
                old.cache_ttl_known &= g.cache_ttl_known;
                old.cache_write = old.cache_write.saturating_add(g.cache_write);
                old.cache_write_1h = old.cache_write_1h.saturating_add(g.cache_write_1h);
            } else {
                groups.push(g);
            }
        }
        let modified = path
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |t| t.as_secs() as i64);
        let usage = ChatUsage {
            id: id.clone(),
            title: title.clone(),
            project: proj.clone(),
            model: groups.first().map_or(String::new(), |g| g.model.clone()),
            groups,
            ..Default::default()
        };
        if let Some(existing) = result.iter_mut().find(|c: &&mut LocalChat| c.id == id) {
            for g in usage.groups {
                if let Some(old) = existing.usage.groups.iter_mut().find(|x| {
                    x.model == g.model && x.speed == g.speed && x.long_context == g.long_context
                }) {
                    old.input = old.input.saturating_add(g.input);
                    old.output = old.output.saturating_add(g.output);
                    old.cached = old.cached.saturating_add(g.cached);
                    old.cache_write_known &= g.cache_write_known;
                    old.cache_ttl_known &= g.cache_ttl_known;
                    old.cache_write = old.cache_write.saturating_add(g.cache_write);
                    old.cache_write_1h = old.cache_write_1h.saturating_add(g.cache_write_1h);
                } else {
                    existing.usage.groups.push(g);
                }
            }
            for d in days {
                if let Some(old) = existing.days.iter_mut().find(|x| x.date == d.date) {
                    old.tokens = old.tokens.saturating_add(d.tokens);
                } else {
                    existing.days.push(d);
                }
            }
            if path.file_stem().is_some_and(|s| s.to_string_lossy() == id) {
                existing.path = path;
                existing.title = title;
                existing.project = proj;
            }
            existing.modified = existing.modified.max(modified);
        } else {
            result.push(LocalChat {
                id,
                provider,
                title,
                project: proj,
                modified,
                usage,
                days,
                path,
                root: root.into(),
            });
        }
    }
    Ok(result)
}
pub fn load(chat: LocalChat) -> Result<Loaded, String> {
    if !ordinary(&chat.path) || !ordinary(&chat.root) {
        return Err("This local chat is no longer available.".into());
    }
    let root = chat
        .root
        .canonicalize()
        .map_err(|_| "The chat folder is unavailable.")?;
    let path = chat
        .path
        .canonicalize()
        .map_err(|_| "The chat file is unavailable.")?;
    if !path.starts_with(&root) {
        return Err("This chat is outside its provider folder.".into());
    }
    let mut messages = vec![];
    let mut seen = HashSet::new();
    let mut bytes = 0;
    let limited = lines(&path, &mut (64 * 1024 * 1024), |v| {
        let (role, content, key) = if chat.provider == Provider::Claude {
            if v["isSidechain"] == true || !matches!(v["type"].as_str(), Some("user" | "assistant"))
            {
                return;
            }
            (
                v["message"]["role"].as_str().unwrap_or(""),
                plain(&v["message"]["content"]),
                v["uuid"].as_str().unwrap_or("").to_owned(),
            )
        } else {
            if v["type"] != "response_item" || v["payload"]["type"] != "message" {
                return;
            }
            (
                v["payload"]["role"].as_str().unwrap_or(""),
                plain(&v["payload"]["content"]),
                v["payload"]["id"].as_str().unwrap_or("").to_owned(),
            )
        };
        let content = crate::ai_content::readable(role, &content).into_owned();
        if !matches!(role, "user" | "assistant")
            || content.trim().is_empty()
            || (!key.is_empty() && !seen.insert(key))
        {
            return;
        }
        bytes += content.len();
        messages.push(Message {
            role: if role == "user" { "user" } else { "assistant" },
            content,
        });
        while messages.len() > 200 || bytes > 1024 * 1024 {
            bytes -= messages.remove(0).content.len();
        }
    })?;
    Ok(Loaded {
        chat,
        messages,
        note: if limited {
            "Some large records were omitted. Showing bounded text history."
        } else {
            "Read from this PC. Continuing creates a separate Notch conversation."
        }
        .into(),
    })
}
pub fn claude_account(chats: &[LocalChat]) -> Account {
    let mut a=Account{source:"Local Claude Code transcripts · up to 256 sessions / 192 MB; excludes usage not stored on this PC".into(),..Default::default()};
    a.chats = chats.iter().map(|c| c.usage.clone()).collect();
    for chat in chats {
        for day in &chat.days {
            if let Some(d) = a.days.iter_mut().find(|d| d.date == day.date) {
                d.tokens = d.tokens.saturating_add(day.tokens);
            } else {
                a.days.push(day.clone());
            }
        }
    }

    a
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn replayed_fork_history_is_not_counted_twice() {
        let root = std::env::temp_dir().join(format!(
            "notch-fork-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap()
        ));
        std::fs::create_dir_all(&root).unwrap();
        for id in ["one", "two"] {
            let v = json!({"type":"assistant","sessionId":id,"timestamp":"2026-12-01T10:00:00Z","message":{"id":"shared-request","model":"claude-opus-4-8","usage":{"input_tokens":100,"output_tokens":20,"cache_read_input_tokens":200,"cache_creation_input_tokens":40}}});
            std::fs::write(root.join(format!("{id}.jsonl")), format!("{v}\n")).unwrap();
        }
        let chats = scan_root(Provider::Claude, &root).unwrap();
        let sum = chats
            .iter()
            .flat_map(|c| &c.usage.groups)
            .map(|g| g.input + g.output)
            .sum::<u64>();
        assert_eq!(sum, 360);
        assert_eq!(
            chats
                .iter()
                .flat_map(|c| &c.days)
                .map(|d| d.tokens)
                .sum::<u64>(),
            360
        );
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn local_claude_counts_each_response_once_and_ignores_tools_when_loading() {
        let root = std::env::temp_dir().join(format!(
            "notch-local-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let m = json!({"type":"assistant","sessionId":"one","uuid":"reply","message":{"id":"request","model":"claude-opus-4-8","role":"assistant","content":[{"type":"text","text":"Visible answer"},{"type":"thinking","thinking":"Hidden thinking"}],"usage":{"input_tokens":100,"output_tokens":20,"cache_read_input_tokens":200,"cache_creation_input_tokens":40}}});
        let records = [
            json!({"type":"user","sessionId":"one","uuid":"user","message":{"role":"user","content":"Local question"}}),
            m.clone(),
            m,
            json!({"type":"user","message":{"role":"user","content":[{"type":"tool_result","content":"hidden tool"}]}}),
        ];
        std::fs::write(
            root.join("one.jsonl"),
            records.iter().map(|v| format!("{v}\n")).collect::<String>(),
        )
        .unwrap();
        let chats = scan_root(Provider::Claude, &root).unwrap();
        assert_eq!(chats.len(), 1);
        let g = &chats[0].usage.groups[0];
        assert_eq!(
            (g.input, g.output, g.cached, g.cache_write),
            (340, 20, 200, 40)
        );
        let loaded = load(chats[0].clone()).unwrap();
        assert_eq!(loaded.messages.len(), 2);
        assert_eq!(loaded.messages[1].content, "Visible answer");
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 1);
        std::fs::remove_dir_all(root).unwrap();
    }
}
