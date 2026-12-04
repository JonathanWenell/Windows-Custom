//! Local, bounded previews for image attachments recorded in conversation text.
use egui::{Color32, vec2};
use pulldown_cmark::{Event, Parser, Tag, TagEnd};
use std::{
    borrow::Cow,
    collections::VecDeque,
    io::Read,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock, mpsc},
};
fn attribute(header: &str, name: &str) -> Option<String> {
    let at = header.find(&format!(" {name}="))? + name.len() + 2;
    let value = header[at..].trim_start();
    let (value, end) = if let Some(v) = value.strip_prefix('"') {
        (v, '"')
    } else if let Some(v) = value.strip_prefix('[') {
        (v, ']')
    } else {
        return None;
    };
    Some(value[..value.find(end)?].to_owned())
}
fn local_path(source: &str) -> Option<PathBuf> {
    let uri = url::Url::parse(source).ok()?;
    if uri.scheme() != "file"
        || uri
            .host_str()
            .is_some_and(|h| !h.is_empty() && h != "localhost")
        || uri.query().is_some()
        || uri.fragment().is_some()
    {
        return None;
    }
    let path = uri.to_file_path().ok()?;
    let text = path.to_string_lossy();
    if !path.is_absolute() || text.starts_with("\\\\") || text.starts_with("//") {
        return None;
    }
    matches!(
        path.extension()?.to_str()?.to_ascii_lowercase().as_str(),
        "png" | "jpg" | "jpeg" | "bmp" | "gif" | "webp"
    )
    .then_some(path)
}
pub fn clean(source: &str) -> Cow<'_, str> {
    if !source.contains("<image ") && !source.contains("&lt;image ") {
        return Cow::Borrowed(source);
    }
    let mut protected = vec![];
    let mut fence = None;
    for (event, range) in Parser::new(source).into_offset_iter() {
        match event {
            Event::Start(Tag::CodeBlock(_)) => fence = Some(range.start),
            Event::End(TagEnd::CodeBlock) => {
                if let Some(start) = fence.take() {
                    protected.push(start..range.end);
                }
            }
            Event::Code(_) => protected.push(range),
            _ => {}
        }
    }
    let mut out = String::new();
    let mut offset = 0;
    let mut changed = false;
    while offset < source.len() {
        let tail = &source[offset..];
        let Some((relative, open)) = ["\\<image ", "<image ", "&lt;image "]
            .into_iter()
            .filter_map(|s| tail.find(s).map(|p| (p, s)))
            .min_by_key(|x| x.0)
        else {
            out.push_str(tail);
            break;
        };
        let start = offset + relative;
        if protected.iter().any(|r| r.contains(&start)) {
            let end = start + open.len();
            out.push_str(&source[offset..end]);
            offset = end;
            continue;
        }
        let record = &source[start..];
        let finish = [(">", 1), ("&gt;", 4)]
            .into_iter()
            .filter_map(|(s, n)| record.find(s).map(|p| (p, n)))
            .min_by_key(|x| x.0);
        let Some((header_end, header_close)) = finish.filter(|(n, _)| *n < 8192) else {
            out.push_str(&source[offset..start + open.len()]);
            offset = start + open.len();
            continue;
        };
        let body_start = start + header_end + header_close;
        let close = ["\\</image>", "</image>", "&lt;/image&gt;"]
            .into_iter()
            .filter_map(|s| source[body_start..].find(s).map(|p| (p, s.len())))
            .min_by_key(|x| x.0);
        let Some((body_len, close_len)) = close
            .filter(|(n, _)| *n < 1024 && source[body_start..body_start + *n].trim().is_empty())
        else {
            out.push_str(&source[offset..body_start]);
            offset = body_start;
            continue;
        };
        let header = record[..header_end]
            .replace("\\<", "<")
            .replace("&lt;", "<");
        let (Some(name), Some(path)) = (attribute(&header, "name"), attribute(&header, "path"))
        else {
            out.push_str(&source[offset..body_start]);
            offset = body_start;
            continue;
        };
        let name = if name.starts_with("Image #") && name[7..].bytes().all(|b| b.is_ascii_digit()) {
            name
        } else {
            "Image".into()
        };
        let uri = url::Url::from_file_path(Path::new(&path))
            .ok()
            .filter(|u| local_path(u.as_str()).is_some())
            .map(|u| u.to_string())
            .unwrap_or_else(|| "notch-image:unavailable".into());
        out.push_str(&source[offset..start]);
        out.push_str(&format!("\n\n![{name}]({uri})\n\n"));
        offset = body_start + body_len + close_len;
        changed = true;
    }
    if changed {
        Cow::Owned(out)
    } else {
        Cow::Borrowed(source)
    }
}
/// A text copy contains attachment names, without transport syntax/local paths.
pub fn copy_text(source: &str) -> Cow<'_, str> {
    if !source.contains("![") {
        return Cow::Borrowed(source);
    }
    let mut output = String::new();
    let mut copied = 0;
    let mut image = None;
    for (event, range) in Parser::new(source).into_offset_iter() {
        match event {
            Event::Start(Tag::Image { .. }) => image = Some((range.start, String::new())),
            Event::Text(text) => {
                if let Some((_, label)) = &mut image {
                    label.push_str(&text);
                }
            }
            Event::End(TagEnd::Image) => {
                if let Some((start, label)) = image.take() {
                    output.push_str(&source[copied..start]);
                    output.push_str(&format!(
                        "[{}]",
                        if label.is_empty() { "Image" } else { &label }
                    ));
                    copied = range.end;
                }
            }
            _ => {}
        }
    }
    if copied == 0 {
        return Cow::Borrowed(source);
    }
    output.push_str(&source[copied..]);
    Cow::Owned(output)
}
#[derive(Clone)]
enum Loaded {
    Pending,
    Ready(Arc<crate::model::Pixels>),
    Unavailable,
}
struct Entry {
    path: PathBuf,
    value: Loaded,
    texture: Option<egui::TextureHandle>,
}
struct Job {
    path: PathBuf,
    ctx: egui::Context,
}
struct Worker {
    tx: mpsc::SyncSender<Job>,
    cache: Arc<Mutex<VecDeque<Entry>>>,
}
static WORKER: OnceLock<Worker> = OnceLock::new();
fn decode(path: &Path) -> Option<crate::model::Pixels> {
    use std::os::windows::fs::MetadataExt;
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_file() || meta.file_attributes() & 0x400 != 0 || meta.len() > 16 * 1024 * 1024 {
        return None;
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(16 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() > 16 * 1024 * 1024 {
        return None;
    }
    let image = crate::store::decode_image(&bytes)
        .ok()?
        .thumbnail(720, 480)
        .to_rgba8();
    Some(crate::model::Pixels {
        size: [image.width() as usize, image.height() as usize],
        rgba: image.into_raw(),
    })
}
fn preview(
    path: PathBuf,
    ctx: &egui::Context,
    visible: bool,
) -> (Loaded, Option<egui::TextureHandle>) {
    let worker = WORKER.get_or_init(|| {
        let (tx, rx) = mpsc::sync_channel::<Job>(8);
        let cache = Arc::new(Mutex::new(VecDeque::<Entry>::new()));
        let output = cache.clone();
        std::thread::Builder::new()
            .name("notch-chat-images".into())
            .spawn(move || {
                while let Ok(job) = rx.recv() {
                    let value = decode(&job.path)
                        .map(|p| Loaded::Ready(Arc::new(p)))
                        .unwrap_or(Loaded::Unavailable);
                    if let Ok(mut cache) = output.lock() {
                        if let Some(e) = cache.iter_mut().find(|e| e.path == job.path) {
                            e.value = value;
                        }
                    }
                    job.ctx.request_repaint();
                }
            })
            .expect("Couldn't start attachment previews");
        Worker { tx, cache }
    });
    let Ok(mut cache) = worker.cache.lock() else {
        return (Loaded::Unavailable, None);
    };
    if let Some(i) = cache.iter().position(|e| e.path == path) {
        let mut entry = cache.remove(i).unwrap();
        if visible && entry.texture.is_none() {
            if let Loaded::Ready(p) = &entry.value {
                entry.texture = Some(ctx.load_texture(
                    "chat-image",
                    egui::ColorImage::from_rgba_unmultiplied(p.size, &p.rgba),
                    egui::TextureOptions::LINEAR,
                ));
            }
        }
        let result = (entry.value.clone(), entry.texture.clone());
        cache.push_back(entry);
        return result;
    }
    if visible
        && worker
            .tx
            .try_send(Job {
                path: path.clone(),
                ctx: ctx.clone(),
            })
            .is_ok()
    {
        while cache.len() >= 16 {
            cache.pop_front();
        }
        cache.push_back(Entry {
            path,
            value: Loaded::Pending,
            texture: None,
        });
    }
    (Loaded::Pending, None)
}
pub fn show(ui: &mut egui::Ui, label: &str, source: &str, allow_local: bool) {
    let label = if label.is_empty() { "Image" } else { label };
    let path = allow_local.then(|| local_path(source)).flatten();
    // Schedule reads for visible user attachments only. No URLs are fetched.
    let visible = ui.is_rect_visible(egui::Rect::from_min_size(
        ui.cursor().min,
        vec2(ui.available_width(), 180.),
    ));
    let (state, texture) = path
        .clone()
        .map(|p| preview(p, ui.ctx(), visible))
        .unwrap_or((Loaded::Unavailable, None));
    let height = if matches!(state, Loaded::Unavailable) {
        30.
    } else {
        182.
    };
    let (rect, response) = ui.allocate_exact_size(
        vec2(ui.available_width().min(280.), height),
        egui::Sense::click(),
    );
    ui.painter().rect_filled(rect, 8, Color32::from_gray(20));
    ui.painter().rect_stroke(
        rect,
        8,
        egui::Stroke::new(1_f32, Color32::from_gray(38)),
        egui::StrokeKind::Inside,
    );
    if let Some(texture) = texture {
        ui.ctx()
            .data_mut(|d| d.insert_temp(egui::Id::new("ai-attachment-visible"), true));
        let picture = egui::Rect::from_min_max(rect.min + vec2(8., 8.), rect.max - vec2(8., 28.));
        ui.put(
            picture,
            egui::Image::new(&texture)
                .fit_to_exact_size(picture.size())
                .maintain_aspect_ratio(true)
                .corner_radius(5),
        );
        ui.painter().text(
            rect.left_bottom() + vec2(10., -9.),
            egui::Align2::LEFT_BOTTOM,
            label,
            egui::FontId::proportional(11.),
            Color32::from_gray(170),
        );
        if response.clicked()
            && !ui.ctx().data(|d| {
                d.get_temp::<bool>(egui::Id::new("ai-render-preview"))
                    .unwrap_or(false)
            })
        {
            if let Some(path) = path {
                crate::platform::open_path(&path);
            }
        }
        response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text("Open image");
    } else {
        let text = if matches!(state, Loaded::Unavailable) {
            format!("{label} · Unavailable")
        } else {
            format!("{label} · Loading…")
        };
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            text,
            egui::FontId::proportional(12.),
            Color32::from_gray(160),
        );
        if visible && matches!(state, Loaded::Pending) {
            ui.ctx()
                .data_mut(|d| d.insert_temp(egui::Id::new("ai-attachment-pending"), true));
        }
        response.on_hover_text("Preview from the original local attachment. Missing, unsupported or oversized files cannot be previewed (16 MiB limit).");
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn image_records_become_attachments_without_changing_code_or_surrounding_text() {
        let tag = r#"\<image name=[Image #1] path="C:\Users\example\image.png"> \</image>"#;
        let text = format!("Make this nicer.\n\n{tag}\n\nKeep this sentence.");
        let clean = clean(&text);
        assert!(clean.contains("Make this nicer."));
        assert!(
            clean.contains("![Image #1](file:///C:/Users/example/image.png)"),
            "{clean}"
        );
        assert!(clean.contains("Keep this sentence."));
        assert!(!clean.contains("<image name="));
        assert_eq!(
            super::clean(&format!("```xml\n{tag}\n```")),
            format!("```xml\n{tag}\n```")
        );
        let copied = copy_text(&clean);
        assert!(copied.contains("[Image #1]"));
        assert!(!copied.contains("C:/"));
    }
    #[test]
    fn preview_decoder_is_bounded_and_only_local_image_paths_are_supported() {
        assert!(local_path("https://example.com/image.png").is_none());
        assert!(local_path("file://server/share/image.png").is_none());
        assert!(local_path("file:///C:/example/program.exe").is_none());
        let path =
            std::env::temp_dir().join(format!("notch-chat-image-{}.png", std::process::id()));
        image::RgbaImage::from_pixel(1000, 700, image::Rgba([70, 110, 150, 255]))
            .save(&path)
            .unwrap();
        let thumb = decode(&path).unwrap();
        assert!(thumb.size[0] <= 720 && thumb.size[1] <= 480);
        std::fs::remove_file(&path).unwrap();
        let ctx = egui::Context::default();
        let until = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while !matches!(preview(path.clone(), &ctx, true).0, Loaded::Unavailable) {
            assert!(std::time::Instant::now() < until);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(matches!(preview(path, &ctx, false).0, Loaded::Unavailable));
    }
}
