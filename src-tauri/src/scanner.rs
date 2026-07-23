use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::aggregator::{aggregate_entries, dedupe_token_entries_by_key};
use crate::collector::{ParseFileInput, SourceFile, UsageCollector};
use crate::domain::TokenEntry;
use crate::pricing::PricingTable;
use crate::storage::{ScanFileCache, Storage};

pub struct Scanner {
    storage: Arc<Mutex<Storage>>,
    collectors: Vec<Arc<dyn UsageCollector>>,
    pricing: PricingTable,
    state: Arc<Mutex<ScanStatus>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScanStatus {
    pub running: bool,
    pub paused: bool,
    pub last_success_at: Option<DateTime<Utc>>,
    pub last_error: String,
    pub sources: Vec<SourceScanStatus>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceScanStatus {
    pub source: String,
    pub state: String,
    pub last_error: String,
}

impl Scanner {
    pub fn new(
        storage: Arc<Mutex<Storage>>,
        collectors: Vec<Arc<dyn UsageCollector>>,
        pricing: PricingTable,
    ) -> Self {
        Self {
            storage,
            collectors,
            pricing,
            state: Arc::new(Mutex::new(ScanStatus::default())),
        }
    }

    pub fn scan_once(&self) -> anyhow::Result<ScanStatus> {
        {
            let mut state = self.state.lock().expect("scanner state lock poisoned");
            if state.paused {
                return Ok(state.clone());
            }
            state.running = true;
        }

        let mut source_statuses = Vec::new();
        let mut last_error = String::new();

        for collector in &self.collectors {
            match self.scan_collector(Arc::clone(collector)) {
                Ok(status) => {
                    if status.state == "error" && last_error.is_empty() {
                        last_error = status.last_error.clone();
                    }
                    source_statuses.push(status);
                }
                Err(err) => {
                    let message = err.to_string();
                    if last_error.is_empty() {
                        last_error = message.clone();
                    }
                    source_statuses.push(SourceScanStatus {
                        source: collector.source_id().to_string(),
                        state: "error".to_string(),
                        last_error: message,
                    });
                }
            }
        }

        let mut state = self.state.lock().expect("scanner state lock poisoned");
        state.running = false;
        state.last_success_at = Some(Utc::now());
        state.last_error = last_error;
        state.sources = source_statuses;
        Ok(state.clone())
    }

    pub fn set_paused(&self, paused: bool) {
        self.state
            .lock()
            .expect("scanner state lock poisoned")
            .paused = paused;
    }

    pub fn status(&self) -> ScanStatus {
        self.state
            .lock()
            .expect("scanner state lock poisoned")
            .clone()
    }

    fn scan_collector(
        &self,
        collector: Arc<dyn UsageCollector>,
    ) -> anyhow::Result<SourceScanStatus> {
        let source = collector.source_id().to_string();
        let parser_version = collector.parser_version().to_string();
        let files = collector.discover_files(&collector.default_roots())?;
        if files.is_empty() {
            return Ok(SourceScanStatus {
                source,
                state: "missing".to_string(),
                last_error: String::new(),
            });
        }

        let mut seen_paths = HashSet::new();
        let mut all_entries = Vec::new();
        let mut source_error = String::new();

        for file in files {
            seen_paths.insert(file.path.clone());
            if let Err(err) =
                self.scan_file(collector.as_ref(), &parser_version, file, &mut all_entries)
            {
                if source_error.is_empty() {
                    source_error = err.to_string();
                }
            }
        }

        {
            let storage = self.storage.lock().expect("storage lock poisoned");
            storage.delete_missing_scan_cache(&source, &seen_paths)?;

            let deduped = dedupe_token_entries_by_key(all_entries);
            let buckets = aggregate_entries(&deduped, &self.pricing);
            storage.upsert_buckets(&buckets)?;
        }

        Ok(SourceScanStatus {
            source,
            state: if source_error.is_empty() {
                "ok".to_string()
            } else {
                "error".to_string()
            },
            last_error: source_error,
        })
    }

    fn scan_file(
        &self,
        collector: &dyn UsageCollector,
        parser_version: &str,
        file: SourceFile,
        all_entries: &mut Vec<TokenEntry>,
    ) -> anyhow::Result<()> {
        let cached = self
            .storage
            .lock()
            .expect("storage lock poisoned")
            .get_scan_cache(&file.path)?;

        if let Some(cache) = cached.as_ref() {
            if cache.source == file.source
                && cache.parser_version == parser_version
                && cache.size == file.size
                && cache.mtime_unix_ms == file.mtime_unix_ms
            {
                all_entries.extend(cache.entries.clone());
                return Ok(());
            }
        }

        let append_cache = cached.as_ref().filter(|cache| {
            cache.source == file.source
                && cache.parser_version == parser_version
                && file.supports_append
                && !file.compressed
                && file.size > cache.size
                && cache.complete_line_end
                && parser_state_is_appendable(&cache.parser_state_json)
        });
        let offset = append_cache.map(|cache| cache.size).unwrap_or(0);
        let parser_state = append_cache
            .map(|cache| cache.parser_state_json.clone())
            .unwrap_or_else(|| json!({}));

        match collector.parse_file(ParseFileInput {
            path: file.path.clone(),
            offset,
            parser_state,
            compressed: file.compressed,
        }) {
            Ok(output) => {
                let mut entries = append_cache
                    .map(|cache| cache.entries.clone())
                    .unwrap_or_default();
                entries.extend(output.entries);

                let cache = ScanFileCache {
                    path: file.path,
                    source: file.source,
                    parser_version: parser_version.to_string(),
                    size: file.size,
                    mtime_unix_ms: file.mtime_unix_ms,
                    entries: entries.clone(),
                    complete_line_end: output.complete_line_end,
                    parser_state_json: output.parser_state,
                    last_scanned_at: Utc::now(),
                    last_error: String::new(),
                };
                self.storage
                    .lock()
                    .expect("storage lock poisoned")
                    .upsert_scan_cache(&cache)?;
                all_entries.extend(entries);
                Ok(())
            }
            Err(err) => {
                if let Some(cache) = cached.filter(|cache| cache.source == file.source) {
                    all_entries.extend(cache.entries);
                }
                Err(err)
            }
        }
    }
}

fn parser_state_is_appendable(value: &serde_json::Value) -> bool {
    match value {
        serde_json::Value::Null => false,
        serde_json::Value::Object(map) => !map.is_empty(),
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};

    use chrono::{TimeZone, Utc};
    use serde_json::json;

    use super::*;
    use crate::collector::{
        ParseFileInput, ParseFileOutput, ParserWarning, SourceFile, UsageCollector,
    };
    use crate::domain::{TokenBreakdown, TokenEntry};

    struct MockCollector {
        files: Mutex<Vec<SourceFile>>,
        outputs: Mutex<HashMap<(PathBuf, u64), ParseFileOutput>>,
        calls: Mutex<Vec<(PathBuf, u64)>>,
    }

    impl MockCollector {
        fn new(files: Vec<SourceFile>, outputs: Vec<((PathBuf, u64), ParseFileOutput)>) -> Self {
            Self {
                files: Mutex::new(files),
                outputs: Mutex::new(outputs.into_iter().collect()),
                calls: Mutex::new(Vec::new()),
            }
        }

        fn set_files(&self, files: Vec<SourceFile>) {
            *self.files.lock().unwrap() = files;
        }

        fn set_output(&self, path: PathBuf, offset: u64, output: ParseFileOutput) {
            self.outputs.lock().unwrap().insert((path, offset), output);
        }

        fn call_count(&self) -> usize {
            self.calls.lock().unwrap().len()
        }
    }

    impl UsageCollector for MockCollector {
        fn source_id(&self) -> &'static str {
            "codex"
        }

        fn parser_version(&self) -> &'static str {
            "codex-v1"
        }

        fn default_roots(&self) -> Vec<PathBuf> {
            vec![PathBuf::from("/tmp/codex-home")]
        }

        fn discover_files(&self, _roots: &[PathBuf]) -> anyhow::Result<Vec<SourceFile>> {
            Ok(self.files.lock().unwrap().clone())
        }

        fn parse_file(&self, input: ParseFileInput) -> anyhow::Result<ParseFileOutput> {
            self.calls
                .lock()
                .unwrap()
                .push((input.path.clone(), input.offset));
            self.outputs
                .lock()
                .unwrap()
                .get(&(input.path, input.offset))
                .cloned()
                .ok_or_else(|| anyhow::anyhow!("missing mock parse output"))
        }
    }

    fn source_file(path: &Path, size: u64, mtime_unix_ms: i64) -> SourceFile {
        SourceFile {
            source: "codex".to_string(),
            path: path.to_path_buf(),
            size,
            mtime_unix_ms,
            compressed: false,
            supports_append: true,
        }
    }

    fn entry(path_name: &str, input_tokens: i64) -> TokenEntry {
        TokenEntry {
            source: "codex".to_string(),
            model: "gpt-5-codex".to_string(),
            project: "amos".to_string(),
            timestamp: Utc.with_ymd_and_hms(2026, 7, 20, 8, 5, 0).unwrap(),
            tokens: TokenBreakdown {
                input_tokens,
                ..TokenBreakdown::default()
            },
            dedup_key: Some(format!("codex:{path_name}:{input_tokens}")),
        }
    }

    fn parse_output(entries: Vec<TokenEntry>) -> ParseFileOutput {
        ParseFileOutput {
            entries,
            next_offset: 0,
            parser_state: json!({
                "sessionProject": "amos",
                "turnContextModel": "gpt-5-codex",
                "codexSeenFirstTurnContext": true
            }),
            complete_line_end: true,
            warnings: Vec::<ParserWarning>::new(),
        }
    }

    fn scanner_with(mock: Arc<MockCollector>) -> (Scanner, Arc<Mutex<Storage>>) {
        let storage = Arc::new(Mutex::new(Storage::open(Path::new(":memory:")).unwrap()));
        storage.lock().unwrap().init_schema().unwrap();
        let scanner = Scanner::new(
            Arc::clone(&storage),
            vec![mock as Arc<dyn UsageCollector>],
            PricingTable::codex_defaults(),
        );
        (scanner, storage)
    }

    #[test]
    fn scan_once_writes_complete_source_buckets() {
        let a = PathBuf::from("/tmp/a.jsonl");
        let b = PathBuf::from("/tmp/b.jsonl");
        let mock = Arc::new(MockCollector::new(
            vec![source_file(&a, 10, 1), source_file(&b, 10, 1)],
            vec![
                ((a.clone(), 0), parse_output(vec![entry("a", 100)])),
                ((b.clone(), 0), parse_output(vec![entry("b", 50)])),
            ],
        ));
        let (scanner, storage) = scanner_with(mock);

        let status = scanner.scan_once().unwrap();

        assert!(!status.running);
        assert!(!status.paused);
        assert!(status.last_success_at.is_some());
        assert_eq!(status.sources[0].state, "ok");
        assert_eq!(storage.lock().unwrap().sum_total_tokens_for_test(), 150);
    }

    #[test]
    fn scan_once_combines_cache_hit_and_append_entries_before_upsert() {
        let a = PathBuf::from("/tmp/a.jsonl");
        let b = PathBuf::from("/tmp/b.jsonl");
        let mock = Arc::new(MockCollector::new(
            vec![source_file(&a, 100, 1), source_file(&b, 50, 1)],
            vec![
                ((a.clone(), 0), parse_output(vec![entry("a", 100)])),
                ((b.clone(), 0), parse_output(vec![entry("b-old", 50)])),
            ],
        ));
        let (scanner, storage) = scanner_with(Arc::clone(&mock));

        scanner.scan_once().unwrap();
        assert_eq!(storage.lock().unwrap().sum_total_tokens_for_test(), 150);

        mock.set_files(vec![source_file(&a, 100, 1), source_file(&b, 80, 2)]);
        mock.set_output(b.clone(), 50, parse_output(vec![entry("b-new", 20)]));

        scanner.scan_once().unwrap();

        assert_eq!(storage.lock().unwrap().sum_total_tokens_for_test(), 170);
    }

    #[test]
    fn paused_scan_does_not_call_collectors() {
        let mock = Arc::new(MockCollector::new(vec![], vec![]));
        let (scanner, _storage) = scanner_with(Arc::clone(&mock));

        scanner.set_paused(true);
        let status = scanner.scan_once().unwrap();

        assert!(status.paused);
        assert_eq!(mock.call_count(), 0);
    }
}
