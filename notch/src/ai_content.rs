//! Presentation of provider transcript records. Original history is never rewritten.
use std::borrow::Cow;

pub fn readable<'a>(role: &str, text: &'a str) -> Cow<'a, str> {
    let record = message_record(role, text);
    match crate::ai_attachments::clean(&record) {
        Cow::Owned(text) => Cow::Owned(text),
        Cow::Borrowed(_) => record,
    }
}
fn message_record<'a>(role: &str, text: &'a str) -> Cow<'a, str> {
    if role != "user" {
        return Cow::Borrowed(text);
    }
    let raw = text.trim();
    let wrapped = raw
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(raw)
        .trim();
    let normalized;
    let source = if wrapped.starts_with("\\<") || wrapped.starts_with("&lt;") {
        normalized = wrapped
            .replace("\\<", "<")
            .replace("\\>", ">")
            .replace("&lt;", "<")
            .replace("&gt;", ">");
        normalized.as_str()
    } else {
        wrapped
    };
    const OPEN: &str = "<send_user_message_question_reply>";
    if let Some(body) = source.strip_prefix(OPEN) {
        let body = body
            .split("</send_user_message_question_reply>")
            .next()
            .unwrap_or(body)
            .trim();
        if let Ok(rows) = serde_json::from_str::<serde_json::Value>(body) {
            let mut replies = vec![];
            for row in rows.as_array().into_iter().flatten().take(20) {
                let answer = row["answer"].as_str().unwrap_or("").trim();
                if answer.is_empty() {
                    continue;
                }
                let question = row["question"].as_str().unwrap_or("").trim();
                replies.push(if question.is_empty() {
                    answer.to_owned()
                } else {
                    format!("{question}\n\n{answer}")
                });
            }
            return Cow::Owned(replies.join("\n\n"));
        }
        // Some older exports contain an unescaped nested questionItemId. Read
        // standalone JSON answer strings without interpreting that metadata.
        let answers: Vec<_> = body
            .match_indices("\"answer\"")
            .filter_map(|(i, _)| {
                let rest = body[i + 8..].trim_start().strip_prefix(':')?.trim_start();
                serde_json::Deserializer::from_str(rest)
                    .into_iter::<serde_json::Value>()
                    .next()?
                    .ok()?
                    .as_str()
                    .map(str::to_owned)
            })
            .collect();
        return Cow::Owned(answers.join("\n\n"));
    }
    if [
        "<environment_context>",
        "<turn_aborted>",
        "<system-reminder>",
        "<local-command-caveat>",
        "<permissions instructions>",
        "<collaboration_mode>",
    ]
    .iter()
    .any(|tag| source.starts_with(tag))
    {
        return Cow::Borrowed("");
    }
    Cow::Borrowed(text)
}
pub fn conversation<'a>(
    messages: impl IntoIterator<Item = (&'a str, &'a str)>,
    provider: crate::ai::Provider,
) -> String {
    messages
        .into_iter()
        .filter_map(|(role, text)| {
            let text = readable(role, text);
            let text = crate::ai_attachments::copy_text(&text);
            (!text.trim().is_empty()).then(|| {
                format!(
                    "{}\n\n{}",
                    if role == "user" {
                        "You"
                    } else if role == "progress" {
                        "Activity"
                    } else {
                        provider.label()
                    },
                    text.trim()
                )
            })
        })
        .collect::<Vec<_>>()
        .join("\n\n---\n\n")
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn question_replies_keep_the_answer_and_context_without_transport_fields() {
        let body = r#"[{"questionItemId":"internal-id","question":"Which provider?","answer":"Let the user decide."}]"#;
        for text in [
            format!("<send_user_message_question_reply>{body}</send_user_message_question_reply>"),
            format!(
                "[\\<send_user_message_question_reply>{body}\\</send_user_message_question_reply>]"
            ),
        ] {
            assert_eq!(
                readable("user", &text),
                "Which provider?\n\nLet the user decide."
            );
        }
        assert_eq!(
            readable(
                "user",
                "<environment_context>metadata</environment_context>"
            ),
            ""
        );
        assert_eq!(
            readable(
                "user",
                "Explain `<send_user_message_question_reply>` in this code."
            ),
            "Explain `<send_user_message_question_reply>` in this code."
        );
        assert_eq!(
            readable("assistant", "<example>literal</example>"),
            "<example>literal</example>"
        );
        assert_eq!(
            readable(
                "user",
                r#"<send_user_message_question_reply>[{"questionItemId":"["request_user_input_async","call",0]","answer":"Keep this answer"}]</send_user_message_question_reply>"#
            ),
            "Keep this answer"
        );
    }
    #[test]
    fn whole_conversation_copy_keeps_code_and_links_and_omits_internal_records() {
        let text = conversation(
            [
                (
                    "user",
                    "<environment_context>private metadata</environment_context>",
                ),
                ("user", "Question"),
                (
                    "assistant",
                    "```rust\nlet n = 1;\n```\n[Docs](https://example.com)",
                ),
            ],
            crate::ai::Provider::Claude,
        );
        assert!(text.starts_with("You\n\nQuestion"));
        assert!(text.contains("Claude\n\n```rust\nlet n = 1;\n```"));
        assert!(text.contains("[Docs](https://example.com)"));
        assert!(!text.contains("private metadata"));
    }
}
