//! Native CommonMark rendering: selectable prose, real links and code surfaces.
//! HTML is treated as text; images never trigger background network requests.
use egui::{self, Color32, FontFamily, FontId, RichText, Stroke, TextFormat, vec2};
use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
use std::{cell::RefCell, collections::VecDeque, sync::Arc};
const TEXT: Color32 = Color32::from_rgb(230, 230, 235);
const LINK: Color32 = Color32::from_rgb(127, 171, 248);
#[derive(Clone, Debug, Default)]
pub struct Span {
    pub text: String,
    pub strong: bool,
    pub italic: bool,
    pub strike: bool,
    pub code: bool,
    pub link: Option<String>,
}
#[derive(Clone, Debug, Default)]
pub struct Paragraph {
    pub spans: Vec<Span>,
    pub heading: u8,
    pub quote: usize,
    pub indent: usize,
    pub marker: String,
}
#[derive(Clone, Debug)]
pub enum Block {
    Text(Paragraph),
    Code(String, String),
    Table(Vec<Vec<Vec<Span>>>),
    Rule,
    Image(String, String),
}
#[derive(Clone, Debug, Default)]
pub struct Document {
    pub blocks: Vec<Block>,
}
fn autolink(span: Span) -> Vec<Span> {
    if span.link.is_some()
        || span.code
        || (!span.text.contains("https://") && !span.text.contains("http://"))
    {
        return vec![span];
    }
    let style = Span {
        strong: span.strong,
        italic: span.italic,
        strike: span.strike,
        code: false,
        ..Default::default()
    };
    let mut result = vec![];
    let mut offset = 0;
    while offset < span.text.len() {
        let tail = &span.text[offset..];
        let Some(found) = [tail.find("https://"), tail.find("http://")]
            .into_iter()
            .flatten()
            .min()
        else {
            result.push(Span {
                text: tail.into(),
                ..style.clone()
            });
            break;
        };
        let start = offset + found;
        if start > offset {
            result.push(Span {
                text: span.text[offset..start].into(),
                ..style.clone()
            });
        }
        let raw_end = span.text[start..]
            .find(char::is_whitespace)
            .map_or(span.text.len(), |n| start + n);
        let end = start
            + span.text[start..raw_end]
                .trim_end_matches(['.', ',', ';', ')', ']', '"'])
                .len();
        let url = &span.text[start..end];
        result.push(Span {
            text: span.text[start..end].into(),
            link: target(url).map(|_| url.into()),
            ..style.clone()
        });
        if end < raw_end {
            result.push(Span {
                text: span.text[end..raw_end].into(),
                ..style.clone()
            });
        }
        offset = raw_end;
    }
    result
}
fn flush(doc: &mut Document, p: &mut Paragraph) {
    if !p.spans.is_empty() {
        doc.blocks.push(Block::Text(p.clone()));
        p.spans.clear();
        p.marker.clear();
    }
}
pub fn parse(source: &str) -> Document {
    let mut doc = Document::default();
    let mut p = Paragraph::default();
    let mut lists: Vec<Option<u64>> = vec![];
    let (mut strong, mut italic, mut strike) = (0usize, 0usize, 0usize);
    let mut links: Vec<String> = vec![];
    let mut code: Option<(String, String)> = None;
    let mut table: Option<Vec<Vec<Vec<Span>>>> = None;
    let mut row = vec![];
    let mut cell = vec![];
    let mut image: Option<(String, String)> = None;
    for event in Parser::new_ext(
        source,
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS,
    ) {
        match event {
            Event::Start(Tag::CodeBlock(kind)) => {
                flush(&mut doc, &mut p);
                code = Some((
                    match kind {
                        CodeBlockKind::Fenced(s) => {
                            s.split_whitespace().next().unwrap_or("").to_owned()
                        }
                        _ => String::new(),
                    },
                    String::new(),
                ));
            }
            Event::End(TagEnd::CodeBlock) => {
                if let Some((language, text)) = code.take() {
                    doc.blocks.push(Block::Code(language, text));
                }
            }
            Event::Start(Tag::Heading { level, .. }) => {
                flush(&mut doc, &mut p);
                p.heading = level as u8;
            }
            Event::End(TagEnd::Heading(_)) => {
                flush(&mut doc, &mut p);
                p.heading = 0;
            }
            Event::End(TagEnd::Paragraph) => flush(&mut doc, &mut p),
            Event::Start(Tag::BlockQuote(_)) => {
                flush(&mut doc, &mut p);
                p.quote += 1;
            }
            Event::End(TagEnd::BlockQuote(_)) => {
                flush(&mut doc, &mut p);
                p.quote = p.quote.saturating_sub(1);
            }
            Event::Start(Tag::List(start)) => {
                flush(&mut doc, &mut p);
                lists.push(start);
                p.indent = lists.len().saturating_sub(1);
            }
            Event::End(TagEnd::List(_)) => {
                flush(&mut doc, &mut p);
                lists.pop();
                p.indent = lists.len().saturating_sub(1);
            }
            Event::Start(Tag::Item) => {
                flush(&mut doc, &mut p);
                p.indent = lists.len().saturating_sub(1);
                p.marker = if let Some(Some(n)) = lists.last_mut() {
                    let label = format!("{n}.");
                    *n += 1;
                    label
                } else {
                    "•".into()
                };
            }
            Event::End(TagEnd::Item) => flush(&mut doc, &mut p),
            Event::Start(Tag::Strong) => strong += 1,
            Event::End(TagEnd::Strong) => strong = strong.saturating_sub(1),
            Event::Start(Tag::Emphasis) => italic += 1,
            Event::End(TagEnd::Emphasis) => italic = italic.saturating_sub(1),
            Event::Start(Tag::Strikethrough) => strike += 1,
            Event::End(TagEnd::Strikethrough) => strike = strike.saturating_sub(1),
            Event::Start(Tag::Image { dest_url, .. }) => {
                flush(&mut doc, &mut p);
                image = Some((String::new(), dest_url.into_string()));
            }
            Event::End(TagEnd::Image) => {
                if let Some((label, source)) = image.take() {
                    doc.blocks.push(Block::Image(label, source));
                }
            }
            Event::Start(Tag::Link { dest_url, .. }) => links.push(dest_url.into_string()),
            Event::End(TagEnd::Link) => {
                links.pop();
            }
            Event::Start(Tag::Table(_)) => {
                flush(&mut doc, &mut p);
                table = Some(vec![]);
            }
            Event::Start(Tag::TableHead) | Event::Start(Tag::TableRow) => row.clear(),
            Event::End(TagEnd::TableHead) | Event::End(TagEnd::TableRow) => {
                if let Some(rows) = &mut table {
                    rows.push(std::mem::take(&mut row));
                }
            }
            Event::Start(Tag::TableCell) => cell.clear(),
            Event::End(TagEnd::TableCell) => row.push(std::mem::take(&mut cell)),
            Event::End(TagEnd::Table) => {
                if let Some(rows) = table.take() {
                    doc.blocks.push(Block::Table(rows));
                }
            }
            Event::Rule => {
                flush(&mut doc, &mut p);
                doc.blocks.push(Block::Rule);
            }
            Event::TaskListMarker(checked) => p.marker = if checked { "[x]" } else { "[ ]" }.into(),
            event => {
                let inline_code = matches!(event, Event::Code(_));
                let text = match event {
                    Event::Text(s) | Event::Code(s) | Event::Html(s) | Event::InlineHtml(s) => {
                        s.into_string()
                    }
                    Event::SoftBreak => " ".into(),
                    Event::HardBreak => "\n".into(),
                    _ => continue,
                };
                if let Some((_, body)) = &mut code {
                    body.push_str(&text);
                    continue;
                }
                if let Some((label, _)) = &mut image {
                    label.push_str(&text);
                    continue;
                }
                let span = Span {
                    text,
                    strong: strong > 0,
                    italic: italic > 0,
                    strike: strike > 0,
                    code: inline_code,
                    link: links.last().cloned(),
                };
                if table.is_some() {
                    cell.extend(autolink(span));
                } else {
                    p.spans.extend(autolink(span));
                }
            }
        }
    }
    flush(&mut doc, &mut p);
    doc
}
thread_local! {static DOCS:RefCell<VecDeque<(String,Arc<Document>)>>=RefCell::new(VecDeque::new());}
fn document(source: &str) -> Arc<Document> {
    DOCS.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some(i) = cache.iter().position(|(s, _)| s == source) {
            let entry = cache.remove(i).unwrap();
            let doc = entry.1.clone();
            cache.push_back(entry);
            return doc;
        }
        let doc = Arc::new(parse(source));
        while cache.len() >= 32
            || cache.iter().map(|(s, _)| s.len()).sum::<usize>() + source.len() > 2 * 1024 * 1024
        {
            if cache.pop_front().is_none() {
                break;
            }
        }
        if source.len() <= 256 * 1024 {
            cache.push_back((source.into(), doc.clone()));
        }
        doc
    })
}
#[derive(Debug, PartialEq, Eq)]
pub enum Target {
    Web(String),
    File(std::path::PathBuf),
}
pub fn target(value: &str) -> Option<Target> {
    if value.chars().any(|c| c.is_control()) {
        return None;
    }
    if let Ok(url) = url::Url::parse(value) {
        if matches!(url.scheme(), "http" | "https")
            && url.host_str().is_some()
            && url.username().is_empty()
            && url.password().is_none()
        {
            return Some(Target::Web(value.into()));
        }
        if url.scheme() == "file" {
            return url
                .to_file_path()
                .ok()
                .filter(|p| p.is_absolute())
                .map(Target::File);
        }
    }
    let path = std::path::PathBuf::from(value);
    (path.is_absolute()
        && !value.starts_with("\\\\")
        && !value.starts_with("//")
        && !value.starts_with("\\?\\"))
    .then_some(Target::File(path))
}
fn font(ui: &egui::Ui, size: f32, strong: bool, code: bool) -> FontId {
    if code {
        return FontId::monospace(size - 1.);
    }
    let family = FontFamily::Name("semibold".into());
    FontId::new(
        size,
        if strong && ui.fonts(|f| f.families().contains(&family)) {
            family
        } else {
            FontFamily::Proportional
        },
    )
}
/// Visit offscreen text as well: egui otherwise loses a multi-label selection
/// as soon as scrolling hides either endpoint. Painting remains clipped.
fn selectable(ui: &mut egui::Ui, label: egui::Label) -> egui::Response {
    let (pos, galley, response) = label.selectable(true).layout_in_ui(ui);
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Label, ui.is_enabled(), galley.text())
    });
    egui::text_selection::LabelSelectionState::label_text_selection(
        ui,
        &response,
        pos,
        galley,
        TEXT,
        Stroke::NONE,
    );
    response
}
fn inline(ui: &mut egui::Ui, spans: &[Span], size: f32, heading: bool) {
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = ui.available_width();
    let mut links = vec![];
    let mut characters = 0;
    for span in spans {
        let link = span.link.as_deref().and_then(target);
        let start = characters;
        characters += span.text.chars().count();
        let color = if link.is_some() { LINK } else { TEXT };
        job.append(
            &span.text,
            0.,
            TextFormat {
                font_id: font(ui, size, span.strong || heading, span.code),
                color,
                background: if span.code {
                    Color32::from_gray(28)
                } else {
                    Color32::TRANSPARENT
                },
                italics: span.italic,
                strikethrough: if span.strike {
                    Stroke::new(1_f32, color)
                } else {
                    Stroke::NONE
                },
                line_height: Some(size * if heading { 1.3 } else { 1.55 }),
                ..Default::default()
            },
        );
        if let Some(link) = link {
            links.push((start, characters, link));
        }
    }
    let active = crate::ai_find::mark(ui, &mut job);
    let galley = ui.fonts(|f| f.layout_job(job));
    let response = selectable(ui, egui::Label::new(galley.clone()).wrap());
    crate::ai_find::target(ui, &galley, response.rect, active);
    crate::ai_tools::action_menu(ui, &response);
    if let Some(pointer) = response.hover_pos() {
        let cursor = galley.cursor_from_pos(pointer - response.rect.min).index;
        if let Some((_, _, link)) = links
            .iter()
            .find(|(from, to, _)| cursor >= *from && cursor < *to)
        {
            let hint = match link {
                Target::Web(url) => url.clone(),
                Target::File(path) => path.display().to_string(),
            };
            let clicked = response.clicked();
            response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(hint);
            if clicked
                && !ui.ctx().data(|d| {
                    d.get_temp::<bool>(egui::Id::new("ai-render-preview"))
                        .unwrap_or(false)
                })
            {
                match link {
                    Target::Web(url) => ui.ctx().open_url(egui::OpenUrl::new_tab(url)),
                    Target::File(path) => {
                        crate::platform::open_path(path);
                    }
                }
            }
        }
    }
}
pub fn show(ui: &mut egui::Ui, source: &str) {
    show_content(ui, source, false);
}
pub fn show_user(ui: &mut egui::Ui, source: &str) {
    show_content(ui, source, true);
}
fn show_content(ui: &mut egui::Ui, source: &str, allow_local_images: bool) {
    let doc = document(source);
    let body = crate::ai_chat_ui::text_size(ui.ctx());
    ui.spacing_mut().item_spacing.y = 0.;
    for (i, block) in doc.blocks.iter().enumerate() {
        ui.push_id(("markdown", i), |ui| match block {
            Block::Image(label, source) => {
                crate::ai_attachments::show(ui, label, source, allow_local_images);
                ui.add_space(6.);
            }
            Block::Text(p) => {
                let indent = ((p.indent.min(12) * 18 + p.quote.min(8) * 12) as f32)
                    .min(ui.available_width() * 0.28);
                if p.heading > 0 {
                    ui.add_space(if i == 0 { 0. } else { 12. });
                }
                let quote_x = ui.cursor().min.x + indent;
                let row = ui
                    .horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.;
                        if indent > 0. {
                            ui.add_space(indent);
                        }
                        if p.quote > 0 {
                            ui.add_space(12.);
                        }
                        if !p.marker.is_empty() {
                            ui.add_sized(
                                vec2(body * 1.6, body * 1.55),
                                egui::Label::new(RichText::new(&p.marker).size(body).color(TEXT))
                                    .selectable(false),
                            );
                        }
                        let size = match p.heading {
                            1 => body + 7.,
                            2 => body + 4.,
                            3..=6 => body + 1.,
                            _ => body,
                        };
                        inline(ui, &p.spans, size, p.heading > 0);
                    })
                    .response
                    .rect;
                if p.quote > 0 {
                    let r = egui::Rect::from_min_max(
                        egui::pos2(quote_x, row.top()),
                        egui::pos2(quote_x + 2., row.bottom()),
                    );
                    ui.painter().rect_filled(r, 1, Color32::from_gray(75));
                }
                ui.add_space(if i + 1 == doc.blocks.len() {
                    0.
                } else if !p.marker.is_empty() {
                    4.
                } else {
                    10.
                });
            }
            Block::Code(language, text) => {
                egui::Frame::new()
                    .fill(Color32::from_rgb(16, 18, 22))
                    .stroke(Stroke::new(1_f32, Color32::from_gray(37)))
                    .corner_radius(8)
                    .inner_margin(10)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        if !language.is_empty() {
                            ui.label(
                                RichText::new(language)
                                    .size(11.)
                                    .color(Color32::from_gray(172)),
                            );
                            ui.add_space(3.);
                        }
                        egui::ScrollArea::horizontal()
                            .id_salt("code-horizontal")
                            .auto_shrink([false, true])
                            .scroll_bar_visibility(
                                egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                            )
                            .show(ui, |ui| {
                                let mut job =
                                    crate::ai_syntax::highlighted(text, language, ui.ctx())
                                        .map(|j| (*j).clone())
                                        .unwrap_or_else(|| {
                                            if text.len() <= 128 * 1024 {
                                                ui.ctx().data_mut(|d| {
                                                    d.insert_temp(
                                                        egui::Id::new("ai-syntax-pending"),
                                                        true,
                                                    )
                                                });
                                            }
                                            let mut job = egui::text::LayoutJob::default();
                                            job.append(
                                                text,
                                                0.,
                                                TextFormat {
                                                    font_id: FontId::monospace(13.),
                                                    color: TEXT,
                                                    line_height: Some(19.),
                                                    ..Default::default()
                                                },
                                            );
                                            job
                                        });
                                job.wrap.max_width = f32::INFINITY;
                                for section in &mut job.sections {
                                    section.format.font_id.size = body - 1.;
                                    section.format.line_height = Some(body * 1.5);
                                }
                                let active = crate::ai_find::mark(ui, &mut job);
                                let galley = ui.fonts(|f| f.layout_job(job));
                                let response = selectable(
                                    ui,
                                    egui::Label::new(galley.clone())
                                        .wrap_mode(egui::TextWrapMode::Extend),
                                );
                                crate::ai_find::target(ui, &galley, response.rect, active);
                                response.context_menu(|ui| {
                                    if ui.button("Copy code").clicked() {
                                        if !ui.ctx().data(|d| {
                                            d.get_temp::<bool>(egui::Id::new("ai-render-preview"))
                                                .unwrap_or(false)
                                        }) {
                                            ui.ctx().copy_text(text.clone());
                                        }
                                        ui.close();
                                    }
                                });
                            });
                    });
                ui.add_space(5.);
            }
            Block::Rule => {
                crate::ai_chat_ui::rule(ui);
                ui.add_space(6.);
            }
            Block::Table(rows) => {
                let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
                if columns == 0 {
                    return;
                }
                egui::ScrollArea::horizontal()
                    .id_salt("table-horizontal")
                    .auto_shrink([false, true])
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .show(ui, |ui| {
                        let width = ((ui.available_width() - columns as f32 * 14.)
                            / columns as f32)
                            .max(95.);
                        egui::Grid::new("table")
                            .striped(true)
                            .spacing(vec2(12., 8.))
                            .show(ui, |ui| {
                                for (r, row) in rows.iter().enumerate() {
                                    for cell in row {
                                        ui.allocate_ui_with_layout(
                                            vec2(width, 0.),
                                            egui::Layout::top_down(egui::Align::Min),
                                            |ui| {
                                                ui.set_max_width(width);
                                                ui.set_min_width(width);
                                                inline(ui, cell, body - 1., r == 0);
                                            },
                                        );
                                    }
                                    ui.end_row();
                                }
                            });
                    });
                ui.add_space(6.);
            }
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selection_survives_scrolling_both_endpoints_out_of_view_and_still_copies() {
        let ctx = egui::Context::default();
        let source = (0..35)
            .map(|i| format!("Paragraph {i:02} has readable text."))
            .collect::<Vec<_>>()
            .join("\n\n");
        let frame = |offset, events| {
            ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        vec2(340., 150.),
                    )),
                    events,
                    focused: true,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE)
                        .show(ctx, |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("selection-regression")
                                .vertical_scroll_offset(offset)
                                .show(ui, |ui| show(ui, &source));
                        });
                },
            )
        };
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let initial = frame(0., vec![]);
        let at = |prefix: &str| {
            initial
                .shapes
                .iter()
                .find_map(|s| {
                    if let egui::Shape::Text(t) = &s.shape {
                        t.galley.text().starts_with(prefix).then_some(t.pos)
                    } else {
                        None
                    }
                })
                .unwrap()
        };
        let start = at("Paragraph 00") + vec2(1., 8.);
        let end = at("Paragraph 01") + vec2(150., 8.);
        let _ = frame(
            0.,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        let _ = frame(0., vec![egui::Event::PointerMoved(end)]);
        let _ = frame(0., vec![button(end, false)]);
        assert!(egui::text_selection::LabelSelectionState::load(&ctx).has_selection());
        let _ = frame(500., vec![]);
        assert!(
            egui::text_selection::LabelSelectionState::load(&ctx).has_selection(),
            "Scrolling erased selection"
        );
        let out = frame(500., vec![egui::Event::Copy]);
        let copied = out
            .platform_output
            .commands
            .iter()
            .find_map(|c| {
                if let egui::OutputCommand::CopyText(t) = c {
                    Some(t)
                } else {
                    None
                }
            })
            .expect("No copy command");
        assert!(copied.contains("Paragraph 00"), "{copied}");
        assert!(copied.contains("Paragraph 01"), "{copied}");
    }
    #[test]
    fn bare_links_are_highlighted_but_code_literals_are_not_rewritten() {
        let d = parse("Visit https://example.com/docs. Use `https://example.com/code` literally.");
        let Block::Text(p) = &d.blocks[0] else {
            panic!("Expected paragraph")
        };
        assert!(
            p.spans
                .iter()
                .any(|s| s.link.as_deref() == Some("https://example.com/docs"))
        );
        assert!(
            p.spans
                .iter()
                .any(|s| s.code && s.link.is_none() && s.text == "https://example.com/code")
        );
    }
    #[test]
    fn clicking_a_rendered_link_emits_one_navigation_without_opening_a_real_browser() {
        let ctx = egui::Context::default();
        let frame = |events| {
            ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        vec2(400., 240.),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE)
                        .show(ctx, |ui| show(ui, "[Read docs](https://example.com/docs)"));
                },
            )
        };
        let _ = frame(vec![]);
        let at = egui::pos2(12., 10.);
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let _ = frame(vec![egui::Event::PointerMoved(at), button(true)]);
        let output = frame(vec![button(false)]);
        assert_eq!(output.platform_output.commands.iter().filter(|command|matches!(command,egui::OutputCommand::OpenUrl(url)if url.url=="https://example.com/docs")).count(),1);
    }
    #[test]
    fn structured_answer_has_real_headings_lists_links_and_code() {
        let d = parse(
            "## Result\n\n**Done** with `cargo test`. [Source](https://example.com)\n\n- first\n- second\n\n```rust\nfn main() { println!(\"ok\"); }\n```\n",
        );
        assert!(
            d.blocks
                .iter()
                .any(|b| matches!(b,Block::Text(p)if p.heading==2))
        );
        assert_eq!(
            d.blocks
                .iter()
                .filter(|b| matches!(b,Block::Text(p)if p.marker=="•"))
                .count(),
            2
        );
        assert!(
            d.blocks.iter().any(
                |b| matches!(b,Block::Code(lang,code)if lang=="rust"&&code.contains("fn main"))
            )
        );
        let spans: Vec<_> = d
            .blocks
            .iter()
            .filter_map(|b| {
                if let Block::Text(p) = b {
                    Some(&p.spans)
                } else {
                    None
                }
            })
            .flatten()
            .collect();
        assert!(spans.iter().any(|s| s.strong && s.text == "Done"));
        assert!(spans.iter().any(|s| s.code && s.text == "cargo test"));
        assert!(
            spans
                .iter()
                .any(|s| s.link.as_deref() == Some("https://example.com"))
        );
    }
    #[test]
    fn partial_code_and_tables_survive_streaming_and_unsafe_protocols_are_inert() {
        assert!(
            matches!(&parse("```python\nprint('unfinished')").blocks[0],Block::Code(l,_)if l=="python")
        );
        let d = parse("| A | B |\n|---|---|\n| one | **two** |");
        assert!(matches!(&d.blocks[0],Block::Table(rows)if rows.len()==2&&rows[1][1][0].strong));
        for value in [
            "javascript:alert(1)",
            "data:text/html,test",
            "cmd.exe /c hello",
            "shell:startup",
        ] {
            assert_eq!(target(value), None);
        }
        assert_eq!(
            target("https://example.com/docs"),
            Some(Target::Web("https://example.com/docs".into()))
        );
        assert!(matches!(
            target("C:/Users/example/project/main.rs"),
            Some(Target::File(_))
        ));
    }
}
