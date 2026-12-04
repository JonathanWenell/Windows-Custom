//! Explicit user-selected conversation exports. Text only; no provider credentials.
use crate::{
    ai::*,
    ai_archive::{ArchivedChat, SavedMessage},
};
use serde_json::Value;
pub fn parse(v: &Value) -> Result<Vec<ArchivedChat>, String> {
    let rows = v
        .as_array()
        .or_else(|| v["conversations"].as_array())
        .ok_or("Choose a Claude or ChatGPT conversations JSON export.")?;
    let mut chats = vec![];
    let now = chrono::Utc::now();
    let base = now.timestamp_micros().max(0) as u64;
    for row in rows.iter().take(100) {
        let mut messages = vec![];
        let provider = if let Some(source) = row["chat_messages"].as_array() {
            for m in source.iter().take(2000) {
                let role = match m["sender"].as_str() {
                    Some("human" | "user") => "user",
                    Some("assistant") => "assistant",
                    _ => continue,
                };
                let text = m["text"].as_str().map(str::to_owned).unwrap_or_else(|| {
                    m["content"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter(|x| x["type"] == "text")
                        .filter_map(|x| x["text"].as_str())
                        .collect::<Vec<_>>()
                        .join("\n")
                });
                push(&mut messages, role, text);
            }
            Provider::Claude
        } else if let Some(mapping) = row["mapping"].as_object() {
            let mut nodes = vec![];
            let mut next = row["current_node"].as_str();
            let mut seen = std::collections::HashSet::new();
            while let Some(id) = next {
                if !seen.insert(id.to_owned()) || nodes.len() >= 2000 {
                    break;
                }
                let Some(node) = mapping.get(id) else {
                    break;
                };
                nodes.push(node);
                next = node["parent"].as_str();
            }
            nodes.reverse();
            for n in nodes {
                let m = &n["message"];
                let Some(role) = m["author"]["role"]
                    .as_str()
                    .filter(|s| matches!(*s, "user" | "assistant"))
                else {
                    continue;
                };
                let text = m["content"]["parts"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join("\n");
                push(&mut messages, role, text);
            }
            Provider::Codex
        } else {
            continue;
        };
        if messages.is_empty() {
            continue;
        }
        let title = row["name"]
            .as_str()
            .or_else(|| row["title"].as_str())
            .unwrap_or("Imported chat")
            .chars()
            .take(100)
            .collect();
        chats.push(ArchivedChat {
            id: base + chats.len() as u64,
            provider,
            title,
            model: String::new(),
            effort: String::new(),
            created: now.timestamp(),
            messages,
            draft: String::new(),
            usage: Usage::default(),
        });
    }
    if chats.is_empty() {
        Err("No readable conversation text was found in this export.".into())
    } else {
        Ok(chats)
    }
}
fn push(messages: &mut Vec<SavedMessage>, role: &str, text: String) {
    let text = crate::ai_content::readable(role, &text);
    if !text.trim().is_empty() {
        messages.push(SavedMessage {
            role: role.into(),
            content: text.chars().take(128 * 1024).collect(),
        });
    }
}
pub fn read(path: &std::path::Path) -> Result<Vec<ArchivedChat>, String> {
    let size = std::fs::metadata(path)
        .map_err(|_| "Couldn’t read this export.")?
        .len();
    if size > 64 * 1024 * 1024 {
        return Err("Choose an export JSON smaller than 64 MB.".into());
    }
    let bytes =
        zeroize::Zeroizing::new(std::fs::read(path).map_err(|_| "Couldn’t read the export.")?);
    let v = serde_json::from_slice(&bytes).map_err(|_| "This export is not valid JSON.")?;
    parse(&v)
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn chatgpt_import_follows_only_the_active_branch() {
        let v = json!([{"title":"Branch","current_node":"b","mapping":{"a":{"parent":null,"message":{"author":{"role":"user"},"content":{"parts":["Question"]}}},"b":{"parent":"a","message":{"author":{"role":"assistant"},"content":{"parts":["Visible answer"]}}},"other":{"parent":"a","message":{"author":{"role":"assistant"},"content":{"parts":["Hidden branch"]}}}}}]);
        let c = parse(&v).unwrap();
        assert_eq!(c[0].messages.len(), 2);
        assert_eq!(c[0].messages[1].content, "Visible answer");
        assert_eq!(c[0].usage.cost, None);
    }
    #[test]
    fn claude_import_accepts_only_user_and_assistant_text() {
        let v = json!([{"name":"Imported","chat_messages":[{"sender":"human","text":"Question"},{"sender":"assistant","text":"Answer"},{"sender":"tool","text":"Not shown"}]}]);
        let c = parse(&v).unwrap();
        assert_eq!(c[0].provider, Provider::Claude);
        assert_eq!(c[0].messages.len(), 2);
    }
}
