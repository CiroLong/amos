use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};

use crate::scanner::ScanStatus;
use crate::storage::Storage;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsageRange {
    OneDay,
    SevenDays,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeatmapRange {
    SevenDays,
    ThreeMonths,
    OneYear,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageSummary {
    pub tokens: i64,
    pub estimated_cost_microusd: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrendPoint {
    pub date: String,
    pub tokens: i64,
    pub estimated_cost_microusd: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelSummary {
    pub model: String,
    pub tokens: i64,
    pub estimated_cost_microusd: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeatmapDay {
    pub date: String,
    pub tokens: i64,
    pub estimated_cost_microusd: i64,
    pub top_model: Option<String>,
    pub level: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityHeatmap {
    pub range: String,
    pub days: Vec<HeatmapDay>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverallUsage {
    pub today: UsageSummary,
    pub seven_days: UsageSummary,
    pub all_time: UsageSummary,
    pub top_models: Vec<ModelSummary>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageOverview {
    pub generated_at: DateTime<Utc>,
    pub range: String,
    pub overall: OverallUsage,
    pub today: UsageSummary,
    pub seven_days: UsageSummary,
    pub all_time: UsageSummary,
    pub trend: Vec<TrendPoint>,
    pub heatmap: ActivityHeatmap,
    pub top_models: Vec<ModelSummary>,
    pub price_unknown_models: Vec<String>,
    pub status: ScanStatus,
}

pub struct Analytics;

impl Analytics {
    pub fn usage_overview(
        storage: &Storage,
        range: UsageRange,
        heatmap_range: HeatmapRange,
        source_filter: &str,
        status: ScanStatus,
        now: DateTime<Utc>,
    ) -> anyhow::Result<UsageOverview> {
        let today_start = now
            .date_naive()
            .and_hms_opt(0, 0, 0)
            .expect("midnight is a valid time")
            .and_utc();
        let seven_days_start = today_start - Duration::days(6);
        let heatmap_days = heatmap_range.days();
        let heatmap_start = today_start - Duration::days((heatmap_days - 1) as i64);

        Ok(UsageOverview {
            generated_at: now,
            range: range.as_str().to_string(),
            overall: OverallUsage {
                today: storage.sum_usage_between(today_start, now, "all")?,
                seven_days: storage.sum_usage_between(seven_days_start, now, "all")?,
                all_time: storage.sum_usage_all_time("all")?,
                top_models: storage.top_models_between(seven_days_start, now, "all", 3)?,
            },
            today: storage.sum_usage_between(today_start, now, source_filter)?,
            seven_days: storage.sum_usage_between(seven_days_start, now, source_filter)?,
            all_time: storage.sum_usage_all_time(source_filter)?,
            trend: storage.trend_by_day(seven_days_start, 7, source_filter)?,
            heatmap: ActivityHeatmap {
                range: heatmap_range.as_str().to_string(),
                days: storage.heatmap_by_day(heatmap_start, heatmap_days, "all")?,
            },
            top_models: storage.top_models_between(seven_days_start, now, source_filter, 3)?,
            price_unknown_models: storage.unknown_price_models_between(
                seven_days_start,
                now,
                source_filter,
            )?,
            status,
        })
    }
}

impl HeatmapRange {
    pub fn as_str(self) -> &'static str {
        match self {
            HeatmapRange::SevenDays => "7D",
            HeatmapRange::ThreeMonths => "3M",
            HeatmapRange::OneYear => "1Y",
        }
    }

    pub fn days(self) -> usize {
        match self {
            HeatmapRange::SevenDays => 7,
            HeatmapRange::ThreeMonths => 90,
            HeatmapRange::OneYear => 365,
        }
    }
}

impl UsageRange {
    pub fn as_str(self) -> &'static str {
        match self {
            UsageRange::OneDay => "1D",
            UsageRange::SevenDays => "7D",
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use chrono::{TimeZone, Utc};

    use super::*;
    use crate::domain::{TokenBreakdown, UsageBucket};

    fn storage() -> Storage {
        let storage = Storage::open(Path::new(":memory:")).unwrap();
        storage.init_schema().unwrap();
        storage
    }

    fn bucket(day: u32, total_tokens: i64) -> UsageBucket {
        bucket_for("codex", "gpt-5-codex", "openai", day, total_tokens)
    }

    fn bucket_for(
        source: &str,
        model: &str,
        model_family: &str,
        day: u32,
        total_tokens: i64,
    ) -> UsageBucket {
        let tokens = TokenBreakdown {
            input_tokens: total_tokens,
            ..TokenBreakdown::default()
        };
        UsageBucket {
            source: source.to_string(),
            model: model.to_string(),
            model_family: model_family.to_string(),
            project: "amos".to_string(),
            bucket_start: Utc.with_ymd_and_hms(2026, 7, day, 8, 0, 0).unwrap(),
            tokens,
            total_tokens,
            estimated_cost_microusd: total_tokens * 10,
            price_unknown: false,
        }
    }

    #[test]
    fn usage_overview_summarizes_today_seven_day_all_time_trend_and_top_models() {
        let storage = storage();
        storage
            .upsert_buckets(&[bucket(20, 126), bucket(19, 60), bucket(10, 40)])
            .unwrap();

        let overview = Analytics::usage_overview(
            &storage,
            UsageRange::SevenDays,
            HeatmapRange::OneYear,
            "all",
            ScanStatus::default(),
            Utc.with_ymd_and_hms(2026, 7, 20, 12, 0, 0).unwrap(),
        )
        .unwrap();

        assert_eq!(overview.today.tokens, 126);
        assert_eq!(overview.seven_days.tokens, 186);
        assert_eq!(overview.all_time.tokens, 226);
        assert_eq!(overview.overall.today.tokens, 126);
        assert_eq!(overview.overall.seven_days.tokens, 186);
        assert_eq!(overview.overall.all_time.tokens, 226);
        assert_eq!(overview.overall.top_models[0].model, "gpt-5-codex");
        assert_eq!(overview.trend.len(), 7);
        assert_eq!(overview.top_models[0].model, "gpt-5-codex");
        assert_eq!(overview.heatmap.range, "1Y");
        assert_eq!(overview.heatmap.days.len(), 365);
        assert_eq!(overview.heatmap.days[364].date, "2026-07-20");
        assert_eq!(overview.heatmap.days[364].tokens, 126);
        assert_eq!(
            overview.heatmap.days[364].top_model.as_deref(),
            Some("gpt-5-codex")
        );
        assert_eq!(
            overview
                .heatmap
                .days
                .iter()
                .filter(|day| day.tokens > 0)
                .count(),
            3
        );
        assert_eq!(overview.heatmap.days[364].level, 4);
    }

    #[test]
    fn usage_overview_returns_the_requested_heatmap_range() {
        let storage = storage();
        storage
            .upsert_buckets(&[bucket(20, 126), bucket(19, 60), bucket(10, 40)])
            .unwrap();
        let now = Utc.with_ymd_and_hms(2026, 7, 20, 12, 0, 0).unwrap();

        for (range, label, days, first_date, active_days) in [
            (HeatmapRange::SevenDays, "7D", 7, "2026-07-14", 2),
            (HeatmapRange::ThreeMonths, "3M", 90, "2026-04-22", 3),
            (HeatmapRange::OneYear, "1Y", 365, "2025-07-21", 3),
        ] {
            let overview = Analytics::usage_overview(
                &storage,
                UsageRange::SevenDays,
                range,
                "all",
                ScanStatus::default(),
                now,
            )
            .unwrap();

            assert_eq!(overview.heatmap.range, label);
            assert_eq!(overview.heatmap.days.len(), days);
            assert_eq!(overview.heatmap.days[0].date, first_date);
            assert_eq!(overview.heatmap.days[days - 1].date, "2026-07-20");
            assert_eq!(
                overview
                    .heatmap
                    .days
                    .iter()
                    .filter(|day| day.tokens > 0)
                    .count(),
                active_days
            );
        }
    }

    #[test]
    fn usage_overview_filters_each_supported_source() {
        let storage = storage();
        storage
            .upsert_buckets(&[
                bucket_for("codex", "gpt-5-codex", "openai", 20, 100),
                bucket_for("claude-code", "claude-sonnet-4-6", "anthropic", 20, 200),
                bucket_for(
                    "kimi-code",
                    "kimi-code/kimi-for-coding",
                    "moonshot",
                    20,
                    300,
                ),
            ])
            .unwrap();
        let now = Utc.with_ymd_and_hms(2026, 7, 20, 12, 0, 0).unwrap();

        for (source, tokens, top_model) in [
            ("codex", 100, "gpt-5-codex"),
            ("claude-code", 200, "claude-sonnet-4-6"),
            ("kimi-code", 300, "kimi-code/kimi-for-coding"),
        ] {
            let overview = Analytics::usage_overview(
                &storage,
                UsageRange::SevenDays,
                HeatmapRange::SevenDays,
                source,
                ScanStatus::default(),
                now,
            )
            .unwrap();

            assert_eq!(overview.today.tokens, tokens);
            assert_eq!(overview.seven_days.tokens, tokens);
            assert_eq!(overview.all_time.tokens, tokens);
            assert_eq!(overview.top_models[0].model, top_model);
            assert_eq!(overview.overall.today.tokens, 600);
            assert_eq!(overview.overall.seven_days.tokens, 600);
            assert_eq!(overview.overall.all_time.tokens, 600);
            assert_eq!(
                overview.overall.top_models[0].model,
                "kimi-code/kimi-for-coding"
            );
            assert_eq!(overview.overall.top_models[0].tokens, 300);
            assert_eq!(overview.heatmap.days[6].tokens, 600);
            assert_eq!(
                overview.heatmap.days[6].top_model.as_deref(),
                Some("kimi-code/kimi-for-coding")
            );
        }
    }
}
