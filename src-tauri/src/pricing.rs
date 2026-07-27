use crate::domain::TokenBreakdown;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CostEstimate {
    pub microusd: i64,
    pub price_unknown: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct PricingRow {
    pub pattern: &'static str,
    pub input_price_per_mtok: f64,
    pub output_price_per_mtok: f64,
    pub cache_read_price_per_mtok: f64,
    pub cache_creation_price_per_mtok: f64,
    pub reasoning_price_per_mtok: f64,
}

#[derive(Debug, Clone)]
pub struct PricingTable {
    rows: Vec<PricingRow>,
}

impl PricingTable {
    pub fn defaults() -> Self {
        Self {
            rows: vec![
                // Anthropic
                PricingRow::new("claude-3-5-sonnet%", 3.0, 15.0, 0.3, 3.75, 15.0),
                PricingRow::new("claude-3-5-haiku%", 0.8, 4.0, 0.08, 1.0, 4.0),
                PricingRow::new("claude-3-opus%", 15.0, 75.0, 1.5, 18.75, 75.0),
                PricingRow::new("claude-sonnet-4%", 3.0, 15.0, 0.3, 3.75, 15.0),
                PricingRow::new("claude-opus-4%", 15.0, 75.0, 1.5, 18.75, 75.0),
                PricingRow::new("claude-haiku-4%", 1.0, 5.0, 0.1, 1.25, 5.0),
                PricingRow::new("claude-opus-4-5%", 5.0, 25.0, 0.5, 6.25, 25.0),
                PricingRow::new("claude-opus-4-6%", 5.0, 25.0, 0.5, 6.25, 25.0),
                PricingRow::new("claude-opus-4-7%", 5.0, 25.0, 0.5, 6.25, 25.0),
                PricingRow::new("claude-opus-4-8%", 5.0, 25.0, 0.5, 6.25, 25.0),
                PricingRow::new("claude-sonnet-4-5%", 3.0, 15.0, 0.3, 3.75, 15.0),
                PricingRow::new("claude-sonnet-4-6%", 3.0, 15.0, 0.3, 3.75, 15.0),
                PricingRow::new("claude-haiku-4-5%", 1.0, 5.0, 0.1, 1.25, 5.0),
                // OpenAI GPT
                PricingRow::new("gpt-4o-mini", 0.15, 0.6, 0.0, 0.0, 0.0),
                PricingRow::new("gpt-4o", 2.5, 10.0, 0.0, 0.0, 0.0),
                PricingRow::new("gpt-4-turbo%", 10.0, 30.0, 0.0, 0.0, 0.0),
                PricingRow::new("gpt-4.1-mini", 0.4, 1.6, 0.0, 0.0, 0.0),
                PricingRow::new("gpt-4.1-nano", 0.1, 0.4, 0.0, 0.0, 0.0),
                PricingRow::new("gpt-4.1", 2.0, 8.0, 0.0, 0.0, 0.0),
                PricingRow::new("gpt-5.6-sol%", 5.0, 30.0, 0.5, 0.0, 30.0),
                PricingRow::new("gpt-5.6%", 5.0, 30.0, 0.5, 0.0, 30.0),
                PricingRow::new("gpt-5.5%", 5.0, 30.0, 0.5, 0.0, 30.0),
                PricingRow::new("codex-auto-review%", 2.5, 15.0, 0.25, 0.0, 15.0),
                PricingRow::new("gpt-5.4%", 2.5, 15.0, 0.25, 0.0, 15.0),
                PricingRow::new("gpt-5.3%", 1.75, 14.0, 0.175, 0.0, 14.0),
                PricingRow::new("gpt-5.2%", 1.75, 14.0, 0.175, 0.0, 14.0),
                PricingRow::new("gpt-5.1%", 1.25, 10.0, 0.125, 0.0, 10.0),
                PricingRow::new("gpt-5-codex%", 1.25, 10.0, 0.125, 0.0, 10.0),
                PricingRow::new("gpt-5-mini%", 0.25, 2.0, 0.025, 0.0, 2.0),
                PricingRow::new("gpt-5-nano%", 0.05, 0.4, 0.005, 0.0, 0.4),
                PricingRow::new("gpt-5%", 1.25, 10.0, 0.125, 0.0, 10.0),
                // OpenAI reasoning
                PricingRow::new("o1-mini", 1.1, 4.4, 0.0, 0.0, 4.4),
                PricingRow::new("o1-pro", 150.0, 600.0, 0.0, 0.0, 600.0),
                PricingRow::new("o1", 15.0, 60.0, 0.0, 0.0, 60.0),
                PricingRow::new("o3-mini", 1.1, 4.4, 0.0, 0.0, 4.4),
                PricingRow::new("o3", 2.0, 8.0, 0.0, 0.0, 8.0),
                PricingRow::new("o4-mini", 1.1, 4.4, 0.0, 0.0, 4.4),
                // Google
                PricingRow::new("gemini-2.5-pro%", 1.25, 10.0, 0.625, 0.0, 0.0),
                PricingRow::new("gemini-2.5-flash%", 0.15, 0.6, 0.075, 0.0, 0.0),
                PricingRow::new("gemini-2.0-flash%", 0.1, 0.4, 0.05, 0.0, 0.0),
                PricingRow::new("gemini-3-pro%", 2.0, 12.0, 0.2, 0.0, 0.0),
                PricingRow::new("gemini-3-flash%", 0.5, 3.0, 0.05, 0.0, 0.0),
                // xAI
                PricingRow::new("grok-3%", 3.0, 15.0, 0.0, 0.0, 0.0),
                // DeepSeek
                PricingRow::new("deepseek-v3%", 0.27, 1.1, 0.0, 0.0, 0.0),
                PricingRow::new("deepseek-r1%", 0.55, 2.19, 0.0, 0.0, 2.19),
                // Moonshot
                PricingRow::new("kimi-k2.7-code-highspeed%", 0.95, 4.0, 0.19, 0.0, 4.0),
                PricingRow::new("kimi-k2.7-code%", 0.95, 4.0, 0.19, 0.0, 4.0),
                PricingRow::new("kimi-for-coding%", 0.95, 4.0, 0.19, 0.0, 4.0),
                PricingRow::new("kimi-code%", 0.95, 4.0, 0.19, 0.0, 4.0),
            ],
        }
    }

    pub fn estimate_microusd(&self, model: &str, tokens: TokenBreakdown) -> CostEstimate {
        let Some(row) = self.match_row(model) else {
            return CostEstimate {
                microusd: 0,
                price_unknown: true,
            };
        };

        let usd = mtok(tokens.input_tokens) * row.input_price_per_mtok
            + mtok(tokens.output_tokens) * row.output_price_per_mtok
            + mtok(tokens.cached_input_tokens) * row.cache_read_price_per_mtok
            + mtok(tokens.cache_creation_input_tokens) * row.cache_creation_price_per_mtok
            + mtok(tokens.reasoning_output_tokens) * row.reasoning_price_per_mtok;

        CostEstimate {
            microusd: (usd * 1_000_000.0).round() as i64,
            price_unknown: false,
        }
    }

    fn match_row(&self, model: &str) -> Option<&PricingRow> {
        let model = model.to_lowercase();
        self.rows
            .iter()
            .filter_map(|row| {
                let pattern = row.pattern.trim_end_matches('%').to_lowercase();
                if !pattern.is_empty() && model.contains(&pattern) {
                    Some((row, pattern.len()))
                } else {
                    None
                }
            })
            .max_by_key(|(_, pattern_len)| *pattern_len)
            .map(|(row, _)| row)
    }
}

impl PricingRow {
    const fn new(
        pattern: &'static str,
        input_price_per_mtok: f64,
        output_price_per_mtok: f64,
        cache_read_price_per_mtok: f64,
        cache_creation_price_per_mtok: f64,
        reasoning_price_per_mtok: f64,
    ) -> Self {
        Self {
            pattern,
            input_price_per_mtok,
            output_price_per_mtok,
            cache_read_price_per_mtok,
            cache_creation_price_per_mtok,
            reasoning_price_per_mtok,
        }
    }
}

fn mtok(tokens: i64) -> f64 {
    tokens.max(0) as f64 / 1_000_000.0
}

pub fn detect_model_family(model: &str) -> String {
    let lower = model.to_lowercase();
    match lower.as_str() {
        _ if lower.contains("claude")
            || lower.contains("sonnet")
            || lower.contains("haiku")
            || lower.contains("opus") =>
        {
            "anthropic".to_string()
        }
        _ if lower.contains("gpt")
            || lower.contains("o1")
            || lower.contains("o3")
            || lower.contains("o4")
            || lower.contains("chatgpt")
            || lower.contains("codex") =>
        {
            "openai".to_string()
        }
        _ if lower.contains("gemini") || lower.contains("palm") => "google".to_string(),
        _ if lower.contains("grok") => "xai".to_string(),
        _ if lower.contains("deepseek") => "deepseek".to_string(),
        _ if lower.contains("kimi") || lower.contains("moonshot") => "moonshot".to_string(),
        _ if lower.contains("llama") || lower.contains("codellama") => "meta".to_string(),
        _ if lower.contains("mistral") || lower.contains("mixtral") => "mistral".to_string(),
        _ if lower.contains("seed") => "seed".to_string(),
        _ => "unknown".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn estimate_uses_longest_case_insensitive_contains_match() {
        let table = PricingTable::defaults();

        let cost = table.estimate_microusd(
            "gpt-5-codex-2026-07",
            TokenBreakdown {
                input_tokens: 1_000_000,
                output_tokens: 100_000,
                cached_input_tokens: 1_000_000,
                cache_creation_input_tokens: 0,
                reasoning_output_tokens: 10_000,
            },
        );

        assert_eq!(cost.microusd, 2_475_000);
        assert!(!cost.price_unknown);
    }

    #[test]
    fn estimate_unknown_model_keeps_tokens_but_marks_price_unknown() {
        let table = PricingTable::defaults();

        let cost = table.estimate_microusd(
            "unknown-model",
            TokenBreakdown {
                input_tokens: 1_000_000,
                ..TokenBreakdown::default()
            },
        );

        assert_eq!(cost.microusd, 0);
        assert!(cost.price_unknown);
    }

    #[test]
    fn estimate_uses_synced_gpt_5_6_static_price() {
        let table = PricingTable::defaults();

        let cost = table.estimate_microusd(
            "gpt-5.6-sol-2026-07",
            TokenBreakdown {
                input_tokens: 1_000_000,
                output_tokens: 1_000_000,
                cached_input_tokens: 1_000_000,
                reasoning_output_tokens: 1_000_000,
                ..TokenBreakdown::default()
            },
        );

        assert_eq!(cost.microusd, 65_500_000);
        assert!(!cost.price_unknown);
    }

    #[test]
    fn estimate_codex_auto_review_uses_gpt_5_4_fallback_price() {
        let table = PricingTable::defaults();

        let cost = table.estimate_microusd(
            "codex-auto-review-2026-07",
            TokenBreakdown {
                input_tokens: 1_000_000,
                output_tokens: 1_000_000,
                cached_input_tokens: 1_000_000,
                reasoning_output_tokens: 1_000_000,
                ..TokenBreakdown::default()
            },
        );

        assert_eq!(cost.microusd, 32_750_000);
        assert!(!cost.price_unknown);
    }

    #[test]
    fn estimate_uses_synced_anthropic_cache_creation_and_reasoning_prices() {
        let table = PricingTable::defaults();

        let cost = table.estimate_microusd(
            "claude-sonnet-4-5-20260701",
            TokenBreakdown {
                input_tokens: 1_000_000,
                output_tokens: 1_000_000,
                cached_input_tokens: 1_000_000,
                cache_creation_input_tokens: 1_000_000,
                reasoning_output_tokens: 1_000_000,
            },
        );

        assert_eq!(cost.microusd, 37_050_000);
        assert!(!cost.price_unknown);
    }

    #[test]
    fn estimate_uses_synced_kimi_code_prices() {
        let table = PricingTable::defaults();

        let cost = table.estimate_microusd(
            "kimi-code/kimi-for-coding",
            TokenBreakdown {
                input_tokens: 1_000_000,
                output_tokens: 1_000_000,
                cached_input_tokens: 1_000_000,
                cache_creation_input_tokens: 1_000_000,
                reasoning_output_tokens: 0,
            },
        );

        assert_eq!(cost.microusd, 5_140_000);
        assert!(!cost.price_unknown);
    }

    #[test]
    fn detect_model_family_handles_openai_models() {
        assert_eq!(detect_model_family("gpt-5-codex"), "openai");
        assert_eq!(detect_model_family("codex-auto-review"), "openai");
        assert_eq!(detect_model_family("claude-sonnet-4-6"), "anthropic");
        assert_eq!(detect_model_family("kimi-code/kimi-for-coding"), "moonshot");
        assert_eq!(detect_model_family("llama-3.1-70b"), "meta");
        assert_eq!(detect_model_family("mistral-large"), "mistral");
        assert_eq!(detect_model_family("seed-code-0608"), "seed");
        assert_eq!(detect_model_family("mystery-model"), "unknown");
    }
}
