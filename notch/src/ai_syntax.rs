//! Bounded background highlighting. Regex parsing never blocks typing or playback.
use egui::{Color32, FontId, TextFormat, text::LayoutJob};
use std::{
    collections::VecDeque,
    hash::{Hash, Hasher},
    sync::{Arc, Mutex, OnceLock, mpsc},
};
struct Job {
    key: u64,
    code: String,
    language: String,
    ctx: egui::Context,
}
struct Entry {
    key: u64,
    bytes: usize,
    value: Option<Arc<LayoutJob>>,
}
struct Worker {
    tx: mpsc::SyncSender<Job>,
    cache: Arc<Mutex<VecDeque<Entry>>>,
}
static WORKER: OnceLock<Worker> = OnceLock::new();
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rust_code_is_colored_by_the_background_worker() {
        let ctx = egui::Context::default();
        let text = "fn main() { let answer = \"hello\"; println!(\"{answer}\"); }\n";
        let until = std::time::Instant::now() + std::time::Duration::from_secs(8);
        let job = loop {
            if let Some(job) = highlighted(text, "rust", &ctx) {
                break job;
            }
            assert!(std::time::Instant::now() < until, "Highlighting timed out");
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        let colors: std::collections::HashSet<_> =
            job.sections.iter().map(|s| s.format.color).collect();
        assert!(colors.len() >= 3, "Code was not syntax colored");
        assert_eq!(job.text, text);
    }
}
fn key(code: &str, language: &str) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    code.hash(&mut h);
    language.hash(&mut h);
    h.finish()
}
pub fn highlighted(code: &str, language: &str, ctx: &egui::Context) -> Option<Arc<LayoutJob>> {
    let worker = WORKER.get_or_init(|| {
        let (tx, rx) = mpsc::sync_channel::<Job>(16);
        let cache = Arc::new(Mutex::new(VecDeque::<Entry>::new()));
        let output = cache.clone();
        std::thread::Builder::new()
            .name("notch-code-colors".into())
            .spawn(move || {
                let syntaxes = syntect::parsing::SyntaxSet::load_defaults_newlines();
                let themes = syntect::highlighting::ThemeSet::load_defaults();
                let theme = &themes.themes["base16-ocean.dark"];
                while let Ok(job) = rx.recv() {
                    let syntax = syntaxes
                        .find_syntax_by_token(&job.language)
                        .unwrap_or_else(|| syntaxes.find_syntax_plain_text());
                    let mut highlighter = syntect::easy::HighlightLines::new(syntax, theme);
                    let mut layout = LayoutJob::default();
                    for (i, line) in syntect::util::LinesWithEndings::from(&job.code).enumerate() {
                        if i < 1000 && line.len() < 2048 {
                            if let Ok(parts) = highlighter.highlight_line(line, &syntaxes) {
                                for (style, text) in parts {
                                    layout.append(
                                        text,
                                        0.,
                                        TextFormat {
                                            font_id: FontId::monospace(13.),
                                            color: Color32::from_rgb(
                                                style.foreground.r,
                                                style.foreground.g,
                                                style.foreground.b,
                                            ),
                                            line_height: Some(19.),
                                            ..Default::default()
                                        },
                                    );
                                }
                                continue;
                            }
                        }
                        layout.append(
                            line,
                            0.,
                            TextFormat {
                                font_id: FontId::monospace(13.),
                                color: Color32::from_gray(218),
                                line_height: Some(19.),
                                ..Default::default()
                            },
                        );
                    }
                    if let Ok(mut cache) = output.lock() {
                        if let Some(entry) = cache.iter_mut().find(|e| e.key == job.key) {
                            entry.value = Some(Arc::new(layout));
                        }
                    }
                    job.ctx.request_repaint();
                }
            })
            .expect("Couldn't start code highlighting");
        Worker { tx, cache }
    });
    let key = key(code, language);
    let mut cache = worker.cache.lock().ok()?;
    if let Some(i) = cache.iter().position(|e| e.key == key) {
        let entry = cache.remove(i).unwrap();
        let value = entry.value.clone();
        cache.push_back(entry);
        return value;
    }
    // Code still renders as plain monospace when it is too large to color.
    if code.len() > 128 * 1024 {
        return None;
    }
    while cache.len() >= 32
        || cache.iter().map(|e| e.bytes).sum::<usize>() + code.len() > 1024 * 1024
    {
        cache.pop_front();
    }
    if worker
        .tx
        .try_send(Job {
            key,
            code: code.into(),
            language: language.into(),
            ctx: ctx.clone(),
        })
        .is_ok()
    {
        cache.push_back(Entry {
            key,
            bytes: code.len(),
            value: None,
        });
    }
    None
}
