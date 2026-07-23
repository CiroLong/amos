use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenBreakdown {
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub cached_input_tokens: i64,
    pub cache_creation_input_tokens: i64,
    pub reasoning_output_tokens: i64,
}

impl TokenBreakdown {
    pub fn total_tokens(self) -> i64 {
        self.input_tokens
            + self.output_tokens
            + self.cached_input_tokens
            + self.cache_creation_input_tokens
            + self.reasoning_output_tokens
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenEntry {
    pub source: String,
    pub model: String,
    pub project: String,
    pub timestamp: DateTime<Utc>,
    pub tokens: TokenBreakdown,
    pub dedup_key: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageBucket {
    pub source: String,
    pub model: String,
    pub model_family: String,
    pub project: String,
    pub bucket_start: DateTime<Utc>,
    pub tokens: TokenBreakdown,
    pub total_tokens: i64,
    pub estimated_cost_microusd: i64,
    pub price_unknown: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_breakdown_total_sums_all_non_overlapping_dimensions() {
        let tokens = TokenBreakdown {
            input_tokens: 10,
            output_tokens: 20,
            cached_input_tokens: 30,
            cache_creation_input_tokens: 40,
            reasoning_output_tokens: 50,
        };

        assert_eq!(tokens.total_tokens(), 150);
    }
}
