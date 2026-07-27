use std::fs;
use std::path::{Component, Path, PathBuf};

use anyhow::bail;
use chrono::{DateTime, Utc};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use walkdir::WalkDir;

use crate::collector::{
    metadata_mtime_unix_ms, read_complete_jsonl, ParseFileInput, ParseFileOutput, ParserWarning,
    SourceFile, UsageCollector,
};
use crate::domain::{TokenBreakdown, TokenEntry};

const SOURCE: &str = "kimi-code";
const DEFAULT_MODEL: &str = "kimi-code";

pub struct KimiCollector;

impl KimiCollector {
    pub fn new() -> Self {
        Self
    }
}

impl Default for KimiCollector {
    fn default() -> Self {
        Self::new()
    }
}

impl UsageCollector for KimiCollector {
    fn source_id(&self) -> &'static str {
        SOURCE
    }

    fn parser_version(&self) -> &'static str {
        "kimi-v1"
    }

    fn default_roots(&self) -> Vec<PathBuf> {
        if let Some(raw) = std::env::var_os("KIMI_SHARE_DIR") {
            let roots = std::env::split_paths(&raw)
                .filter(|path| !path.as_os_str().is_empty())
                .collect::<Vec<_>>();
            if !roots.is_empty() {
                return roots;
            }
        }
        dirs::home_dir()
            .map(|home| vec![home.join(".kimi-code"), home.join(".kimi")])
            .unwrap_or_default()
    }

    fn discover_files(&self, roots: &[PathBuf]) -> anyhow::Result<Vec<SourceFile>> {
        let mut files = Vec::new();
        for root in roots {
            let sessions = root.join("sessions");
            if !sessions.is_dir() {
                continue;
            }
            for entry in WalkDir::new(&sessions)
                .follow_links(false)
                .into_iter()
                .filter_map(Result::ok)
                .filter(|entry| entry.file_type().is_file())
            {
                if !is_kimi_wire_path(entry.path(), &sessions) {
                    continue;
                }
                files.push(kimi_source_file(entry.path().to_path_buf(), root)?);
            }
        }
        files.sort_by(|left, right| left.path.cmp(&right.path));
        Ok(files)
    }

    fn parse_file(&self, input: ParseFileInput) -> anyhow::Result<ParseFileOutput> {
        if input.compressed || input.offset > 0 {
            bail!("Kimi wire logs require a full uncompressed scan");
        }
        parse_kimi_file(&input.path)
    }
}

fn kimi_source_file(path: PathBuf, share_root: &Path) -> anyhow::Result<SourceFile> {
    let mut size = 0_u64;
    let mut mtime_unix_ms = 0_i64;
    for candidate in [
        path.as_path(),
        &share_root.join("session_index.jsonl"),
        &share_root.join("kimi.json"),
    ] {
        let Ok(metadata) = fs::metadata(candidate) else {
            continue;
        };
        size = size.saturating_add(metadata.len());
        mtime_unix_ms = mtime_unix_ms.max(metadata_mtime_unix_ms(&metadata));
    }
    Ok(SourceFile {
        source: SOURCE.to_string(),
        path,
        size,
        mtime_unix_ms,
        compressed: false,
        supports_append: false,
    })
}

fn is_kimi_wire_path(path: &Path, sessions: &Path) -> bool {
    if path.file_name().and_then(|name| name.to_str()) != Some("wire.jsonl") {
        return false;
    }
    let Ok(relative) = path.strip_prefix(sessions) else {
        return false;
    };
    let parts = relative
        .components()
        .filter_map(|component| match component {
            Component::Normal(part) => part.to_str(),
            _ => None,
        })
        .collect::<Vec<_>>();
    matches!(
        parts.as_slice(),
        [_, _, "wire.jsonl"] | [_, _, "agents", _, "wire.jsonl"]
    )
}

fn parse_kimi_file(path: &Path) -> anyhow::Result<ParseFileOutput> {
    let (bytes, next_offset, complete_line_end) = read_complete_jsonl(path)?;
    let mut warnings = Vec::new();
    let records = parse_records(&bytes, &mut warnings);
    let has_usage_record = records
        .iter()
        .any(|(_, record)| record.get("type").and_then(Value::as_str) == Some("usage.record"));
    let project = kimi_project(path);
    let mut model = DEFAULT_MODEL.to_string();
    let mut entries = Vec::new();

    for (_, record) in records {
        let timestamp = kimi_timestamp(&record, path);
        match record.get("type").and_then(Value::as_str) {
            Some("usage.record") => {
                if let Some(next_model) = nonempty_string(record.get("model")) {
                    model = next_model.to_string();
                }
                if let Some(usage) = record.get("usage").and_then(Value::as_object) {
                    if let Some(entry) =
                        kimi_camel_entry(usage, &model, &project, timestamp, path, "usage.record")
                    {
                        entries.push(entry);
                    }
                }
                continue;
            }
            Some("context.append_loop_event") if !has_usage_record => {
                let Some(event) = record.get("event").and_then(Value::as_object) else {
                    continue;
                };
                if event.get("type").and_then(Value::as_str) != Some("step.end") {
                    continue;
                }
                if let Some(usage) = event.get("usage").and_then(Value::as_object) {
                    if let Some(entry) =
                        kimi_camel_entry(usage, &model, &project, timestamp, path, "step.end")
                    {
                        entries.push(entry);
                    }
                }
                continue;
            }
            _ => {}
        }

        let Some(message) = record.get("message").and_then(Value::as_object) else {
            continue;
        };
        if message.get("type").and_then(Value::as_str) != Some("StatusUpdate") {
            continue;
        }
        let Some(payload) = message.get("payload").and_then(Value::as_object) else {
            continue;
        };
        if let Some(next_model) = string_from_keys(payload, &["model", "model_name", "modelName"]) {
            model = next_model.to_string();
        }
        if let Some(entry) = kimi_snake_entry(payload, &model, &project, timestamp, path) {
            entries.push(entry);
        }
    }

    Ok(ParseFileOutput {
        entries,
        next_offset,
        parser_state: json!({ "mode": "full" }),
        complete_line_end,
        warnings,
    })
}

fn kimi_camel_entry(
    usage: &Map<String, Value>,
    model: &str,
    project: &str,
    timestamp: DateTime<Utc>,
    path: &Path,
    kind: &str,
) -> Option<TokenEntry> {
    let tokens = TokenBreakdown {
        input_tokens: json_i64(usage, "inputOther").max(0),
        output_tokens: json_i64(usage, "output").max(0),
        cached_input_tokens: json_i64(usage, "inputCacheRead").max(0),
        cache_creation_input_tokens: json_i64(usage, "inputCacheCreation").max(0),
        reasoning_output_tokens: 0,
    };
    token_entry(model, project, timestamp, path, kind, None, tokens)
}

fn kimi_snake_entry(
    payload: &Map<String, Value>,
    model: &str,
    project: &str,
    timestamp: DateTime<Utc>,
    path: &Path,
) -> Option<TokenEntry> {
    let usage = payload.get("token_usage").and_then(Value::as_object)?;
    let tokens = TokenBreakdown {
        input_tokens: json_i64(usage, "input_other").max(0),
        output_tokens: json_i64(usage, "output").max(0),
        cached_input_tokens: json_i64(usage, "input_cache_read").max(0),
        cache_creation_input_tokens: json_i64(usage, "input_cache_creation").max(0),
        reasoning_output_tokens: 0,
    };
    let message_id = string_from_keys(payload, &["message_id", "messageId"]);
    token_entry(
        model,
        project,
        timestamp,
        path,
        "StatusUpdate",
        message_id,
        tokens,
    )
}

fn token_entry(
    model: &str,
    project: &str,
    timestamp: DateTime<Utc>,
    path: &Path,
    kind: &str,
    stable_id: Option<&str>,
    tokens: TokenBreakdown,
) -> Option<TokenEntry> {
    if tokens.total_tokens() <= 0 {
        return None;
    }
    let dedup_key = stable_id
        .map(|id| format!("{SOURCE}:{id}"))
        .unwrap_or_else(|| {
            let path = path.to_string_lossy();
            content_dedup_key(SOURCE, timestamp, model, tokens, &[path.as_ref(), kind])
        });
    Some(TokenEntry {
        source: SOURCE.to_string(),
        model: model.to_string(),
        project: project.to_string(),
        timestamp,
        tokens,
        dedup_key: Some(dedup_key),
    })
}

fn parse_records(bytes: &[u8], warnings: &mut Vec<ParserWarning>) -> Vec<(usize, Value)> {
    bytes
        .split(|byte| *byte == b'\n')
        .enumerate()
        .filter_map(|(index, line)| {
            let line = line.strip_suffix(b"\r").unwrap_or(line);
            if line.is_empty() {
                return None;
            }
            match serde_json::from_slice(line) {
                Ok(value) => Some((index + 1, value)),
                Err(_) => {
                    warnings.push(ParserWarning {
                        line: index + 1,
                        message: "malformed JSON".to_string(),
                    });
                    None
                }
            }
        })
        .collect()
}

fn kimi_timestamp(record: &Value, path: &Path) -> DateTime<Utc> {
    if let Some(milliseconds) = record.get("time").and_then(Value::as_i64) {
        if milliseconds > 0 {
            if let Some(timestamp) = DateTime::from_timestamp_millis(milliseconds) {
                return timestamp;
            }
        }
    }
    if let Some(seconds) = record.get("timestamp").and_then(Value::as_f64) {
        if seconds > 0.0 {
            let whole_seconds = seconds.trunc() as i64;
            let nanoseconds = ((seconds - whole_seconds as f64) * 1_000_000_000.0) as u32;
            if let Some(timestamp) = DateTime::from_timestamp(whole_seconds, nanoseconds) {
                return timestamp;
            }
        }
    }
    fs::metadata(path)
        .ok()
        .and_then(|metadata| metadata.modified().ok())
        .map(DateTime::<Utc>::from)
        .unwrap_or_else(Utc::now)
}

fn kimi_project(wire_path: &Path) -> String {
    let Some(session_dir) = kimi_session_dir(wire_path) else {
        return "unknown".to_string();
    };
    let Some(share_root) = session_dir
        .ancestors()
        .find(|path| path.file_name().and_then(|name| name.to_str()) == Some("sessions"))
        .and_then(Path::parent)
    else {
        return "unknown".to_string();
    };

    if let Some(project) = session_index_projects(share_root, &session_dir) {
        return project;
    }
    metadata_projects(share_root, &session_dir).unwrap_or_else(|| "unknown".to_string())
}

fn kimi_session_dir(wire_path: &Path) -> Option<PathBuf> {
    let parent = wire_path.parent()?;
    if parent
        .parent()
        .and_then(Path::file_name)
        .and_then(|name| name.to_str())
        == Some("agents")
    {
        return parent.parent()?.parent().map(Path::to_path_buf);
    }
    Some(parent.to_path_buf())
}

fn session_index_projects(share_root: &Path, session_dir: &Path) -> Option<String> {
    let bytes = fs::read(share_root.join("session_index.jsonl")).ok()?;
    let work_key = session_dir
        .parent()
        .and_then(Path::file_name)
        .and_then(|name| name.to_str());
    for line in bytes.split(|byte| *byte == b'\n') {
        let Ok(record) = serde_json::from_slice::<Value>(line) else {
            continue;
        };
        let Some(index_session_dir) = nonempty_string(record.get("sessionDir")) else {
            continue;
        };
        let Some(work_dir) = nonempty_string(record.get("workDir")) else {
            continue;
        };
        let index_path = Path::new(index_session_dir);
        let index_work_key = index_path
            .parent()
            .and_then(Path::file_name)
            .and_then(|name| name.to_str());
        if index_path == session_dir || index_work_key == work_key {
            return Some(project_from_path(work_dir));
        }
    }
    None
}

fn metadata_projects(share_root: &Path, session_dir: &Path) -> Option<String> {
    let metadata: Value =
        serde_json::from_slice(&fs::read(share_root.join("kimi.json")).ok()?).ok()?;
    let work_key = session_dir
        .parent()
        .and_then(Path::file_name)
        .and_then(|name| name.to_str())?;
    for work_dir in metadata.get("work_dirs")?.as_array()? {
        let Some(path) = nonempty_string(work_dir.get("path")) else {
            continue;
        };
        let digest = format!("{:x}", md5::compute(path.as_bytes()));
        let kaos = nonempty_string(work_dir.get("kaos")).unwrap_or("");
        let key = if !kaos.is_empty() && kaos != "local" {
            format!("{kaos}_{digest}")
        } else {
            digest
        };
        if key == work_key {
            return Some(project_from_path(path));
        }
    }
    None
}

fn project_from_path(path: &str) -> String {
    Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.trim().is_empty())
        .unwrap_or("unknown")
        .to_string()
}

fn string_from_keys<'a>(object: &'a Map<String, Value>, keys: &[&str]) -> Option<&'a str> {
    keys.iter()
        .find_map(|key| nonempty_string(object.get(*key)))
}

fn nonempty_string(value: Option<&Value>) -> Option<&str> {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

fn json_i64(object: &Map<String, Value>, key: &str) -> i64 {
    object
        .get(key)
        .and_then(|value| value.as_i64().or_else(|| value.as_u64().map(|n| n as i64)))
        .unwrap_or(0)
}

fn content_dedup_key(
    source: &str,
    timestamp: DateTime<Utc>,
    model: &str,
    tokens: TokenBreakdown,
    extras: &[&str],
) -> String {
    let mut input = format!(
        "{source}|{}|{model}|{}|{}|{}|{}",
        timestamp.timestamp_nanos_opt().unwrap_or(0),
        tokens.input_tokens,
        tokens.output_tokens,
        tokens.cached_input_tokens,
        tokens.reasoning_output_tokens
    );
    for extra in extras {
        input.push('|');
        input.push_str(extra);
    }
    input.push('|');
    input.push_str(&tokens.cache_creation_input_tokens.to_string());
    let digest = Sha256::digest(input.as_bytes());
    format!("{source}:{}", hex::encode(&digest[..16]))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::tempdir;

    use super::*;

    fn parse(path: &Path) -> ParseFileOutput {
        KimiCollector
            .parse_file(ParseFileInput {
                path: path.to_path_buf(),
                offset: 0,
                parser_state: json!({}),
                compressed: false,
            })
            .unwrap()
    }

    #[test]
    fn parses_legacy_wire_usage_and_kimi_metadata_project() {
        let temp = tempdir().unwrap();
        let project_dir = temp.path().join("work/kimi-project");
        let work_key = format!(
            "{:x}",
            md5::compute(project_dir.to_string_lossy().as_bytes())
        );
        let session = temp
            .path()
            .join("sessions")
            .join(work_key)
            .join("session-1");
        fs::create_dir_all(&session).unwrap();
        fs::write(
            temp.path().join("kimi.json"),
            format!(
                "{{\"work_dirs\":[{{\"path\":{},\"kaos\":\"local\"}}]}}",
                serde_json::to_string(&project_dir.to_string_lossy()).unwrap()
            ),
        )
        .unwrap();
        let wire = session.join("wire.jsonl");
        fs::write(
            &wire,
            "{\"type\":\"metadata\",\"protocol_version\":\"2\"}\n\
             {\"timestamp\":1760000003.250,\"message\":{\"type\":\"StatusUpdate\",\"payload\":{\"message_id\":\"msg_1\",\"token_usage\":{\"input_other\":100,\"output\":40,\"input_cache_read\":20,\"input_cache_creation\":7}}}}\n",
        )
        .unwrap();

        let output = parse(&wire);
        let entry = &output.entries[0];

        assert_eq!(entry.source, SOURCE);
        assert_eq!(entry.model, DEFAULT_MODEL);
        assert_eq!(entry.project, "kimi-project");
        assert_eq!(entry.tokens.input_tokens, 100);
        assert_eq!(entry.tokens.output_tokens, 40);
        assert_eq!(entry.tokens.cached_input_tokens, 20);
        assert_eq!(entry.tokens.cache_creation_input_tokens, 7);
        assert_eq!(entry.dedup_key.as_deref(), Some("kimi-code:msg_1"));
    }

    #[test]
    fn prefers_nested_usage_record_and_session_index_project() {
        let temp = tempdir().unwrap();
        let project_dir = temp.path().join("work/new-kimi-project");
        let session = temp
            .path()
            .join("sessions/wd_new-kimi-project_abcd/session-new");
        let agent = session.join("agents/main");
        fs::create_dir_all(&agent).unwrap();
        fs::write(
            temp.path().join("session_index.jsonl"),
            format!(
                "{{\"sessionId\":\"session-new\",\"sessionDir\":{},\"workDir\":{}}}\n",
                serde_json::to_string(&session.to_string_lossy()).unwrap(),
                serde_json::to_string(&project_dir.to_string_lossy()).unwrap()
            ),
        )
        .unwrap();
        let wire = agent.join("wire.jsonl");
        fs::write(
            &wire,
            "{\"type\":\"context.append_loop_event\",\"event\":{\"type\":\"step.end\",\"usage\":{\"inputOther\":13,\"output\":2,\"inputCacheRead\":5,\"inputCacheCreation\":1}},\"time\":1782380250248}\n\
             {\"type\":\"usage.record\",\"model\":\"kimi-code/kimi-for-coding\",\"usage\":{\"inputOther\":13,\"output\":2,\"inputCacheRead\":5,\"inputCacheCreation\":1},\"time\":1782380250249}\n",
        )
        .unwrap();

        let output = parse(&wire);

        assert_eq!(output.entries.len(), 1);
        let entry = &output.entries[0];
        assert_eq!(entry.model, "kimi-code/kimi-for-coding");
        assert_eq!(entry.project, "new-kimi-project");
        assert_eq!(entry.tokens.total_tokens(), 21);
    }

    #[test]
    fn falls_back_to_step_end_when_usage_record_is_absent() {
        let temp = tempdir().unwrap();
        let session = temp.path().join("sessions/work/session");
        fs::create_dir_all(&session).unwrap();
        let wire = session.join("wire.jsonl");
        fs::write(
            &wire,
            "{\"type\":\"context.append_loop_event\",\"event\":{\"type\":\"step.end\",\"usage\":{\"inputOther\":13,\"output\":2,\"inputCacheRead\":5,\"inputCacheCreation\":1}},\"time\":1782380250248}\n",
        )
        .unwrap();

        let output = parse(&wire);

        assert_eq!(output.entries.len(), 1);
        assert_eq!(output.entries[0].model, DEFAULT_MODEL);
        assert_eq!(output.entries[0].tokens.total_tokens(), 21);
    }

    #[test]
    fn discovers_only_supported_wire_layouts_and_disables_append() {
        let temp = tempdir().unwrap();
        let direct = temp.path().join("sessions/work/session/wire.jsonl");
        let nested = temp
            .path()
            .join("sessions/work/session/agents/main/wire.jsonl");
        let unsupported = temp.path().join("sessions/work/wire.jsonl");
        for path in [&direct, &nested, &unsupported] {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "{}\n").unwrap();
        }

        let files = KimiCollector
            .discover_files(&[temp.path().to_path_buf()])
            .unwrap();

        assert_eq!(files.len(), 2);
        assert!(files.iter().all(|file| !file.supports_append));
        assert!(files.iter().any(|file| file.path == direct));
        assert!(files.iter().any(|file| file.path == nested));
    }
}
