use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::Context;
use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::analytics::{HeatmapDay, ModelSummary, TrendPoint, UsageSummary};
use crate::domain::TokenEntry;
use crate::domain::UsageBucket;

pub struct Storage {
    conn: Connection,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScanFileCache {
    pub path: PathBuf,
    pub source: String,
    pub parser_version: String,
    pub size: u64,
    pub mtime_unix_ms: i64,
    pub entries: Vec<TokenEntry>,
    pub complete_line_end: bool,
    pub parser_state_json: Value,
    pub last_scanned_at: DateTime<Utc>,
    pub last_error: String,
}

impl Storage {
    pub fn open(path: &Path) -> anyhow::Result<Self> {
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("create storage dir {}", parent.display()))?;
        }
        let conn = Connection::open(path)
            .with_context(|| format!("open SQLite database {}", path.display()))?;
        Ok(Self { conn })
    }

    pub fn init_schema(&self) -> anyhow::Result<()> {
        self.conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS usage_buckets (
                id INTEGER PRIMARY KEY,
                source TEXT NOT NULL,
                model TEXT NOT NULL,
                model_family TEXT NOT NULL DEFAULT '',
                project TEXT NOT NULL DEFAULT 'unknown',
                bucket_start TEXT NOT NULL,
                input_tokens INTEGER NOT NULL DEFAULT 0,
                output_tokens INTEGER NOT NULL DEFAULT 0,
                cached_input_tokens INTEGER NOT NULL DEFAULT 0,
                cache_creation_input_tokens INTEGER NOT NULL DEFAULT 0,
                reasoning_output_tokens INTEGER NOT NULL DEFAULT 0,
                total_tokens INTEGER NOT NULL DEFAULT 0,
                estimated_cost_microusd INTEGER NOT NULL DEFAULT 0,
                updated_at TEXT NOT NULL,
                UNIQUE (source, model, project, bucket_start)
            );

            CREATE INDEX IF NOT EXISTS idx_usage_buckets_time
                ON usage_buckets (bucket_start DESC);
            CREATE INDEX IF NOT EXISTS idx_usage_buckets_source_time
                ON usage_buckets (source, bucket_start DESC);

            CREATE TABLE IF NOT EXISTS scan_files (
                path TEXT PRIMARY KEY,
                source TEXT NOT NULL,
                parser_version TEXT NOT NULL,
                size INTEGER NOT NULL DEFAULT 0,
                mtime_unix_ms INTEGER NOT NULL DEFAULT 0,
                entries_json TEXT NOT NULL DEFAULT '[]',
                complete_line_end INTEGER NOT NULL DEFAULT 0,
                parser_state_json TEXT NOT NULL DEFAULT '{}',
                last_scanned_at TEXT NOT NULL,
                last_error TEXT NOT NULL DEFAULT ''
            );

            CREATE INDEX IF NOT EXISTS idx_scan_files_source
                ON scan_files (source);

            CREATE TABLE IF NOT EXISTS app_settings (
                key TEXT PRIMARY KEY,
                value_json TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            "#,
        )?;
        Ok(())
    }

    pub fn upsert_buckets(&self, buckets: &[UsageBucket]) -> anyhow::Result<usize> {
        let mut changed = 0;
        for bucket in buckets {
            changed += self.conn.execute(
                r#"
                INSERT INTO usage_buckets (
                    source, model, model_family, project, bucket_start,
                    input_tokens, output_tokens, cached_input_tokens,
                    cache_creation_input_tokens, reasoning_output_tokens,
                    total_tokens, estimated_cost_microusd, updated_at
                ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                ON CONFLICT(source, model, project, bucket_start)
                DO UPDATE SET
                    input_tokens = MAX(usage_buckets.input_tokens, excluded.input_tokens),
                    output_tokens = MAX(usage_buckets.output_tokens, excluded.output_tokens),
                    cached_input_tokens = MAX(usage_buckets.cached_input_tokens, excluded.cached_input_tokens),
                    cache_creation_input_tokens = MAX(usage_buckets.cache_creation_input_tokens, excluded.cache_creation_input_tokens),
                    reasoning_output_tokens = MAX(usage_buckets.reasoning_output_tokens, excluded.reasoning_output_tokens),
                    total_tokens = MAX(usage_buckets.input_tokens, excluded.input_tokens)
                        + MAX(usage_buckets.output_tokens, excluded.output_tokens)
                        + MAX(usage_buckets.cached_input_tokens, excluded.cached_input_tokens)
                        + MAX(usage_buckets.cache_creation_input_tokens, excluded.cache_creation_input_tokens)
                        + MAX(usage_buckets.reasoning_output_tokens, excluded.reasoning_output_tokens),
                    estimated_cost_microusd = MAX(usage_buckets.estimated_cost_microusd, excluded.estimated_cost_microusd),
                    model_family = excluded.model_family,
                    updated_at = excluded.updated_at
                "#,
                params![
                    bucket.source,
                    bucket.model,
                    bucket.model_family,
                    bucket.project,
                    bucket.bucket_start.to_rfc3339(),
                    bucket.tokens.input_tokens,
                    bucket.tokens.output_tokens,
                    bucket.tokens.cached_input_tokens,
                    bucket.tokens.cache_creation_input_tokens,
                    bucket.tokens.reasoning_output_tokens,
                    bucket.total_tokens,
                    bucket.estimated_cost_microusd,
                    Utc::now().to_rfc3339(),
                ],
            )?;
        }
        Ok(changed)
    }

    pub fn get_scan_cache(&self, path: &Path) -> anyhow::Result<Option<ScanFileCache>> {
        let path_text = path.to_string_lossy();
        self.conn
            .query_row(
                r#"
                SELECT path, source, parser_version, size, mtime_unix_ms,
                       entries_json, complete_line_end, parser_state_json,
                       last_scanned_at, last_error
                FROM scan_files
                WHERE path = ?
                "#,
                params![path_text.as_ref()],
                |row| {
                    let entries_json: String = row.get(5)?;
                    let parser_state_json: String = row.get(7)?;
                    let last_scanned_at: String = row.get(8)?;
                    Ok(ScanFileCache {
                        path: PathBuf::from(row.get::<_, String>(0)?),
                        source: row.get(1)?,
                        parser_version: row.get(2)?,
                        size: row.get::<_, i64>(3)? as u64,
                        mtime_unix_ms: row.get(4)?,
                        entries: serde_json::from_str(&entries_json).map_err(|err| {
                            rusqlite::Error::FromSqlConversionFailure(
                                5,
                                rusqlite::types::Type::Text,
                                Box::new(err),
                            )
                        })?,
                        complete_line_end: row.get::<_, i64>(6)? != 0,
                        parser_state_json: serde_json::from_str(&parser_state_json).map_err(
                            |err| {
                                rusqlite::Error::FromSqlConversionFailure(
                                    7,
                                    rusqlite::types::Type::Text,
                                    Box::new(err),
                                )
                            },
                        )?,
                        last_scanned_at: DateTime::parse_from_rfc3339(&last_scanned_at)
                            .map_err(|err| {
                                rusqlite::Error::FromSqlConversionFailure(
                                    8,
                                    rusqlite::types::Type::Text,
                                    Box::new(err),
                                )
                            })?
                            .with_timezone(&Utc),
                        last_error: row.get(9)?,
                    })
                },
            )
            .optional()
            .map_err(Into::into)
    }

    pub fn upsert_scan_cache(&self, cache: &ScanFileCache) -> anyhow::Result<()> {
        let entries_json = serde_json::to_string(&cache.entries)?;
        let parser_state_json = serde_json::to_string(&cache.parser_state_json)?;
        let path_text = cache.path.to_string_lossy();

        self.conn.execute(
            r#"
            INSERT INTO scan_files (
                path, source, parser_version, size, mtime_unix_ms,
                entries_json, complete_line_end, parser_state_json,
                last_scanned_at, last_error
            ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            ON CONFLICT(path) DO UPDATE SET
                source = excluded.source,
                parser_version = excluded.parser_version,
                size = excluded.size,
                mtime_unix_ms = excluded.mtime_unix_ms,
                entries_json = excluded.entries_json,
                complete_line_end = excluded.complete_line_end,
                parser_state_json = excluded.parser_state_json,
                last_scanned_at = excluded.last_scanned_at,
                last_error = excluded.last_error
            "#,
            params![
                path_text.as_ref(),
                cache.source,
                cache.parser_version,
                cache.size as i64,
                cache.mtime_unix_ms,
                entries_json,
                if cache.complete_line_end { 1 } else { 0 },
                parser_state_json,
                cache.last_scanned_at.to_rfc3339(),
                cache.last_error,
            ],
        )?;
        Ok(())
    }

    pub fn delete_missing_scan_cache(
        &self,
        source: &str,
        seen_paths: &HashSet<PathBuf>,
    ) -> anyhow::Result<usize> {
        let mut stmt = self
            .conn
            .prepare("SELECT path FROM scan_files WHERE source = ?")?;
        let paths = stmt
            .query_map(params![source], |row| row.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;

        let mut deleted = 0;
        for path in paths {
            if seen_paths.contains(&PathBuf::from(&path)) {
                continue;
            }
            deleted += self.conn.execute(
                "DELETE FROM scan_files WHERE source = ? AND path = ?",
                params![source, path],
            )?;
        }

        Ok(deleted)
    }

    pub fn clear_usage_data(&self) -> anyhow::Result<()> {
        self.conn.execute_batch(
            r#"
            DELETE FROM usage_buckets;
            DELETE FROM scan_files;
            "#,
        )?;
        Ok(())
    }

    pub fn sum_usage_between(
        &self,
        start_utc: DateTime<Utc>,
        end_utc: DateTime<Utc>,
        source_filter: &str,
    ) -> anyhow::Result<UsageSummary> {
        self.conn
            .query_row(
                r#"
                SELECT
                    COALESCE(SUM(total_tokens), 0),
                    COALESCE(SUM(estimated_cost_microusd), 0)
                FROM usage_buckets
                WHERE bucket_start >= ?1
                  AND bucket_start < ?2
                  AND (?3 = 'all' OR source = ?4)
                "#,
                params![
                    start_utc.to_rfc3339(),
                    end_utc.to_rfc3339(),
                    source_filter,
                    source_filter
                ],
                |row| {
                    Ok(UsageSummary {
                        tokens: row.get(0)?,
                        estimated_cost_microusd: row.get(1)?,
                    })
                },
            )
            .map_err(Into::into)
    }

    pub fn sum_usage_all_time(&self, source_filter: &str) -> anyhow::Result<UsageSummary> {
        self.conn
            .query_row(
                r#"
                SELECT
                    COALESCE(SUM(total_tokens), 0),
                    COALESCE(SUM(estimated_cost_microusd), 0)
                FROM usage_buckets
                WHERE (?1 = 'all' OR source = ?2)
                "#,
                params![source_filter, source_filter],
                |row| {
                    Ok(UsageSummary {
                        tokens: row.get(0)?,
                        estimated_cost_microusd: row.get(1)?,
                    })
                },
            )
            .map_err(Into::into)
    }

    pub fn trend_by_day(
        &self,
        start_utc: DateTime<Utc>,
        days: usize,
        source_filter: &str,
    ) -> anyhow::Result<Vec<TrendPoint>> {
        let end_utc = start_utc + chrono::Duration::days(days as i64);
        let mut stmt = self.conn.prepare(
            r#"
            SELECT
                substr(bucket_start, 1, 10) AS bucket_day,
                COALESCE(SUM(total_tokens), 0),
                COALESCE(SUM(estimated_cost_microusd), 0)
            FROM usage_buckets
            WHERE bucket_start >= ?1
              AND bucket_start < ?2
              AND (?3 = 'all' OR source = ?4)
            GROUP BY bucket_day
            "#,
        )?;
        let rows = stmt
            .query_map(
                params![
                    start_utc.to_rfc3339(),
                    end_utc.to_rfc3339(),
                    source_filter,
                    source_filter
                ],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        UsageSummary {
                            tokens: row.get(1)?,
                            estimated_cost_microusd: row.get(2)?,
                        },
                    ))
                },
            )?
            .collect::<Result<std::collections::HashMap<_, _>, _>>()?;

        let mut trend = Vec::with_capacity(days);
        for offset in 0..days {
            let date = (start_utc + chrono::Duration::days(offset as i64))
                .format("%Y-%m-%d")
                .to_string();
            let summary = rows.get(&date).cloned().unwrap_or_default();
            trend.push(TrendPoint {
                date,
                tokens: summary.tokens,
                estimated_cost_microusd: summary.estimated_cost_microusd,
            });
        }
        Ok(trend)
    }

    pub fn heatmap_by_day(
        &self,
        start_utc: DateTime<Utc>,
        days: usize,
        source_filter: &str,
    ) -> anyhow::Result<Vec<HeatmapDay>> {
        let end_utc = start_utc + chrono::Duration::days(days as i64);
        let mut totals_stmt = self.conn.prepare(
            r#"
            SELECT
                substr(bucket_start, 1, 10) AS bucket_day,
                COALESCE(SUM(total_tokens), 0),
                COALESCE(SUM(estimated_cost_microusd), 0)
            FROM usage_buckets
            WHERE bucket_start >= ?1
              AND bucket_start < ?2
              AND (?3 = 'all' OR source = ?4)
            GROUP BY bucket_day
            "#,
        )?;
        let totals = totals_stmt
            .query_map(
                params![
                    start_utc.to_rfc3339(),
                    end_utc.to_rfc3339(),
                    source_filter,
                    source_filter
                ],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        UsageSummary {
                            tokens: row.get(1)?,
                            estimated_cost_microusd: row.get(2)?,
                        },
                    ))
                },
            )?
            .collect::<Result<HashMap<_, _>, _>>()?;

        let mut top_models_stmt = self.conn.prepare(
            r#"
            SELECT
                substr(bucket_start, 1, 10) AS bucket_day,
                model,
                COALESCE(SUM(total_tokens), 0) AS tokens
            FROM usage_buckets
            WHERE bucket_start >= ?1
              AND bucket_start < ?2
              AND (?3 = 'all' OR source = ?4)
            GROUP BY bucket_day, model
            HAVING tokens > 0
            ORDER BY bucket_day ASC, tokens DESC, model ASC
            "#,
        )?;
        let mut top_models = HashMap::new();
        let mut rows = top_models_stmt.query(params![
            start_utc.to_rfc3339(),
            end_utc.to_rfc3339(),
            source_filter,
            source_filter
        ])?;
        while let Some(row) = rows.next()? {
            let date = row.get::<_, String>(0)?;
            let model = row.get::<_, String>(1)?;
            top_models.entry(date).or_insert(model);
        }

        let max_tokens = totals
            .values()
            .map(|summary| summary.tokens)
            .max()
            .unwrap_or(0);
        let mut heatmap = Vec::with_capacity(days);
        for offset in 0..days {
            let date = (start_utc + chrono::Duration::days(offset as i64))
                .format("%Y-%m-%d")
                .to_string();
            let summary = totals.get(&date).cloned().unwrap_or_default();
            heatmap.push(HeatmapDay {
                date: date.clone(),
                tokens: summary.tokens,
                estimated_cost_microusd: summary.estimated_cost_microusd,
                top_model: top_models.get(&date).cloned(),
                level: heatmap_level(summary.tokens, max_tokens),
            });
        }
        Ok(heatmap)
    }

    pub fn top_models_between(
        &self,
        start_utc: DateTime<Utc>,
        end_utc: DateTime<Utc>,
        source_filter: &str,
        limit: usize,
    ) -> anyhow::Result<Vec<ModelSummary>> {
        let mut stmt = self.conn.prepare(
            r#"
            SELECT
                model,
                COALESCE(SUM(total_tokens), 0) AS tokens,
                COALESCE(SUM(estimated_cost_microusd), 0) AS cost
            FROM usage_buckets
            WHERE bucket_start >= ?1
              AND bucket_start < ?2
              AND (?3 = 'all' OR source = ?4)
            GROUP BY model
            HAVING tokens > 0
            ORDER BY tokens DESC, model ASC
            LIMIT ?5
            "#,
        )?;
        let models = stmt
            .query_map(
                params![
                    start_utc.to_rfc3339(),
                    end_utc.to_rfc3339(),
                    source_filter,
                    source_filter,
                    limit as i64
                ],
                |row| {
                    Ok(ModelSummary {
                        model: row.get(0)?,
                        tokens: row.get(1)?,
                        estimated_cost_microusd: row.get(2)?,
                    })
                },
            )?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(models)
    }

    pub fn unknown_price_models_between(
        &self,
        start_utc: DateTime<Utc>,
        end_utc: DateTime<Utc>,
        source_filter: &str,
    ) -> anyhow::Result<Vec<String>> {
        let mut stmt = self.conn.prepare(
            r#"
            SELECT DISTINCT model
            FROM usage_buckets
            WHERE bucket_start >= ?1
              AND bucket_start < ?2
              AND (?3 = 'all' OR source = ?4)
              AND estimated_cost_microusd = 0
              AND total_tokens > 0
            ORDER BY model ASC
            "#,
        )?;
        let models = stmt
            .query_map(
                params![
                    start_utc.to_rfc3339(),
                    end_utc.to_rfc3339(),
                    source_filter,
                    source_filter
                ],
                |row| row.get(0),
            )?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(models)
    }

    #[cfg(test)]
    pub fn sum_total_tokens_for_test(&self) -> i64 {
        self.conn
            .query_row(
                "SELECT COALESCE(SUM(total_tokens), 0) FROM usage_buckets",
                [],
                |row| row.get(0),
            )
            .unwrap()
    }
}

fn heatmap_level(tokens: i64, max_tokens: i64) -> i64 {
    if tokens <= 0 || max_tokens <= 0 {
        return 0;
    }
    let ratio = tokens as f64 / max_tokens as f64;
    match ratio {
        r if r <= 0.25 => 1,
        r if r <= 0.5 => 2,
        r if r <= 0.75 => 3,
        _ => 4,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{TokenBreakdown, TokenEntry, UsageBucket};
    use chrono::{TimeZone, Utc};
    use serde_json::json;

    fn storage() -> Storage {
        let storage = Storage::open(Path::new(":memory:")).unwrap();
        storage.init_schema().unwrap();
        storage
    }

    fn bucket(input_tokens: i64) -> UsageBucket {
        let tokens = TokenBreakdown {
            input_tokens,
            ..TokenBreakdown::default()
        };
        UsageBucket {
            source: "codex".to_string(),
            model: "gpt-5-codex".to_string(),
            model_family: "openai".to_string(),
            project: "amos".to_string(),
            bucket_start: Utc.with_ymd_and_hms(2026, 7, 20, 8, 0, 0).unwrap(),
            tokens,
            total_tokens: tokens.total_tokens(),
            estimated_cost_microusd: input_tokens * 2,
            price_unknown: false,
        }
    }

    fn entry(input_tokens: i64, dedup_key: &str) -> TokenEntry {
        TokenEntry {
            source: "codex".to_string(),
            model: "gpt-5-codex".to_string(),
            project: "amos".to_string(),
            timestamp: Utc.with_ymd_and_hms(2026, 7, 20, 8, 0, 0).unwrap(),
            tokens: TokenBreakdown {
                input_tokens,
                ..TokenBreakdown::default()
            },
            dedup_key: Some(dedup_key.to_string()),
        }
    }

    #[test]
    fn upsert_buckets_uses_max_semantics_for_active_bucket_totals() {
        let storage = storage();

        storage.upsert_buckets(&[bucket(100)]).unwrap();
        storage.upsert_buckets(&[bucket(80)]).unwrap();
        assert_eq!(stored_total_tokens(&storage), 100);

        storage.upsert_buckets(&[bucket(120)]).unwrap();
        assert_eq!(stored_total_tokens(&storage), 120);
    }

    #[test]
    fn scan_cache_round_trips_complete_entries_snapshot() {
        let storage = storage();
        let path = PathBuf::from("/tmp/amos/session.jsonl");
        let cache = ScanFileCache {
            path: path.clone(),
            source: "codex".to_string(),
            parser_version: "codex-v1".to_string(),
            size: 42,
            mtime_unix_ms: 1234,
            entries: vec![entry(10, "codex:abc")],
            complete_line_end: true,
            parser_state_json: json!({
                "sessionProject": "amos",
                "turnContextModel": "gpt-5-codex",
                "codexSeenFirstTurnContext": true
            }),
            last_scanned_at: Utc.with_ymd_and_hms(2026, 7, 20, 9, 0, 0).unwrap(),
            last_error: String::new(),
        };

        storage.upsert_scan_cache(&cache).unwrap();

        assert_eq!(storage.get_scan_cache(&path).unwrap(), Some(cache));
    }

    #[test]
    fn delete_missing_scan_cache_removes_only_unseen_rows_for_source() {
        let storage = storage();
        let keep = PathBuf::from("/tmp/amos/keep.jsonl");
        let delete = PathBuf::from("/tmp/amos/delete.jsonl");
        let other_source = PathBuf::from("/tmp/amos/other.jsonl");
        for (path, source) in [
            (keep.clone(), "codex"),
            (delete.clone(), "codex"),
            (other_source.clone(), "other"),
        ] {
            storage
                .upsert_scan_cache(&ScanFileCache {
                    path,
                    source: source.to_string(),
                    parser_version: "codex-v1".to_string(),
                    size: 1,
                    mtime_unix_ms: 1,
                    entries: vec![],
                    complete_line_end: true,
                    parser_state_json: json!({}),
                    last_scanned_at: Utc.with_ymd_and_hms(2026, 7, 20, 9, 0, 0).unwrap(),
                    last_error: String::new(),
                })
                .unwrap();
        }

        let deleted = storage
            .delete_missing_scan_cache("codex", &HashSet::from([keep.clone()]))
            .unwrap();

        assert_eq!(deleted, 1);
        assert!(storage.get_scan_cache(&keep).unwrap().is_some());
        assert!(storage.get_scan_cache(&delete).unwrap().is_none());
        assert!(storage.get_scan_cache(&other_source).unwrap().is_some());
    }

    fn stored_total_tokens(storage: &Storage) -> i64 {
        storage
            .conn
            .query_row(
                "SELECT total_tokens FROM usage_buckets WHERE source = 'codex'",
                [],
                |row| row.get(0),
            )
            .unwrap()
    }
}
