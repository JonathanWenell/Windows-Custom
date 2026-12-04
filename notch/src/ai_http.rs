use crate::ai::*;
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Read},
    path::Path,
    time::Duration,
};

fn agent(local: bool) -> ureq::Agent {
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(180)))
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_response(Some(Duration::from_secs(60)))
        .max_redirects(0)
        .https_only(!local);
    (if local { config.proxy(None) } else { config })
        .build()
        .into()
}
pub fn local_base(input: &str) -> Result<String, String> {
    let url = url::Url::parse(input).map_err(|_| "Enter a valid local server address.")?;
    if !["http", "https"].contains(&url.scheme())
        || !matches!(
            url.host_str(),
            Some("localhost" | "127.0.0.1" | "[::1]" | "::1")
        )
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err("Local models must use localhost, 127.0.0.1 or [::1], without credentials or query parameters.".into());
    }
    Ok(input
        .trim_end_matches('/')
        .trim_end_matches("/v1")
        .to_owned())
}
fn network_error(error: ureq::Error) -> String {
    match error {
        ureq::Error::StatusCode(401|403)=>"Sign-in or API key was rejected. Reconnect this provider.".into(),
        ureq::Error::StatusCode(402)=>"This provider's credit or spending limit has been reached.".into(),
        ureq::Error::StatusCode(429)=>"This provider's rate limit has been reached. Wait for it to reset.".into(),
        ureq::Error::StatusCode(404)=>"The model or local endpoint wasn't found. Check Connections.".into(),
        _=>"Couldn't reach the provider, or the request timed out. Check Connections and try again.".into(),
    }
}
pub fn read_line(reader: &mut impl BufRead) -> Result<Option<String>, String> {
    let mut bytes = Vec::new();
    let count = reader
        .take(1024 * 1024 + 1)
        .read_until(b'\n', &mut bytes)
        .map_err(|_| "The provider stream was interrupted.")?;
    if count == 0 {
        return Ok(None);
    }
    if bytes.len() > 1024 * 1024 {
        return Err("A provider message exceeded the size limit.".into());
    }
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|_| "The provider sent invalid text.".into())
}
pub fn chat(
    prefs: &Preferences,
    root: &Path,
    messages: &[Message],
    sink: &Sink,
) -> Result<(), String> {
    let model = prefs.model().trim();
    if model.is_empty() {
        return Err("Choose a model in Connections first.".into());
    }
    let local = prefs.provider == Provider::Local;
    let ollama = local && prefs.local_api == LocalApi::Ollama;
    let endpoint = if local {
        format!(
            "{}{}",
            local_base(&prefs.local_url)?,
            if ollama {
                "/api/chat"
            } else {
                "/v1/chat/completions"
            }
        )
    } else {
        "https://openrouter.ai/api/v1/chat/completions".into()
    };
    let mut request = agent(local).post(endpoint);
    let key = if local { None } else { Some(read_key(root)?) };
    if let Some(key) = &key {
        request = request.header("Authorization", &format!("Bearer {}", key.as_str()));
    }
    let mut formatted = vec![json!({"role":"system","content":RESPONSE_STYLE})];
    formatted.extend(
        messages
            .iter()
            .map(|message| json!({"role":message.role,"content":message.content})),
    );
    let mut body = json!({"model":model,"messages":formatted,"stream":true});
    if !ollama {
        body["stream_options"] = json!({"include_usage":true});
        body["max_tokens"] = json!(4096);
    } else {
        body["options"] = json!({"num_predict":4096});
    }
    if prefs.provider == Provider::OpenRouter && !prefs.openrouter_effort.is_empty() {
        body["reasoning"] = json!({"effort":prefs.openrouter_effort});
    }
    if sink.cancelled() {
        return Err("Stopped.".into());
    }
    let mut response = request.send_json(body).map_err(network_error)?;
    consume_stream(
        BufReader::new(response.body_mut().as_reader()),
        ollama,
        sink,
    )
}
fn consume_stream(mut reader: impl BufRead, ollama: bool, sink: &Sink) -> Result<(), String> {
    let mut finished = false;
    let mut usage = None;
    let mut total = 0usize;
    while let Some(line) = read_line(&mut reader)? {
        if sink.cancelled() {
            return Err("Stopped.".into());
        }
        let line = line.trim();
        let data = if ollama {
            line
        } else {
            let Some(data) = line.strip_prefix("data:") else {
                continue;
            };
            data.trim()
        };
        if data == "[DONE]" {
            finished = true;
            break;
        }
        if data.is_empty() {
            continue;
        }
        let value: Value =
            serde_json::from_str(data).map_err(|_| "The provider sent an invalid response.")?;
        if value.get("error").is_some() {
            return Err("The provider couldn't complete this request. Check the model, credits or usage limit.".into());
        }
        let delta = if ollama {
            value.pointer("/message/content")
        } else {
            value.pointer("/choices/0/delta/content")
        };
        if let Some(text) = delta.and_then(Value::as_str) {
            total += text.len();
            if total > 256 * 1024 {
                return Err("The response reached the size limit.".into());
            }
            sink.send(Event::Delta(text.into()));
        }
        if ollama && value["done"] == true {
            usage = Some(Usage {
                input: value["prompt_eval_count"].as_u64().unwrap_or(0),
                output: value["eval_count"].as_u64().unwrap_or(0),
                ..Default::default()
            });
            finished = true;
            break;
        }
        if let Some(u) = value.get("usage").filter(|u| u.is_object()) {
            usage = Some(Usage {
                input: u["prompt_tokens"].as_u64().unwrap_or(0),
                output: u["completion_tokens"].as_u64().unwrap_or(0),
                cached: u
                    .pointer("/prompt_tokens_details/cached_tokens")
                    .and_then(Value::as_u64)
                    .unwrap_or(0),
                cost: u["cost"].as_f64().filter(|v| v.is_finite() && *v >= 0.0),
            });
        }
    }
    if !finished {
        return Err(
            "The connection ended before the reply finished. The partial reply is kept.".into(),
        );
    }
    if let Some(usage) = usage {
        sink.send(Event::Usage(usage));
    }
    Ok(())
}
fn response_json(response: &mut ureq::http::Response<ureq::Body>) -> Result<Value, String> {
    let mut bytes = Vec::new();
    response
        .body_mut()
        .as_reader()
        .take(4 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Couldn't read the provider response.")?;
    if bytes.len() > 4 * 1024 * 1024 {
        return Err("The provider response was too large.".into());
    }
    serde_json::from_slice(&bytes).map_err(|_| "The provider returned an invalid response.".into())
}
pub fn account(prefs: &Preferences, root: &Path, sink: &Sink) -> Result<(), String> {
    if prefs.provider == Provider::Local {
        let base = local_base(&prefs.local_url)?;
        let ollama = prefs.local_api == LocalApi::Ollama;
        let mut response = agent(true)
            .get(format!(
                "{base}{}",
                if ollama { "/api/tags" } else { "/v1/models" }
            ))
            .call()
            .map_err(network_error)?;
        let value = response_json(&mut response)?;
        let models = value[if ollama { "models" } else { "data" }]
            .as_array()
            .ok_or("The local server didn't return a model list.")?
            .iter()
            .filter_map(|m| m[if ollama { "name" } else { "id" }].as_str())
            .take(200)
            .map(str::to_owned)
            .collect();
        sink.send(Event::Models(models));
        sink.send(Event::Account(Account {
            status: "Local server connected".into(),
            ready: Some(true),
            source: "Live model list · no subscription quota".into(),
            observed: Some(chrono::Utc::now().timestamp()),
            ..Default::default()
        }));
    } else {
        let key = read_key(root)?;
        let mut response = agent(false)
            .get("https://openrouter.ai/api/v1/key")
            .header("Authorization", &format!("Bearer {}", key.as_str()))
            .call()
            .map_err(network_error)?;
        let value = response_json(&mut response)?;
        sink.send(Event::Account(openrouter_account(&value)?));
    }
    Ok(())
}
fn openrouter_account(value: &Value) -> Result<Account, String> {
    let data = value
        .get("data")
        .filter(|v| v.is_object())
        .ok_or("OpenRouter didn't return key usage.")?;
    let budget = data.get("effective_budget").filter(|v| v.is_object());
    let remaining = budget
        .and_then(|b| b["remaining_usd"].as_f64())
        .or_else(|| data["limit_remaining"].as_f64());
    let total = budget
        .and_then(|b| b["limit_usd"].as_f64())
        .or_else(|| data["limit"].as_f64());
    let used = match (remaining, total) {
        (Some(r), Some(t)) if t > 0.0 => Some(((1.0 - r / t) * 100.0).clamp(0.0, 100.0) as f32),
        _ => None,
    };
    Ok(Account {
        status: "OpenRouter connected".into(),
        ready: Some(true),
        source: "Live OpenRouter key / effective budget".into(),
        reported_spend: data["usage"].as_f64().filter(|v| v.is_finite() && *v >= 0.),
        spend_scope: "This API key · all time · excludes external BYOK charges".into(),
        observed: Some(chrono::Utc::now().timestamp()),
        limits: vec![Limit {
            label: if budget.is_some() {
                "Effective budget"
            } else {
                "API key budget"
            }
            .into(),
            used,
            remaining,
            total,
            ..Default::default()
        }],
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn key_spend_is_reported_directly_and_external_byok_is_not_added() {
        let account = openrouter_account(
            &json!({"data":{"usage":18.75,"byok_usage":91.5,"limit":100,"limit_remaining":81.25}}),
        )
        .unwrap();
        assert_eq!(account.reported_spend, Some(18.75));
        assert!(account.spend_scope.contains("API key"));
        let zero = openrouter_account(&json!({"data":{"usage":0}})).unwrap();
        assert_eq!(zero.reported_spend, Some(0.));
        let unknown = openrouter_account(&json!({"data":{}})).unwrap();
        assert_eq!(unknown.reported_spend, None);
    }
    fn sink() -> (Sink, std::sync::mpsc::Receiver<Event>) {
        let (tx, rx) = std::sync::mpsc::channel();
        (
            Sink {
                tx,
                ctx: egui::Context::default(),
                cancel: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            },
            rx,
        )
    }
    #[test]
    fn sse_reports_text_and_usage_once_and_rejects_a_truncated_response() {
        let (sink, rx) = sink();
        let source = "data: {\"choices\":[{\"delta\":{\"content\":\"Hello 世界\"}}]}\n\ndata: {\"choices\":[],\"usage\":{\"prompt_tokens\":12,\"completion_tokens\":3,\"cost\":0.002}}\n\ndata: [DONE]\n";
        consume_stream(BufReader::with_capacity(2, source.as_bytes()), false, &sink).unwrap();
        let events: Vec<_> = rx.try_iter().collect();
        assert_eq!(
            events
                .iter()
                .filter(|e| matches!(e, Event::Usage(_)))
                .count(),
            1
        );
        assert!(
            events
                .iter()
                .any(|e| matches!(e,Event::Delta(text) if text=="Hello 世界"))
        );
        assert!(
            consume_stream(
                BufReader::new("data: {\"choices\":[]}\n".as_bytes()),
                false,
                &sink
            )
            .is_err()
        );
    }
    #[test]
    fn real_loopback_ollama_transport_sends_only_messages_and_counts_reported_tokens() {
        use std::{io::Write, net::TcpListener};
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut headers = String::new();
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if line == "\r\n" {
                    break;
                }
                headers.push_str(&line);
            }
            assert!(headers.starts_with("POST /api/chat "));
            let length = headers
                .lines()
                .find_map(|line| {
                    line.to_ascii_lowercase()
                        .strip_prefix("content-length:")
                        .and_then(|v| v.trim().parse::<usize>().ok())
                })
                .unwrap();
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            let value: Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(value["messages"][0]["role"], "system");
            assert!(
                value["messages"][0]["content"]
                    .as_str()
                    .unwrap()
                    .contains("Markdown")
            );
            assert_eq!(value["messages"][1]["content"], "test question");
            assert!(value.get("tools").is_none());
            assert!(value.get("files").is_none());
            let reply = "{\"message\":{\"content\":\"Hej 世界\"},\"done\":false}\n{\"message\":{\"content\":\"\"},\"done\":true,\"prompt_eval_count\":8,\"eval_count\":4}\n";
            write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",reply.len()).unwrap();
        });
        let prefs = Preferences {
            provider: Provider::Local,
            local_url: format!("http://127.0.0.1:{port}"),
            local_model: "fixture-model".into(),
            ..Default::default()
        };
        let (sink, rx) = sink();
        chat(
            &prefs,
            Path::new("unused"),
            &[Message {
                role: "user",
                content: "test question".into(),
            }],
            &sink,
        )
        .unwrap();
        server.join().unwrap();
        let events: Vec<_> = rx.try_iter().collect();
        assert!(
            events
                .iter()
                .any(|e| matches!(e,Event::Delta(text) if text=="Hej 世界"))
        );
        assert!(events.iter().any(|e| matches!(
            e,
            Event::Usage(Usage {
                input: 8,
                output: 4,
                ..
            })
        )));
    }
    #[test]
    fn local_connections_are_restricted_to_loopback_without_credentials() {
        assert_eq!(
            local_base("http://localhost:1234/v1").unwrap(),
            "http://localhost:1234"
        );
        assert!(local_base("http://[::1]:11434").is_ok());
        for url in [
            "https://evil.example",
            "http://127.0.0.1.evil.example",
            "file:///test",
            "http://user:pass@localhost",
            "http://localhost/?key=a",
        ] {
            assert!(local_base(url).is_err());
        }
    }
    #[test]
    fn effective_budget_wins_and_unknown_limits_are_not_fabricated() {
        let account=openrouter_account(&json!({"data":{"limit":100,"limit_remaining":80,"effective_budget":{"limit_usd":50,"remaining_usd":10}}})).unwrap();
        assert_eq!(account.limits[0].remaining, Some(10.0));
        assert_eq!(account.limits[0].used, Some(80.0));
        let unknown =
            openrouter_account(&json!({"data":{"limit":null,"limit_remaining":null}})).unwrap();
        assert_eq!(unknown.limits[0].used, None);
    }
    #[test]
    fn bounded_lines_preserve_unicode_even_when_underlying_reads_are_tiny() {
        let source = "data: {\"text\":\"héj 世界\"}\n";
        let mut reader = BufReader::with_capacity(1, source.as_bytes());
        assert_eq!(read_line(&mut reader).unwrap().unwrap(), source);
        assert!(read_line(&mut BufReader::new(vec![b'x'; 1024 * 1024 + 2].as_slice())).is_err());
    }
}
