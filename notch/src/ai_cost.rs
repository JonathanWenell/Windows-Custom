//! Provider estimates take precedence. Fallback is standard API-equivalent pricing,
//! verified 2026-12-04: https://developers.openai.com/api/docs/pricing
use crate::ai::{ChatUsage, UsageGroup};
/// Current list-rate comparison, never a subscription bill. Rates checked 4 Dec 2026:
/// https://developers.openai.com/api/docs/pricing
/// https://platform.claude.com/docs/en/about-claude/pricing
#[derive(Clone, Copy, Debug)]
pub struct PriceRange {
    pub low: f64,
    pub high: f64,
}
fn canonical(model: &str) -> &str {
    let model = model
        .strip_prefix("openai/")
        .or_else(|| model.strip_prefix("anthropic/"))
        .unwrap_or(model);
    if let Some((base, date)) = model.rsplit_once('-') {
        if date.len() == 8 && date.bytes().all(|b| b.is_ascii_digit()) {
            return base;
        }
    }
    model
}
pub fn long_prompt(model: &str, input: u64) -> bool {
    input
        > if canonical(model) == "claude-haiku-5-5" {
            100_000
        } else {
            272_000
        }
}
pub fn range(g: &UsageGroup) -> Option<PriceRange> {
    let model = canonical(&g.model);
    let (input, output, cached, long_factor) = match model {
        "gpt-6.2-astra" => (8., 40., 0.4, 2.),
        "gpt-6.2-sol" | "gpt-6.1-sol" => (2., 10., 0.1, 2.),
        "gpt-6-astra" => (10., 50., 1., 2.),
        "gpt-6.1-terra" => (1., 5., 0.05, 2.),
        "gpt-6-luna" => (0.1, 0.5, 0.01, 2.),
        "gpt-6-sol" => (2., 10., 0.2, 2.),
        "gpt-5.5" => (5., 30., 0.5, 2.5),
        "gpt-5.4" => (2.5, 15., 0.25, 2.),
        "claude-fable-5-2" | "claude-mythos-5-2" => (8., 40., 0.2, 1.),
        "claude-fable-5-1" | "claude-mythos-5-1" => (10., 50., 0.25, 1.),
        "claude-fable-5" | "claude-mythos-5" => (10., 50., 1., 1.),
        "claude-opus-4-7" | "claude-opus-4-8" | "claude-opus-4-6" | "claude-opus-4-5"
        | "claude-opus-5" => (5., 25., 0.5, 1.),
        "claude-sonnet-5" => (2., 10., 0.2, 1.),
        "claude-sonnet-5-5" => (2., 10., 0.1, 1.),
        "claude-opus-5-5" => (4., 20., 0.2, 1.),
        "claude-sonnet-4-6" => (3., 15., 0.3, 1.),
        "claude-haiku-4-5" => (1., 5., 0.1, 1.),
        "claude-haiku-5-5" => (0.1, 0.5, 0.01, 5.),
        _ => return None,
    };
    if g.cached.saturating_add(g.cache_write) > g.input {
        return None;
    }
    let claude = model.starts_with("claude-");
    let long_writes = if claude {
        g.cache_write_1h
    } else {
        g.cache_write_12h
    };
    if long_writes > g.cache_write {
        return None;
    }
    if matches!(model, "gpt-5.5" | "gpt-5.4") && g.cache_write > 0 {
        return None;
    }
    let speed = match g.speed.as_str() {
        "" | "standard" | "priority_normal" => 1.,
        "batch" => 0.5,
        "fast" | "priority"
            if matches!(
                model,
                "gpt-6.2-astra" | "gpt-6.2-sol" | "gpt-6-astra" | "gpt-6.1-sol"
            ) || matches!(
                model,
                "claude-fable-5-2" | "claude-mythos-5-2" | "claude-opus-5-5" | "claude-opus-5"
            ) =>
        {
            2.
        }
        "ultrafast" if matches!(model, "gpt-6.2-astra" | "gpt-6.2-sol") => 3.,
        "ultrafast" if matches!(model, "gpt-6-astra" | "gpt-6.1-sol") => 6.,
        _ => return None,
    };
    let amount = ((g.input - g.cached - g.cache_write) as f64 * input
        + g.cached as f64 * cached
        + (g.cache_write - long_writes) as f64 * input * 1.25
        + long_writes as f64 * input * if claude { 2. } else { 2.5 }
        + g.output as f64 * output)
        / 1e6
        * speed;
    let long_write_factor = if claude { 2. } else { 2.5 };
    let no_write_support = matches!(model, "gpt-5.5" | "gpt-5.4");
    let extra = if no_write_support {
        0.
    } else if !g.cache_write_known {
        ((g.input - g.cached) as f64 * input * long_write_factor
            - ((g.input - g.cached - g.cache_write) as f64 * input
                + (g.cache_write - long_writes) as f64 * input * 1.25
                + long_writes as f64 * input * long_write_factor))
            .max(0.)
            / 1e6
            * speed
    } else if !g.cache_ttl_known {
        (g.cache_write - long_writes) as f64 * input * (long_write_factor - 1.25) / 1e6 * speed
    } else {
        0.
    };
    Some(match g.long_context {
        Some(true) => PriceRange {
            low: amount * long_factor,
            high: (amount + extra) * long_factor,
        },
        Some(false) => PriceRange {
            low: amount,
            high: amount + extra,
        },
        None => PriceRange {
            low: amount,
            high: (amount + extra) * long_factor,
        },
    })
}
pub fn estimate(g: &UsageGroup) -> Option<f64> {
    range(g).map(|p| p.low)
}
#[derive(Default, Clone, Debug)]
pub struct Summary {
    pub low: f64,
    pub high: f64,
    pub chats: usize,
    pub known_chats: usize,
    pub partial_chats: usize,
    pub priced_groups: usize,
    pub unknown_groups: usize,
    pub provider_values: usize,
    pub tokens: u64,
    pub cached: u64,
}
impl Summary {
    pub fn from_chats(chats: &[ChatUsage]) -> Self {
        let mut result = Self::default();
        let mut seen = std::collections::HashSet::new();
        for chat in chats {
            if !chat.id.is_empty() && !seen.insert(chat.id.as_str()) {
                continue;
            }
            result.chats += 1;
            result.tokens = chat.groups.iter().fold(result.tokens, |sum, g| {
                sum.saturating_add(g.input).saturating_add(g.output)
            });
            result.cached = chat
                .groups
                .iter()
                .fold(result.cached, |sum, g| sum.saturating_add(g.cached));
            if let Some(value) = chat.estimated_usd.filter(|v| v.is_finite() && *v >= 0.) {
                result.low += value;
                result.high += value;
                result.known_chats += 1;
                result.provider_values += 1;
                continue;
            }
            let mut known = 0;
            let mut unknown = 0;
            for group in &chat.groups {
                if let Some(value) = range(group) {
                    result.low += value.low;
                    result.high += value.high;
                    known += 1;
                } else {
                    unknown += 1;
                }
            }
            result.priced_groups += known;
            result.unknown_groups += unknown;
            if known > 0 {
                if unknown == 0 && !chat.incomplete {
                    result.known_chats += 1;
                } else {
                    result.partial_chats += 1;
                }
            }
        }
        result
    }
    pub fn label(&self) -> String {
        if self.known_chats + self.partial_chats == 0 {
            return "—".into();
        }
        // One consistent figure: provider estimates when reported, otherwise
        // the value of known usage at the supported base rates. Coverage and
        // uncertain tiers remain separate from this presentation value.
        format!("${:.2}", self.low)
    }
}
pub fn chat_estimate(chat: &ChatUsage) -> Option<f64> {
    if let Some(v) = chat.estimated_usd.filter(|v| v.is_finite() && *v >= 0.) {
        return Some(v);
    }
    if chat.groups.is_empty() {
        return None;
    }
    chat.groups
        .iter()
        .try_fold(0., |sum, g| estimate(g).map(|v| sum + v))
}
pub fn compact(n: u64) -> String {
    if n >= 1_000_000_000_000 {
        format!("{:.1}T", n as f64 / 1e12)
    } else if n >= 1_000_000_000 {
        format!("{:.1}B", n as f64 / 1e9)
    } else if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1e6)
    } else if n >= 10_000 {
        format!("{:.1}K", n as f64 / 1e3)
    } else {
        n.to_string()
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn headline_estimates_use_one_number_without_range_or_partial_suffix() {
        let value = super::Summary {
            low: 100.,
            high: 120.,
            chats: 3,
            known_chats: 1,
            partial_chats: 1,
            ..Default::default()
        };
        assert_eq!(value.label(), "$100.00");
        assert_eq!(super::Summary::default().label(), "—");
    }
    #[test]
    fn missing_cache_write_metadata_is_an_interval_instead_of_a_false_exact_price() {
        let mut group = super::UsageGroup {
            model: "gpt-6.2-sol".into(),
            input: 1_000_000,
            long_context: Some(false),
            ..Default::default()
        };
        let unknown = super::range(&group).unwrap();
        assert_eq!((unknown.low, unknown.high), (2., 5.));
        group.cache_write_known = true;
        group.cache_ttl_known = true;
        let known = super::range(&group).unwrap();
        assert_eq!((known.low, known.high), (2., 2.));
    }
    use super::*;
    #[test]
    fn truncated_history_is_never_fully_valued() {
        let chat = ChatUsage {
            id: "one".into(),
            incomplete: true,
            groups: vec![UsageGroup {
                model: "claude-opus-5-5".into(),
                cache_write_known: true,
                cache_ttl_known: true,
                input: 1_000_000,
                ..Default::default()
            }],
            ..Default::default()
        };
        let result = Summary::from_chats(&[chat]);
        assert_eq!(result.known_chats, 0);
        assert_eq!(result.partial_chats, 1);
        assert_eq!(result.label(), "$4.00");
    }
    #[test]
    fn unknown_context_tiers_are_ranges_and_known_tiers_use_request_level_pricing() {
        let mut group = UsageGroup {
            model: "gpt-6.2-sol".into(),
            cache_write_known: true,
            cache_ttl_known: true,
            input: 1_000_000,
            cached: 500_000,
            output: 100_000,
            ..Default::default()
        };
        let value = range(&group).unwrap();
        assert_eq!(value.low, 2.05);
        assert_eq!(value.high, 4.1);
        group.long_context = Some(true);
        let price = range(&group).unwrap();
        assert_eq!(price.low, 4.1);
        assert_eq!(price.high, 4.1);
        group.speed = "ultrafast".into();
        assert!((estimate(&group).unwrap() - 12.3).abs() < 1e-8);
    }
    #[test]
    fn reported_values_win_partial_unknown_models_stay_visible_and_duplicate_chats_do_not_inflate_totals()
     {
        let known = UsageGroup {
            model: "claude-opus-5-5".into(),
            cache_write_known: true,
            cache_ttl_known: true,
            input: 1_000_000,
            output: 100_000,
            ..Default::default()
        };
        let chats = vec![
            ChatUsage {
                id: "one".into(),
                estimated_usd: Some(2.),
                groups: vec![known.clone()],
                ..Default::default()
            },
            ChatUsage {
                id: "one".into(),
                estimated_usd: Some(2.),
                ..Default::default()
            },
            ChatUsage {
                id: "two".into(),
                groups: vec![
                    known,
                    UsageGroup {
                        model: "unpriced".into(),
                        input: 100,
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
        ];
        let summary = Summary::from_chats(&chats);
        assert_eq!(summary.chats, 2);
        assert_eq!(summary.known_chats, 1);
        assert_eq!(summary.partial_chats, 1);
        assert_eq!(summary.provider_values, 1);
        assert_eq!(summary.low, 8.);
        assert_eq!(summary.label(), "$8.00");
    }
    #[test]
    fn claude_cache_reads_and_both_write_ttls_are_priced_separately() {
        let mut g = UsageGroup {
            model: "claude-opus-4-8".into(),
            input: 1_000_000,
            cached: 400_000,
            cache_write: 100_000,
            cache_write_1h: 20_000,
            output: 100_000,
            ..Default::default()
        };
        assert!((estimate(&g).unwrap() - 5.9).abs() < 1e-8);
        g.speed = "unknown".into();
        assert_eq!(estimate(&g), None);
    }
    #[test]
    fn cached_tokens_are_subtracted_from_uncached_input_and_unknown_models_are_not_priced() {
        let mut g = UsageGroup {
            model: "gpt-6.2-sol".into(),
            cache_write_known: true,
            cache_ttl_known: true,
            input: 1_000_000,
            cached: 500_000,
            output: 100_000,
            ..Default::default()
        };
        assert!((estimate(&g).unwrap() - 2.05).abs() < 1e-8);
        g.model = "unknown-model".into();
        assert_eq!(estimate(&g), None);
        g.model = "gpt-6.2-sol".into();
        g.speed = "not-priced".into();
        assert_eq!(estimate(&g), None);
    }
    #[test]
    fn large_counts_use_billions_and_trillions() {
        assert_eq!(compact(28_697_300_000), "28.7B");
        assert_eq!(compact(1_200_000_000_000), "1.2T");
    }
}
