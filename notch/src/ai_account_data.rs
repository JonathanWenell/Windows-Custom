use crate::ai::*;
use serde_json::Value;
pub fn models(v: &Value) -> Vec<ModelOption> {
    v["data"]
        .as_array()
        .into_iter()
        .flatten()
        .take(64)
        .filter_map(|m| {
            Some(ModelOption {
                id: m["model"].as_str().or_else(|| m["id"].as_str())?.into(),
                default: m["isDefault"] == true,
                efforts: m["supportedReasoningEfforts"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|e| e["reasoningEffort"].as_str())
                    .filter(|e| {
                        e.len() <= 32
                            && e.chars()
                                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                    })
                    .map(str::to_owned)
                    .collect(),
            })
        })
        .collect()
}
pub fn chats(v: &Value, limit: usize) -> Vec<ChatUsage> {
    let mut seen = std::collections::HashSet::new();
    v["data"]
        .as_array()
        .into_iter()
        .flatten()
        .take(limit)
        .filter_map(|t| {
            let id = t["id"].as_str()?;
            if !seen.insert(id.to_owned()) {
                return None;
            }
            let title = t["name"]
                .as_str()
                .or_else(|| t["title"].as_str())
                .or_else(|| t["preview"].as_str())
                .filter(|s| !s.is_empty())
                .and_then(crate::ai_titles::clean)
                .unwrap_or_else(|| "Untitled conversation".into());
            let project = t["cwd"]
                .as_str()
                .and_then(|p| std::path::Path::new(p).file_name())
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default();
            Some(ChatUsage {
                id: id.into(),
                title,
                project,
                model: t["model"].as_str().unwrap_or("").into(),
                ..Default::default()
            })
        })
        .collect()
}
pub fn usage(v: &Value, chat: &mut ChatUsage) -> bool {
    let Some(t) = v["threadUsage"].as_object() else {
        return false;
    };
    if t.get("threadId").and_then(Value::as_str) != Some(chat.id.as_str()) {
        return false;
    }
    let money = |key| t.get(key).and_then(Value::as_u64).map(|v| v as f64 / 1e6);
    chat.estimated_usd = money("estimatedUsageUsdMicros");
    chat.native_usd = money("nativeUsageUsdMicros");
    chat.groups = t
        .get("groups")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(64)
        .filter_map(|g| {
            let cached = g["cachedInputTokens"].as_u64()?;
            let input = g["inputTokens"].as_u64().or_else(|| {
                g["netNewInputTokens"]
                    .as_u64()
                    .map(|n| n.saturating_add(cached))
            })?;
            let output = g["outputTokens"].as_u64()?;
            Some(UsageGroup {
                model: g["model"].as_str().unwrap_or("").into(),
                input,
                cached,
                output,
                speed: g["speed"].as_str().unwrap_or("").into(),
                long_context: g["longContext"].as_bool(),
                cache_write: g["cacheWriteInputTokens"].as_u64().unwrap_or(0),
                cache_write_known: g["cacheWriteInputTokens"].as_u64().is_some(),
                cache_ttl_known: g["cacheWriteInputTokens"].as_u64() == Some(0)
                    || g["cacheWrite12hInputTokens"].as_u64().is_some(),
                cache_write_12h: g["cacheWrite12hInputTokens"].as_u64().unwrap_or(0),
                ..Default::default()
            })
        })
        .collect();
    true
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn usage_rejects_another_chat_and_preserves_unknown_dollars() {
        let mut c = ChatUsage {
            id: "one".into(),
            ..Default::default()
        };
        assert!(!usage(&json!({"threadUsage":{"threadId":"two"}}), &mut c));
        assert!(usage(
            &json!({"threadUsage":{"threadId":"one","estimatedUsageUsdMicros":1234567,"nativeUsageUsdMicros":null,"groups":[{"model":"gpt-6.2-sol","inputTokens":100,"cachedInputTokens":60,"outputTokens":20}]}}),
            &mut c
        ));
        assert_eq!(c.estimated_usd, Some(1.234567));
        assert_eq!(c.native_usd, None);
        assert_eq!(c.groups[0].input, 100);
        assert_eq!(c.groups[0].cached, 60);
    }
    #[test]
    fn duplicate_chat_metadata_does_not_double_count() {
        let c = chats(
            &json!({"data":[{"id":"one","name":"A","cwd":"C:/Projects/One"},{"id":"one","name":"Duplicate"}]}),
            20,
        );
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].project, "One");
    }
    #[test]
    fn unknown_token_components_do_not_become_free_usage() {
        let mut c = ChatUsage {
            id: "one".into(),
            ..Default::default()
        };
        usage(
            &json!({"threadUsage":{"threadId":"one","groups":[{"model":"gpt-6.2-sol","inputTokens":100,"cachedInputTokens":null,"outputTokens":20}]}}),
            &mut c,
        );
        assert!(c.groups.is_empty());
        assert_eq!(crate::ai_cost::chat_estimate(&c), None);
    }
}
