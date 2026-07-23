use std::collections::{BTreeMap, HashMap};

use chrono::{DateTime, Utc};

use crate::domain::{TokenBreakdown, TokenEntry, UsageBucket};
use crate::pricing::{detect_model_family, PricingTable};

pub fn round_to_half_hour_utc(ts: DateTime<Utc>) -> DateTime<Utc> {
    let timestamp = ts.timestamp();
    let bucket_timestamp = timestamp - timestamp.rem_euclid(30 * 60);
    DateTime::from_timestamp(bucket_timestamp, 0).expect("valid UTC timestamp")
}

pub fn dedupe_token_entries_by_key(entries: Vec<TokenEntry>) -> Vec<TokenEntry> {
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut out: Vec<TokenEntry> = Vec::with_capacity(entries.len());

    for entry in entries {
        let Some(key) = entry.dedup_key.clone() else {
            out.push(entry);
            continue;
        };

        if let Some(&idx) = seen.get(&key) {
            if entry.tokens.total_tokens() > out[idx].tokens.total_tokens() {
                out[idx] = entry;
            }
            continue;
        }

        seen.insert(key, out.len());
        out.push(entry);
    }

    out
}

pub fn aggregate_entries(entries: &[TokenEntry], pricing: &PricingTable) -> Vec<UsageBucket> {
    let mut grouped: BTreeMap<BucketKey, TokenBreakdown> = BTreeMap::new();

    for entry in entries {
        let key = BucketKey {
            source: entry.source.clone(),
            model: entry.model.clone(),
            project: entry.project.clone(),
            bucket_start: round_to_half_hour_utc(entry.timestamp),
        };
        let tokens = grouped.entry(key).or_default();
        add_clamped(tokens, entry.tokens);
    }

    grouped
        .into_iter()
        .map(|(key, tokens)| {
            let cost = pricing.estimate_microusd(&key.model, tokens);
            UsageBucket {
                source: key.source,
                model_family: detect_model_family(&key.model),
                model: key.model,
                project: key.project,
                bucket_start: key.bucket_start,
                tokens,
                total_tokens: tokens.total_tokens(),
                estimated_cost_microusd: cost.microusd,
                price_unknown: cost.price_unknown,
            }
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct BucketKey {
    source: String,
    model: String,
    project: String,
    bucket_start: DateTime<Utc>,
}

fn add_clamped(acc: &mut TokenBreakdown, tokens: TokenBreakdown) {
    acc.input_tokens += tokens.input_tokens.max(0);
    acc.output_tokens += tokens.output_tokens.max(0);
    acc.cached_input_tokens += tokens.cached_input_tokens.max(0);
    acc.cache_creation_input_tokens += tokens.cache_creation_input_tokens.max(0);
    acc.reasoning_output_tokens += tokens.reasoning_output_tokens.max(0);
}

#[cfg(test)]
mod tests {
    use chrono::{TimeZone, Utc};

    use super::*;
    use crate::domain::TokenBreakdown;

    fn entry(ts_minute: u32, tokens: TokenBreakdown) -> TokenEntry {
        TokenEntry {
            source: "codex".to_string(),
            model: "gpt-5-codex".to_string(),
            project: "amos".to_string(),
            timestamp: Utc.with_ymd_and_hms(2026, 7, 20, 8, ts_minute, 1).unwrap(),
            tokens,
            dedup_key: None,
        }
    }

    #[test]
    fn round_to_half_hour_uses_utc_boundaries() {
        let before_half = Utc.with_ymd_and_hms(2026, 7, 20, 8, 29, 59).unwrap();
        let after_half = Utc.with_ymd_and_hms(2026, 7, 20, 8, 30, 1).unwrap();

        assert_eq!(
            round_to_half_hour_utc(before_half),
            Utc.with_ymd_and_hms(2026, 7, 20, 8, 0, 0).unwrap()
        );
        assert_eq!(
            round_to_half_hour_utc(after_half),
            Utc.with_ymd_and_hms(2026, 7, 20, 8, 30, 0).unwrap()
        );
    }

    #[test]
    fn dedupe_by_key_keeps_largest_token_total() {
        let smaller = TokenEntry {
            dedup_key: Some("codex:same".to_string()),
            tokens: TokenBreakdown {
                input_tokens: 10,
                ..TokenBreakdown::default()
            },
            ..entry(5, TokenBreakdown::default())
        };
        let larger = TokenEntry {
            dedup_key: Some("codex:same".to_string()),
            tokens: TokenBreakdown {
                input_tokens: 20,
                ..TokenBreakdown::default()
            },
            ..entry(5, TokenBreakdown::default())
        };

        let deduped = dedupe_token_entries_by_key(vec![smaller, larger]);

        assert_eq!(deduped.len(), 1);
        assert_eq!(deduped[0].tokens.input_tokens, 20);
    }

    #[test]
    fn aggregate_entries_sums_same_half_hour_and_splits_different_buckets() {
        let pricing = PricingTable::codex_defaults();
        let entries = vec![
            entry(
                5,
                TokenBreakdown {
                    input_tokens: 10,
                    output_tokens: 1,
                    ..TokenBreakdown::default()
                },
            ),
            entry(
                20,
                TokenBreakdown {
                    input_tokens: 7,
                    cached_input_tokens: 3,
                    ..TokenBreakdown::default()
                },
            ),
            entry(
                35,
                TokenBreakdown {
                    input_tokens: 100,
                    ..TokenBreakdown::default()
                },
            ),
        ];

        let buckets = aggregate_entries(&entries, &pricing);

        assert_eq!(buckets.len(), 2);
        assert_eq!(
            buckets[0].bucket_start,
            Utc.with_ymd_and_hms(2026, 7, 20, 8, 0, 0).unwrap()
        );
        assert_eq!(buckets[0].tokens.input_tokens, 17);
        assert_eq!(buckets[0].tokens.output_tokens, 1);
        assert_eq!(buckets[0].tokens.cached_input_tokens, 3);
        assert_eq!(buckets[0].total_tokens, 21);
        assert_eq!(
            buckets[1].bucket_start,
            Utc.with_ymd_and_hms(2026, 7, 20, 8, 30, 0).unwrap()
        );
        assert_eq!(buckets[1].total_tokens, 100);
    }
}
