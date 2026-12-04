//! Human-readable labels from provider metadata, with a first-prompt fallback.
use crate::ai::Provider;
use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Read},
    path::Path,
};
pub fn clean(text: &str) -> Option<String> {
    let start = text.trim().trim_start_matches('[').trim_start_matches('\\');
    if start.starts_with("<send_user_message_question_reply>")
        || start.starts_with("&lt;send_user_message_question_reply&gt;")
    {
        return None;
    }
    let readable = crate::ai_content::readable("user", text);
    let text = readable.as_ref();
    let text = text.split("My request:").nth(1).unwrap_or(text).trim();
    if text.starts_with('<') || text.starts_with("# AGENTS") {
        return None;
    }
    let line = text
        .lines()
        .map(str::trim)
        .find(|s| !s.is_empty() && !s.starts_with("# Files mentioned") && !s.starts_with("!["))?;
    let title = line
        .trim_start_matches(['#', '*', ' ', '-'])
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    (!title.is_empty()).then(|| title.chars().take(90).collect())
}
pub fn fallback(project: &str) -> String {
    if project.trim().is_empty() {
        "Untitled conversation".into()
    } else {
        format!("{} conversation", project.trim())
    }
}
pub fn current(messages: &[crate::ai::Message]) -> String {
    messages
        .iter()
        .filter(|m| m.role == "user")
        .find_map(|m| clean(&m.content))
        .unwrap_or_else(|| "New chat".into())
}
pub fn index(provider: Provider, root: &Path) -> HashMap<String, String> {
    let mut titles = HashMap::new();
    if provider == Provider::Codex {
        if let Some(parent) = root.parent() {
            if let Ok(file) = std::fs::File::open(parent.join("session_index.jsonl")) {
                for line in BufReader::new(file.take(4 * 1024 * 1024))
                    .lines()
                    .take(8192)
                    .flatten()
                {
                    if line.len() > 16 * 1024 {
                        continue;
                    }
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) {
                        if let (Some(id), Some(title)) =
                            (v["id"].as_str(), v["thread_name"].as_str().and_then(clean))
                        {
                            titles.insert(id.into(), title);
                        }
                    }
                }
            }
        }
    }
    titles
}
pub fn claude_index(parent: &Path) -> HashMap<String, String> {
    let mut titles = HashMap::new();
    if let Ok(file) = std::fs::File::open(parent.join("sessions-index.json")) {
        if let Ok(v) = serde_json::from_reader::<_, serde_json::Value>(file.take(2 * 1024 * 1024)) {
            for entry in v["entries"].as_array().into_iter().flatten().take(2048) {
                if let (Some(id), Some(title)) = (
                    entry["sessionId"].as_str(),
                    ["customTitle", "summary", "firstPrompt"]
                        .iter()
                        .find_map(|key| entry[*key].as_str().and_then(clean)),
                ) {
                    titles.insert(id.into(), title);
                }
            }
        }
    }
    titles
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn empty_custom_titles_fall_back_to_the_readable_provider_summary() {
        let root = std::env::temp_dir().join(format!("notch-claude-titles-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("sessions-index.json"), r#"{"entries":[{"sessionId":"one","customTitle":"  ","summary":"Improve the AI reading area","firstPrompt":"fallback"}]}"#).unwrap();
        assert_eq!(claude_index(&root)["one"], "Improve the AI reading area");
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn prompts_and_user_titles_are_readable_without_internal_context() {
        assert_eq!(
            clean("<environment_context>secret cwd</environment_context>"),
            None
        );
        assert_eq!(
            clean("## My request:\n\nMake the timer easier to use\nextra"),
            Some("Make the timer easier to use".into())
        );
        assert_eq!(clean("  # A   clear title  "), Some("A clear title".into()));
        assert!(!fallback("project").contains("Chat 01"));
        assert_eq!(
            clean(
                "Improve the layout\n\n<image name=[Image #1] path=\"C:\\Example\\image.png\"> </image>"
            ),
            Some("Improve the layout".into())
        );
    }
    #[test]
    fn codex_index_names_override_ids_and_newer_names_win() {
        let root = std::env::temp_dir().join(format!("notch-title-index-{}", std::process::id()));
        std::fs::create_dir_all(root.join("sessions")).unwrap();
        std::fs::write(root.join("session_index.jsonl"),"{\"id\":\"one\",\"thread_name\":\"Old name\"}\n{\"id\":\"one\",\"thread_name\":\"Readable workspace\"}\n").unwrap();
        assert_eq!(
            index(Provider::Codex, &root.join("sessions"))["one"],
            "Readable workspace"
        );
        std::fs::remove_dir_all(root).unwrap();
    }
}
