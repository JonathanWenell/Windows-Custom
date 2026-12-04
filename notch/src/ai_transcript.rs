//! Bounded recent transcript loading and incremental, read-only refresh.
use crate::{ai::*, ai_local::LocalChat};
use serde_json::Value;
use std::{
    collections::{HashSet, VecDeque},
    io::{Read, Seek, SeekFrom},
    path::PathBuf,
    time::SystemTime,
};
const WINDOW: u64 = 64 * 1024 * 1024;
const CATCH_UP: u64 = 8 * 1024 * 1024;
const RECORD: usize = 1024 * 1024;
#[derive(Clone)]
struct Cursor {
    offset: u64,
    len: u64,
    modified: Option<SystemTime>,
    created: u64,
    discard: bool,
}
#[derive(Clone)]
pub struct Loaded {
    pub chat: LocalChat,
    pub messages: Vec<Message>,
    pub progress: Vec<bool>,
    pub note: String,
    pub updated: Option<i64>,
    cursor: Option<Cursor>,
    seen: VecDeque<String>,
    keys: Vec<String>,
    limited: bool,
}
impl Loaded {
    pub fn preview(chat: LocalChat, messages: Vec<Message>) -> Self {
        let count = messages.len();
        Self {
            progress: vec![false; messages.len()],
            chat,
            messages,
            note: "Preview conversation".into(),
            updated: None,
            cursor: None,
            seen: VecDeque::new(),
            keys: vec![String::new(); count],
            limited: false,
        }
    }
    pub fn same_text(&self, other: &Self) -> bool {
        self.progress == other.progress
            && self
                .messages
                .iter()
                .map(|m| (m.role, &m.content))
                .eq(other.messages.iter().map(|m| (m.role, &m.content)))
    }
    pub fn conversation(&self) -> Vec<Message> {
        self.messages
            .iter()
            .zip(&self.progress)
            .filter(|(_, progress)| !**progress)
            .map(|(m, _)| m.clone())
            .collect()
    }
}
fn checked_path(chat: &LocalChat) -> Result<PathBuf, String> {
    if !crate::ai_local::ordinary(&chat.path) || !crate::ai_local::ordinary(&chat.root) {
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
    if !path.starts_with(root) {
        return Err("This chat is outside its provider folder.".into());
    }
    Ok(path)
}
pub fn load(chat: LocalChat) -> Result<Loaded, String> {
    let mut loaded = Loaded::preview(chat, vec![]);
    read(&mut loaded)?;
    Ok(loaded)
}
pub fn refresh(old: &Loaded) -> Result<Option<Loaded>, String> {
    use std::os::windows::fs::MetadataExt;
    let Some(cursor) = &old.cursor else {
        return Ok(None);
    };
    let path = checked_path(&old.chat)?;
    let meta = path
        .metadata()
        .map_err(|_| "The chat file is unavailable.")?;
    if meta.len() == cursor.len
        && meta.modified().ok() == cursor.modified
        && meta.creation_time() == cursor.created
    {
        return Ok(None);
    }
    let mut loaded = old.clone();
    read(&mut loaded)?;
    Ok(Some(loaded))
}
fn read(loaded: &mut Loaded) -> Result<(), String> {
    use std::os::windows::fs::MetadataExt;
    let path = checked_path(&loaded.chat)?;
    let mut file = std::fs::File::open(path).map_err(|_| "Couldn’t open this local chat.")?;
    let meta = file.metadata().map_err(|_| "Couldn’t inspect this chat.")?;
    let len = meta.len();
    let previous = loaded.cursor.as_ref();
    let append = previous.is_some_and(|c| {
        len > c.len
            && c.offset <= len
            && meta.creation_time() == c.created
            && len - c.offset <= CATCH_UP
    });
    let start = if append {
        previous.unwrap().offset
    } else {
        len.saturating_sub(WINDOW)
    };
    let mut discard = if append {
        previous.unwrap().discard
    } else {
        false
    };
    if !append {
        loaded.messages.clear();
        loaded.keys.clear();
        loaded.progress.clear();
        loaded.seen.clear();
        loaded.updated = None;
        loaded.limited = start > 0;
        if start > 0 {
            file.seek(SeekFrom::Start(start - 1))
                .map_err(|_| "Couldn’t seek in this chat.")?;
            let mut byte = [0];
            file.read_exact(&mut byte)
                .map_err(|_| "The chat changed while opening. Refresh it again.")?;
            discard = byte[0] != b'\n';
        }
    }
    file.seek(SeekFrom::Start(start))
        .map_err(|_| "Couldn’t seek in this chat.")?;
    let mut bytes = Vec::new();
    file.take(len - start)
        .read_to_end(&mut bytes)
        .map_err(|_| "Couldn’t read this local chat.")?;
    let mut consumed = 0;
    let mut total = loaded
        .messages
        .iter()
        .map(|m| m.content.len())
        .sum::<usize>();
    let mut seen: HashSet<String> = loaded.seen.iter().cloned().collect();
    for line in bytes.split_inclusive(|b| *b == b'\n') {
        let newline = line.last() == Some(&b'\n');
        if discard {
            consumed += line.len();
            if newline {
                discard = false;
            }
            continue;
        }
        if line.len() > RECORD {
            loaded.limited = true;
            consumed += line.len();
            discard = !newline;
            continue;
        }
        match serde_json::from_slice::<Value>(line) {
            Ok(value) => {
                if let Some((message, progress, key, updated)) =
                    record(loaded.chat.provider, &value)
                {
                    if let Some(i) = (!key.is_empty())
                        .then(|| loaded.keys.iter().position(|k| k == &key))
                        .flatten()
                    {
                        total = total - loaded.messages[i].content.len() + message.content.len();
                        loaded.messages[i] = message;
                        loaded.progress[i] = progress;
                        if updated.is_some() {
                            loaded.updated = updated;
                        }
                    } else if key.is_empty() || seen.insert(key.clone()) {
                        loaded.keys.push(key.clone());
                        if !key.is_empty() {
                            loaded.seen.push_back(key);
                            while loaded.seen.len() > 2048 {
                                if let Some(old) = loaded.seen.pop_front() {
                                    seen.remove(&old);
                                }
                            }
                        }
                        total += message.content.len();
                        loaded.messages.push(message);
                        loaded.progress.push(progress);
                        if updated.is_some() {
                            loaded.updated = updated;
                        }
                    }
                    while loaded.messages.len() > 200 || total > 1024 * 1024 {
                        total -= loaded.messages.remove(0).content.len();
                        loaded.progress.remove(0);
                        loaded.keys.remove(0);
                        loaded.limited = true;
                    }
                }
                consumed += line.len();
            }
            Err(_) if newline => consumed += line.len(),
            // A writer may have appended half a JSON record. Retry that record
            // on the next change, rather than losing it or displaying fragments.
            Err(_) => break,
        }
    }
    loaded.cursor = Some(Cursor {
        offset: start + consumed as u64,
        len,
        modified: meta.modified().ok(),
        created: meta.creation_time(),
        discard,
    });
    loaded.chat.modified = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map_or(loaded.chat.modified, |t| t.as_secs() as i64);
    loaded.note=if loaded.limited{"Recent text history · latest 200 messages / 1 MiB · large records omitted when needed. Original provider history is unchanged."}else{"Read from this PC · updates while open. Continuing creates a separate Notch conversation."}.into();
    Ok(())
}
fn record(provider: Provider, v: &Value) -> Option<(Message, bool, String, Option<i64>)> {
    let (payload, key) = if provider == Provider::Claude {
        if v["isSidechain"] == true || !matches!(v["type"].as_str(), Some("user" | "assistant")) {
            return None;
        }
        (&v["message"], v["uuid"].as_str().unwrap_or(""))
    } else {
        if v["type"] != "response_item" || v["payload"]["type"] != "message" {
            return None;
        }
        (&v["payload"], v["payload"]["id"].as_str().unwrap_or(""))
    };
    let role = payload["role"].as_str()?;
    if !matches!(role, "user" | "assistant") {
        return None;
    }
    let phase = payload["phase"]
        .as_str()
        .or_else(|| payload["channel"].as_str())
        .unwrap_or("");
    if matches!(phase, "analysis" | "reasoning") {
        return None;
    }
    let text = crate::ai_local::plain(&payload["content"]);
    let content = crate::ai_content::readable(role, &text).into_owned();
    if content.trim().is_empty() {
        return None;
    }
    let timestamp = v["timestamp"]
        .as_str()
        .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
        .map(|t| t.timestamp());
    Some((
        Message {
            role: if role == "user" { "user" } else { "assistant" },
            content,
        },
        role == "assistant" && phase == "commentary",
        if key.is_empty() {
            String::new()
        } else {
            format!("{role}:{}", key.chars().take(256).collect::<String>())
        },
        timestamp,
    ))
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::Write;
    fn root() -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "notch-recent-chat-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap()
        ));
        std::fs::create_dir_all(&root).unwrap();
        root
    }
    fn message(id: &str, text: &str, phase: &str) -> String {
        format!(
            "{}\n",
            json!({"type":"response_item","timestamp":"2026-12-04T11:00:00Z","payload":{"type":"message","id":id,"role":"assistant","phase":phase,"content":[{"type":"output_text","text":text}]}})
        )
    }
    #[test]
    fn a_log_larger_than_the_read_limit_loads_its_newest_reply() {
        let root = root();
        let path = root.join("one.jsonl");
        let mut file = std::fs::File::create(&path).unwrap();
        file.write_all(message("old", "Old reply", "final_answer").as_bytes())
            .unwrap();
        file.set_len(WINDOW + 8 * 1024 * 1024).unwrap();
        file.seek(SeekFrom::End(0)).unwrap();
        file.write_all(
            format!(
                "\n{}",
                message("new", "**Latest reply**\n\n- A clear point", "final_answer")
            )
            .as_bytes(),
        )
        .unwrap();
        drop(file);
        let chat = crate::ai_local::test_chat(Provider::Codex, &root, &path);
        let loaded = load(chat).unwrap();
        assert_eq!(loaded.messages.len(), 1);
        assert!(loaded.messages[0].content.contains("Latest reply"));
        assert!(loaded.limited);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn appends_and_partial_records_update_once_and_truncation_resets_the_reader() {
        let root = root();
        let path = root.join("one.jsonl");
        std::fs::write(&path, message("one", "Working on it", "commentary")).unwrap();
        let chat = crate::ai_local::test_chat(Provider::Codex, &root, &path);
        let first = load(chat).unwrap();
        assert_eq!(first.progress, vec![true]);
        let complete = message("two", "**Done**\n\n- Finished", "final_answer");
        let middle = complete.len() / 2;
        std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap()
            .write_all(&complete.as_bytes()[..middle])
            .unwrap();
        let partial = refresh(&first).unwrap().unwrap();
        assert_eq!(partial.messages.len(), 1);
        std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap()
            .write_all(&complete.as_bytes()[middle..])
            .unwrap();
        let latest = refresh(&partial).unwrap().unwrap();
        assert_eq!(latest.messages.len(), 2);
        assert_eq!(latest.progress, vec![true, false]);
        assert!(refresh(&latest).unwrap().is_none());
        assert_eq!(latest.conversation().len(), 1);
        std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap()
            .write_all(message("two", "**Updated final**", "final_answer").as_bytes())
            .unwrap();
        let edited = refresh(&latest).unwrap().unwrap();
        assert_eq!(edited.messages.len(), 2);
        assert_eq!(edited.messages[1].content, "**Updated final**");
        std::fs::write(&path, message("new", "Replacement", "final_answer")).unwrap();
        let reset = refresh(&latest).unwrap().unwrap();
        assert_eq!(reset.messages.len(), 1);
        assert_eq!(reset.messages[0].content, "Replacement");
        std::fs::remove_dir_all(root).unwrap();
    }
}
