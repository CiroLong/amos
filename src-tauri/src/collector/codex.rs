use std::fmt::Write as _;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use anyhow::{bail, Context};
use chrono::{DateTime, Utc};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use walkdir::WalkDir;

use crate::collector::{
    ParseFileInput, ParseFileOutput, ParserWarning, SourceFile, UsageCollector,
};
use crate::domain::{TokenBreakdown, TokenEntry};

pub struct CodexCollector;

impl CodexCollector {
    pub fn new() -> Self {
        Self
    }
}

impl Default for CodexCollector {
    fn default() -> Self {
        Self::new()
    }
}

impl UsageCollector for CodexCollector {
    fn source_id(&self) -> &'static str {
        "codex"
    }

    fn parser_version(&self) -> &'static str {
        "codex-v1"
    }

    fn default_roots(&self) -> Vec<PathBuf> {
        if let Some(home) = std::env::var_os("CODEX_HOME") {
            let path = PathBuf::from(home);
            if !path.as_os_str().is_empty() {
                return vec![path];
            }
        }

        dirs::home_dir()
            .map(|home| vec![home.join(".codex")])
            .unwrap_or_default()
    }

    fn discover_files(&self, roots: &[PathBuf]) -> anyhow::Result<Vec<SourceFile>> {
        let mut files = Vec::new();

        for root in roots {
            for session_dir in codex_session_dirs(root) {
                if !session_dir.exists() {
                    continue;
                }

                for entry in WalkDir::new(&session_dir)
                    .follow_links(false)
                    .into_iter()
                    .filter_map(Result::ok)
                    .filter(|entry| entry.file_type().is_file())
                {
                    let path = entry.path();
                    let Some((compressed, supports_append)) = codex_file_kind(path) else {
                        continue;
                    };
                    let metadata = entry
                        .metadata()
                        .with_context(|| format!("read metadata for {}", path.display()))?;

                    files.push(SourceFile {
                        source: self.source_id().to_string(),
                        path: path.to_path_buf(),
                        size: metadata.len(),
                        mtime_unix_ms: metadata
                            .modified()
                            .ok()
                            .and_then(|mtime| mtime.duration_since(UNIX_EPOCH).ok())
                            .map(|duration| duration.as_millis() as i64)
                            .unwrap_or(0),
                        compressed,
                        supports_append,
                    });
                }
            }
        }

        files.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(files)
    }

    fn parse_file(&self, input: ParseFileInput) -> anyhow::Result<ParseFileOutput> {
        parse_codex_file(input, self.source_id())
    }
}

pub fn codex_token_dedup_key(
    source: &str,
    model: &str,
    tokens: TokenBreakdown,
    totals: &[i64],
) -> String {
    let source = normalized_source(source);
    let mut input = format!(
        "{}-token|{}|{}|{}|{}|{}|{}",
        source,
        model,
        tokens.input_tokens,
        tokens.output_tokens,
        tokens.cached_input_tokens,
        tokens.cache_creation_input_tokens,
        tokens.reasoning_output_tokens
    );
    for total in totals {
        let _ = write!(input, "|{total}");
    }

    let digest = Sha256::digest(input.as_bytes());
    format!("{}:{}", source, hex::encode(&digest[..16]))
}

fn parse_codex_file(input: ParseFileInput, source: &str) -> anyhow::Result<ParseFileOutput> {
    if input.compressed && input.offset > 0 {
        bail!("compressed Codex transcripts do not support append offsets");
    }

    let source = normalized_source(source);
    let mut state = CodexParseState::from_json(&input.parser_state);
    let (bytes, next_offset, complete_line_end) = read_complete_jsonl_bytes(&input)?;
    let mut entries = Vec::new();
    let mut warnings = Vec::new();

    for (line_idx, line) in bytes.split(|byte| *byte == b'\n').enumerate() {
        let line_no = line_idx + 1;
        let line = trim_jsonl_line(line);
        if line.is_empty() {
            continue;
        }

        let Ok(obj) = serde_json::from_slice::<Value>(line) else {
            warnings.push(ParserWarning {
                line: line_no,
                message: "malformed JSON".to_string(),
            });
            continue;
        };
        let Some(obj_map) = obj.as_object() else {
            continue;
        };

        let msg_type = obj_map.get("type").and_then(Value::as_str).unwrap_or("");
        let payload = obj_map.get("payload").and_then(Value::as_object);

        if msg_type == "session_meta" {
            if let Some(cwd) = payload
                .and_then(|payload| payload.get("cwd"))
                .and_then(Value::as_str)
            {
                state.session_project = project_from_cwd(cwd);
            }
        }

        if msg_type == "turn_context" {
            state.codex_seen_first_turn_context = true;
            if let Some(model) = payload
                .and_then(|payload| payload.get("model"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|model| !model.is_empty())
            {
                state.turn_context_model = model.to_string();
            }
        }

        let Some(ts) = obj_map
            .get("timestamp")
            .and_then(Value::as_str)
            .and_then(parse_timestamp)
        else {
            continue;
        };

        if msg_type != "event_msg" {
            continue;
        }
        let Some(payload) = payload else {
            continue;
        };
        if payload.get("type").and_then(Value::as_str) != Some("token_count") {
            continue;
        }

        let Some(info) = payload.get("info").and_then(Value::as_object) else {
            continue;
        };
        let usage = info
            .get("last_token_usage")
            .and_then(Value::as_object)
            .or_else(|| info.get("total_token_usage").and_then(Value::as_object));
        let Some(usage) = usage else {
            continue;
        };

        let model = info
            .get("model")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|model| !model.is_empty())
            .unwrap_or(&state.turn_context_model)
            .to_string();
        let model = if model.trim().is_empty() {
            "unknown".to_string()
        } else {
            model
        };

        let tokens = normalize_usage_tokens(usage);
        let total_usage = info.get("total_token_usage").and_then(Value::as_object);
        let total_snapshot = total_usage.map(codex_totals_from_usage).unwrap_or_default();
        let totals = [
            total_snapshot.input,
            total_snapshot.output,
            total_snapshot.cached,
            total_snapshot.cache_creation,
            total_snapshot.reasoning,
            total_snapshot.total,
            json_i64_obj(usage, "total_tokens"),
        ];
        let dedup_key = codex_token_dedup_key(&source, &model, tokens, &totals);

        entries.push(TokenEntry {
            source: source.clone(),
            model,
            project: state.session_project.clone(),
            timestamp: ts,
            tokens,
            dedup_key: Some(dedup_key),
        });
    }

    if !is_unknown_model(&state.turn_context_model) {
        for entry in &mut entries {
            if is_unknown_model(&entry.model) {
                entry.model = state.turn_context_model.clone();
            }
        }
    }

    Ok(ParseFileOutput {
        entries,
        next_offset,
        parser_state: state.to_json(),
        complete_line_end,
        warnings,
    })
}

fn codex_session_dirs(root: &Path) -> [PathBuf; 2] {
    [root.join("sessions"), root.join("archived_sessions")]
}

fn codex_file_kind(path: &Path) -> Option<(bool, bool)> {
    let file_name = path.file_name()?.to_str()?.to_lowercase();
    if file_name.ends_with(".jsonl.zst") {
        Some((true, false))
    } else if file_name.ends_with(".jsonl") {
        Some((false, true))
    } else {
        None
    }
}

fn read_complete_jsonl_bytes(input: &ParseFileInput) -> anyhow::Result<(Vec<u8>, u64, bool)> {
    if input.compressed {
        let file = File::open(&input.path)
            .with_context(|| format!("open compressed transcript {}", input.path.display()))?;
        let bytes = zstd::stream::decode_all(file)
            .with_context(|| format!("decode zstd transcript {}", input.path.display()))?;
        let next_offset = std::fs::metadata(&input.path)
            .with_context(|| format!("read metadata for {}", input.path.display()))?
            .len();
        return Ok((bytes, next_offset, true));
    }

    let mut file = File::open(&input.path)
        .with_context(|| format!("open transcript {}", input.path.display()))?;
    file.seek(SeekFrom::Start(input.offset))
        .with_context(|| format!("seek transcript {}", input.path.display()))?;

    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)
        .with_context(|| format!("read transcript {}", input.path.display()))?;

    if bytes.is_empty() {
        return Ok((bytes, input.offset, true));
    }
    if bytes.ends_with(b"\n") {
        return Ok((bytes.clone(), input.offset + bytes.len() as u64, true));
    }

    let complete_len = bytes
        .iter()
        .rposition(|byte| *byte == b'\n')
        .map(|idx| idx + 1)
        .unwrap_or(0);
    let complete = bytes[..complete_len].to_vec();
    Ok((complete, input.offset + complete_len as u64, false))
}

fn trim_jsonl_line(line: &[u8]) -> &[u8] {
    line.strip_suffix(b"\r").unwrap_or(line)
}

fn parse_timestamp(raw: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(raw)
        .ok()
        .map(|ts| ts.with_timezone(&Utc))
}

fn project_from_cwd(cwd: &str) -> String {
    Path::new(cwd)
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.trim().is_empty())
        .unwrap_or("unknown")
        .to_string()
}

fn normalize_usage_tokens(usage: &serde_json::Map<String, Value>) -> TokenBreakdown {
    let input_raw = json_i64_obj(usage, "input_tokens");
    let output_raw = json_i64_obj(usage, "output_tokens");
    let cached_raw =
        json_i64_obj(usage, "cached_input_tokens") + json_i64_obj(usage, "cache_read_input_tokens");
    let cache_creation_raw = json_i64_obj(usage, "cache_creation_input_tokens");
    let reasoning_raw = json_i64_obj(usage, "reasoning_output_tokens");

    let cached_input = cached_raw.min(input_raw).max(0);
    let cache_creation_input = cache_creation_raw.min(input_raw - cached_input).max(0);
    let reasoning_output = reasoning_raw.min(output_raw).max(0);
    let input_tokens = (input_raw - cached_input - cache_creation_input).max(0);
    let output_tokens = (output_raw - reasoning_output).max(0);

    TokenBreakdown {
        input_tokens,
        output_tokens,
        cached_input_tokens: cached_input,
        cache_creation_input_tokens: cache_creation_input,
        reasoning_output_tokens: reasoning_output,
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct CodexUsageTotals {
    input: i64,
    output: i64,
    cached: i64,
    cache_creation: i64,
    reasoning: i64,
    total: i64,
}

fn codex_totals_from_usage(usage: &serde_json::Map<String, Value>) -> CodexUsageTotals {
    CodexUsageTotals {
        input: json_i64_obj(usage, "input_tokens"),
        output: json_i64_obj(usage, "output_tokens"),
        cached: json_i64_obj(usage, "cached_input_tokens")
            + json_i64_obj(usage, "cache_read_input_tokens"),
        cache_creation: json_i64_obj(usage, "cache_creation_input_tokens"),
        reasoning: json_i64_obj(usage, "reasoning_output_tokens"),
        total: json_i64_obj(usage, "total_tokens"),
    }
}

fn json_i64_obj(map: &serde_json::Map<String, Value>, key: &str) -> i64 {
    map.get(key).map(json_i64).unwrap_or(0)
}

fn json_i64(value: &Value) -> i64 {
    value
        .as_i64()
        .or_else(|| value.as_u64().and_then(|value| i64::try_from(value).ok()))
        .or_else(|| value.as_f64().map(|value| value as i64))
        .unwrap_or(0)
}

fn normalized_source(source: &str) -> String {
    let source = source.trim();
    if source.is_empty() {
        "codex".to_string()
    } else {
        source.to_string()
    }
}

fn is_unknown_model(model: &str) -> bool {
    let model = model.trim();
    model.is_empty() || model.eq_ignore_ascii_case("unknown")
}

#[derive(Debug, Clone)]
struct CodexParseState {
    session_project: String,
    turn_context_model: String,
    codex_seen_first_turn_context: bool,
}

impl Default for CodexParseState {
    fn default() -> Self {
        Self {
            session_project: "unknown".to_string(),
            turn_context_model: "unknown".to_string(),
            codex_seen_first_turn_context: false,
        }
    }
}

impl CodexParseState {
    fn from_json(value: &Value) -> Self {
        let mut state = Self::default();
        if let Some(project) = value
            .get("sessionProject")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|project| !project.is_empty())
        {
            state.session_project = project.to_string();
        }
        if let Some(model) = value
            .get("turnContextModel")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|model| !model.is_empty())
        {
            state.turn_context_model = model.to_string();
        }
        state.codex_seen_first_turn_context = value
            .get("codexSeenFirstTurnContext")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        state
    }

    fn to_json(&self) -> Value {
        json!({
            "sessionProject": self.session_project,
            "turnContextModel": self.turn_context_model,
            "codexSeenFirstTurnContext": self.codex_seen_first_turn_context,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::Cursor;

    use serde_json::Value;
    use tempfile::tempdir;
    use zstd::stream::encode_all;

    use super::*;

    fn parse_text(text: &str) -> ParseFileOutput {
        let dir = tempdir().unwrap();
        let path = dir.path().join("session.jsonl");
        fs::write(&path, text).unwrap();

        CodexCollector::new()
            .parse_file(ParseFileInput {
                path,
                offset: 0,
                parser_state: json!({}),
                compressed: false,
            })
            .unwrap()
    }

    #[test]
    fn parses_token_count_with_reference_token_split_and_dedup_key() {
        let output = parse_text(
            r#"{"type":"session_meta","timestamp":"2026-07-20T08:00:00Z","payload":{"id":"rollout-1","cwd":"/Users/me/project-amos"}}
{"type":"turn_context","timestamp":"2026-07-20T08:00:01Z","payload":{"model":"gpt-5-codex-2026-07"}}
{"type":"event_msg","timestamp":"2026-07-20T08:00:03Z","payload":{"type":"token_count","info":{"model":"gpt-5-codex-2026-07","last_token_usage":{"input_tokens":1000,"output_tokens":200,"cached_input_tokens":300,"cache_creation_input_tokens":100,"reasoning_output_tokens":50,"total_tokens":1200},"total_token_usage":{"input_tokens":2000,"output_tokens":400,"cached_input_tokens":600,"cache_creation_input_tokens":200,"reasoning_output_tokens":100,"total_tokens":2400}}}}
"#,
        );

        assert_eq!(output.entries.len(), 1);
        let entry = &output.entries[0];
        assert_eq!(entry.source, "codex");
        assert_eq!(entry.model, "gpt-5-codex-2026-07");
        assert_eq!(entry.project, "project-amos");
        assert_eq!(entry.tokens.input_tokens, 600);
        assert_eq!(entry.tokens.output_tokens, 150);
        assert_eq!(entry.tokens.cached_input_tokens, 300);
        assert_eq!(entry.tokens.cache_creation_input_tokens, 100);
        assert_eq!(entry.tokens.reasoning_output_tokens, 50);
        assert_eq!(
            entry.dedup_key.as_deref(),
            Some("codex:ebaecb7353599d1c816fa33788c32edb")
        );
        assert!(output.next_offset > 0);
        assert!(output.complete_line_end);
    }

    #[test]
    fn dedup_key_is_stable_for_same_payload() {
        let tokens = TokenBreakdown {
            input_tokens: 600,
            output_tokens: 150,
            cached_input_tokens: 300,
            cache_creation_input_tokens: 100,
            reasoning_output_tokens: 50,
        };
        let totals = [2000, 400, 600, 200, 100, 2400, 1200];

        assert_eq!(
            codex_token_dedup_key("codex", "gpt-5-codex-2026-07", tokens, &totals),
            codex_token_dedup_key("codex", "gpt-5-codex-2026-07", tokens, &totals)
        );
    }

    #[test]
    fn backfills_unknown_model_when_turn_context_appears_later() {
        let output = parse_text(
            r#"{"type":"session_meta","timestamp":"2026-07-20T08:00:00Z","payload":{"cwd":"/tmp/amos"}}
{"type":"event_msg","timestamp":"2026-07-20T08:00:02Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":10,"output_tokens":5,"total_tokens":15},"total_token_usage":{"input_tokens":10,"output_tokens":5,"total_tokens":15}}}}
{"type":"turn_context","timestamp":"2026-07-20T08:00:03Z","payload":{"model":"gpt-5-codex"}}
"#,
        );

        assert_eq!(output.entries.len(), 1);
        assert_eq!(output.entries[0].model, "gpt-5-codex");
    }

    #[test]
    fn parses_zstd_archived_jsonl_only_from_start() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("archive.jsonl.zst");
        let text = r#"{"type":"session_meta","timestamp":"2026-07-20T08:00:00Z","payload":{"cwd":"/tmp/amos"}}
{"type":"turn_context","timestamp":"2026-07-20T08:00:01Z","payload":{"model":"gpt-5-codex"}}
{"type":"event_msg","timestamp":"2026-07-20T08:00:02Z","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":10,"output_tokens":5,"total_tokens":15},"total_token_usage":{"input_tokens":10,"output_tokens":5,"total_tokens":15}}}}
"#;
        let compressed = encode_all(Cursor::new(text.as_bytes()), 0).unwrap();
        fs::write(&path, compressed).unwrap();

        let output = CodexCollector::new()
            .parse_file(ParseFileInput {
                path: path.clone(),
                offset: 0,
                parser_state: json!({}),
                compressed: true,
            })
            .unwrap();

        assert_eq!(output.entries.len(), 1);
        assert!(CodexCollector::new()
            .parse_file(ParseFileInput {
                path,
                offset: 1,
                parser_state: json!({}),
                compressed: true,
            })
            .is_err());
    }

    #[test]
    fn discovers_jsonl_and_zstd_files_under_codex_session_dirs() {
        let dir = tempdir().unwrap();
        let sessions = dir.path().join("sessions");
        let archived = dir.path().join("archived_sessions");
        fs::create_dir_all(&sessions).unwrap();
        fs::create_dir_all(&archived).unwrap();
        fs::write(sessions.join("live.jsonl"), "").unwrap();
        fs::write(archived.join("old.jsonl.zst"), "").unwrap();
        fs::write(dir.path().join("ignored.jsonl"), "").unwrap();

        let files = CodexCollector::new()
            .discover_files(&[dir.path().to_path_buf()])
            .unwrap();

        assert_eq!(files.len(), 2);
        assert!(files
            .iter()
            .any(|file| file.supports_append && !file.compressed));
        assert!(files
            .iter()
            .any(|file| !file.supports_append && file.compressed));
    }

    #[test]
    fn records_warning_for_malformed_json_lines() {
        let output = parse_text(
            r#"not json
{"type":"session_meta","timestamp":"2026-07-20T08:00:00Z","payload":{"cwd":"/tmp/amos"}}
"#,
        );

        assert_eq!(output.entries.len(), 0);
        assert_eq!(output.warnings.len(), 1);
        assert_eq!(output.warnings[0].line, 1);
    }

    #[test]
    fn parser_state_round_trips_project_and_model_for_append_parses() {
        let output = parse_text(
            r#"{"type":"session_meta","timestamp":"2026-07-20T08:00:00Z","payload":{"cwd":"/tmp/amos"}}
{"type":"turn_context","timestamp":"2026-07-20T08:00:01Z","payload":{"model":"gpt-5-codex"}}
"#,
        );

        assert_eq!(
            output.parser_state["sessionProject"],
            Value::String("amos".to_string())
        );
        assert_eq!(
            output.parser_state["turnContextModel"],
            Value::String("gpt-5-codex".to_string())
        );
        assert_eq!(
            output.parser_state["codexSeenFirstTurnContext"],
            Value::Bool(true)
        );
    }
}
