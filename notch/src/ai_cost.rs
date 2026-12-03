//! Provider estimates take precedence. Fallback is standard API-equivalent pricing,
//! verified 2026-12-03: https://developers.openai.com/api/docs/pricing
use crate::ai::{ChatUsage, UsageGroup};
pub fn estimate(g: &UsageGroup) -> Option<f64> {
    let model = g.model.strip_prefix("openai/").unwrap_or(&g.model);
    if model.starts_with("claude-") {
        let (i, o, c) = match model {
            "claude-opus-4-7" | "claude-opus-4-8" | "claude-opus-4-6" | "claude-opus-4-5"
            | "claude-opus-5" => (5., 25., 0.5),
            "claude-sonnet-5" => (2., 10., 0.2),
            "claude-sonnet-5-5" => (2., 10., 0.1),
            "claude-opus-5-5" => (4., 20., 0.2),
            "claude-sonnet-4-6" => (3., 15., 0.3),
            "claude-haiku-4-5" => (1., 5., 0.1),
            _ => return None,
        };
        if !matches!(g.speed.as_str(), "" | "standard")
            || g.cache_write_1h > g.cache_write
            || g.cached.saturating_add(g.cache_write) > g.input
        {
            return None;
        }
        return Some(
            ((g.input - g.cached - g.cache_write) as f64 * i
                + g.cached as f64 * c
                + (g.cache_write - g.cache_write_1h) as f64 * i * 1.25
                + g.cache_write_1h as f64 * i * 2.0
                + g.output as f64 * o)
                / 1e6,
        );
    }
    let (i, o, c) = match model {
        "gpt-6.2-astra" => (8., 40., 0.4),
        "gpt-6.2-sol" | "gpt-6.1-sol" => (2., 10., 0.1),
        "gpt-6-astra" => (10., 50., 1.),
        "gpt-6.1-terra" => (1., 5., 0.05),
        "gpt-6-luna" => (0.1, 0.5, 0.01),
        "gpt-6-sol" => (2., 10., 0.2),
        "gpt-5.5" => (5., 30., 0.5),
        "gpt-5.4" => (2.5, 15., 0.25),
        _ => return None,
    };
    let factor = match g.speed.as_str() {
        "" | "standard" | "priority_normal" => 1.0,
        "fast" | "priority"
            if matches!(
                model,
                "gpt-6.2-astra" | "gpt-6.2-sol" | "gpt-6.1-sol" | "gpt-6-astra"
            ) =>
        {
            2.0
        }
        "ultrafast" if matches!(model, "gpt-6.2-astra" | "gpt-6.2-sol") => 3.0,
        _ => return None,
    };
    if g.cached > g.input {
        return None;
    }
    Some(
        (g.input.saturating_sub(g.cached) as f64 * i + g.cached as f64 * c + g.output as f64 * o)
            / 1e6
            * factor,
    )
}
pub fn chat_estimate(chat: &ChatUsage) -> Option<f64> {
    chat.estimated_usd.or_else(|| {
        if chat.groups.is_empty() {
            None
        } else {
            chat.groups
                .iter()
                .try_fold(0., |sum, g| estimate(g).map(|v| sum + v))
        }
    })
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
    use super::*;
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
