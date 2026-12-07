//! Conversation search uses rendered text, with UTF-8 byte ranges preserved.
use egui::{Color32, Id, Rect};
use std::{
    hash::{Hash, Hasher},
    ops::Range,
    sync::Arc,
};
#[derive(Default)]
struct Cache {
    map: std::collections::HashMap<u64, Arc<Vec<Range<usize>>>>,
    order: std::collections::VecDeque<u64>,
    ranges: usize,
}
thread_local! {static CACHE:std::cell::RefCell<Cache>=std::cell::RefCell::new(Cache::default());}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub message: usize,
    pub ordinal: usize,
}
#[derive(Default)]
pub struct Find {
    pub open: bool,
    pub query: String,
    pub focus: bool,
    pub hits: Vec<Hit>,
    pub selected: usize,
    pub jump: bool,
    key: u64,
}
pub fn ranges(text: &str, query: &str) -> Arc<Vec<Range<usize>>> {
    if query.is_empty() {
        return Arc::new(vec![]);
    }
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut hash);
    query.hash(&mut hash);
    let key = hash.finish();
    if let Some(value) = CACHE.with(|c| c.borrow().map.get(&key).cloned()) {
        return value;
    }
    let needle = query.to_lowercase();
    let mut lower = String::new();
    let mut map = Vec::new();
    for (start, ch) in text.char_indices() {
        for folded in ch.to_lowercase() {
            let before = lower.len();
            lower.push(folded);
            map.extend(std::iter::repeat_n(
                (start, start + ch.len_utf8()),
                lower.len() - before,
            ));
        }
    }
    let result: Vec<_> = lower
        .match_indices(&needle)
        .take(10000)
        .map(|(i, s)| map[i].0..map[i + s.len() - 1].1)
        .collect();
    let result = Arc::new(result);
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        c.ranges += result.len();
        c.order.push_back(key);
        c.map.insert(key, result.clone());
        while c.order.len() > 2048 || c.ranges > 40000 {
            if let Some(old) = c.order.pop_front() {
                if let Some(value) = c.map.remove(&old) {
                    c.ranges -= value.len();
                }
            } else {
                break;
            }
        }
    });
    result
}
impl Find {
    pub fn refresh(&mut self, messages: &[(usize, &str)]) {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.query.hash(&mut h);
        for (index, text) in messages {
            index.hash(&mut h);
            text.hash(&mut h);
        }
        let key = h.finish();
        if key == self.key {
            return;
        }
        self.key = key;
        self.hits.clear();
        if self.open && !self.query.trim().is_empty() {
            'messages: for (index, text) in messages {
                let doc = crate::ai_markdown::parse(text);
                let mut ordinal = 0;
                for block in doc.blocks {
                    let texts: Vec<String> = match block {
                        crate::ai_markdown::Block::Text(p) => {
                            vec![p.spans.iter().map(|s| s.text.as_str()).collect()]
                        }
                        crate::ai_markdown::Block::Code(_, t) => vec![t],
                        crate::ai_markdown::Block::Table(rows) => rows
                            .into_iter()
                            .flatten()
                            .map(|s| s.iter().map(|s| s.text.as_str()).collect())
                            .collect(),
                        _ => vec![],
                    };
                    for text in texts {
                        for _ in ranges(&text, self.query.trim())
                            .iter()
                            .take(10000 - self.hits.len())
                        {
                            self.hits.push(Hit {
                                message: *index,
                                ordinal,
                            });
                            ordinal += 1;
                        }
                    }
                    if self.hits.len() >= 10000 {
                        break 'messages;
                    }
                }
            }
        }
        self.selected = self.selected.min(self.hits.len().saturating_sub(1));
        self.jump = true;
    }
    pub fn step(&mut self, back: bool) {
        if self.hits.is_empty() {
            return;
        }
        self.selected = if back {
            (self.selected + self.hits.len() - 1) % self.hits.len()
        } else {
            (self.selected + 1) % self.hits.len()
        };
        self.jump = true;
    }
    pub fn publish(&self, ctx: &egui::Context) {
        ctx.data_mut(|d| {
            d.insert_temp(
                Id::new("ai-find-query"),
                if self.open {
                    self.query.trim().to_owned()
                } else {
                    String::new()
                },
            );
            d.insert_temp(
                Id::new("ai-find-hit"),
                if self.open {
                    self.hits.get(self.selected).copied()
                } else {
                    None
                },
            );
            d.insert_temp(Id::new("ai-find-jump"), self.open && self.jump);
        });
    }
}
/// Split existing style sections, preserving links, syntax colours and emphasis.
pub fn mark(ui: &egui::Ui, job: &mut egui::text::LayoutJob) -> Option<usize> {
    let query = ui
        .ctx()
        .data(|d| d.get_temp::<String>(Id::new("ai-find-query")))
        .unwrap_or_default();
    if query.is_empty() {
        return None;
    }
    let matches = ranges(&job.text, &query);
    let (message, ordinal, hit) = ui.ctx().data(|d| {
        (
            d.get_temp::<usize>(Id::new("ai-message-index")),
            d.get_temp::<usize>(Id::new("ai-find-ordinal")).unwrap_or(0),
            d.get_temp::<Option<Hit>>(Id::new("ai-find-hit")).flatten(),
        )
    });
    ui.ctx()
        .data_mut(|d| d.insert_temp(Id::new("ai-find-ordinal"), ordinal + matches.len()));
    let active = hit
        .filter(|h| Some(h.message) == message)
        .and_then(|h| h.ordinal.checked_sub(ordinal))
        .filter(|n| *n < matches.len());
    let mut sections = Vec::new();
    for section in &job.sections {
        let mut cuts = vec![section.byte_range.start, section.byte_range.end];
        for m in matches.iter() {
            if m.start < section.byte_range.end && m.end > section.byte_range.start {
                cuts.push(m.start.max(section.byte_range.start));
                cuts.push(m.end.min(section.byte_range.end));
            }
        }
        cuts.sort_unstable();
        cuts.dedup();
        for pair in cuts.windows(2) {
            let mut s = section.clone();
            s.byte_range = pair[0]..pair[1];
            if let Some(i) = matches
                .iter()
                .position(|r| r.start <= pair[0] && r.end >= pair[1])
            {
                s.format.background = if active == Some(i) {
                    Color32::from_rgb(120, 83, 27)
                } else {
                    Color32::from_rgb(66, 57, 29)
                };
            }
            sections.push(s);
        }
    }
    job.sections = sections;
    active.map(|i| job.text[..matches[i].start].chars().count())
}
pub fn target(ui: &egui::Ui, galley: &egui::Galley, rect: Rect, active: Option<usize>) {
    if let Some(index) = active {
        let cursor = galley.pos_from_cursor(egui::text::CCursor::new(index));
        ui.ctx().data_mut(|d| {
            d.insert_temp(
                Id::new("ai-find-target"),
                cursor.translate(rect.min.to_vec2()),
            )
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn match_limit_applies_to_the_whole_conversation() {
        let mut find = Find {
            open: true,
            query: "x".into(),
            ..Default::default()
        };
        let a = "x ".repeat(9000);
        let b = "x ".repeat(9000);
        find.refresh(&[(0, &a), (1, &b)]);
        assert_eq!(find.hits.len(), 10000);
        assert_eq!(find.hits.last().unwrap().message, 1);
        find.step(true);
        assert_eq!(find.selected, 9999);
    }
    #[test]
    fn unicode_search_returns_original_byte_boundaries() {
        let text = "Ångström İSTANBUL café CAFÉ";
        let r = ranges(text, "café");
        assert_eq!(
            r.iter().map(|r| &text[r.clone()]).collect::<Vec<_>>(),
            vec!["café", "CAFÉ"]
        );
        for r in ranges(text, "i").iter() {
            assert!(text.is_char_boundary(r.start) && text.is_char_boundary(r.end));
        }
    }
    #[test]
    fn search_counts_rendered_words_and_navigation_wraps() {
        let mut f = Find {
            open: true,
            query: "draft".into(),
            ..Default::default()
        };
        f.refresh(&[(
            0,
            "A **draft** and a `draft`. [Link](https://draft.example)",
        )]);
        assert_eq!(f.hits.len(), 2);
        f.step(true);
        assert_eq!(f.selected, 1);
        f.step(false);
        assert_eq!(f.selected, 0);
    }
}
