use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::bail;
use chrono::{DateTime, Utc};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use walkdir::WalkDir;

use crate::collector::{
    read_complete_jsonl, source_file, ParseFileInput, ParseFileOutput, ParserWarning, SourceFile,
    UsageCollector,
};
use crate::domain::{TokenBreakdown, TokenEntry};

const SOURCE: &str = "claude-code";

pub struct ClaudeCollector;

impl ClaudeCollector {
    pub fn new() -> Self {
        Self
    }
}

impl Default for ClaudeCollector {
    fn default() -> Self {
        Self::new()
    }
}

impl UsageCollector for ClaudeCollector {
    fn source_id(&self) -> &'static str {
        SOURCE
    }

    fn parser_version(&self) -> &'static str {
        "claude-v1"
    }

    fn default_roots(&self) -> Vec<PathBuf> {
        if let Some(root) = std::env::var_os("CLAUDE_CONFIG_DIR") {
            let root = PathBuf::from(root);
            if !root.as_os_str().is_empty() {
                return vec![root];
            }
        }

        let Some(home) = dirs::home_dir() else {
            return Vec::new();
        };
        let default_root = home.join(".claude");
        let mut roots = Vec::new();
        if claude_root_has_content(&default_root) {
            roots.push(default_root.clone());
        }
        let cac_root = home.join(".cac").join("envs");
        if let Ok(entries) = std::fs::read_dir(cac_root) {
            let mut cac_roots = entries
                .filter_map(Result::ok)
                .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
                .map(|entry| entry.path().join(".claude"))
                .filter(|path| path.is_dir())
                .collect::<Vec<_>>();
            cac_roots.sort();
            roots.extend(cac_roots);
        }
        if !roots.contains(&default_root) {
            roots.push(default_root);
        }
        roots
    }

    fn discover_files(&self, roots: &[PathBuf]) -> anyhow::Result<Vec<SourceFile>> {
        let mut files = Vec::new();
        for root in roots {
            let projects = root.join("projects");
            if !projects.is_dir() {
                continue;
            }
            for entry in WalkDir::new(&projects)
                .follow_links(false)
                .into_iter()
                .filter_map(Result::ok)
                .filter(|entry| entry.file_type().is_file())
            {
                if !entry
                    .path()
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("jsonl"))
                {
                    continue;
                }
                if is_subagent_directory(entry.path())
                    && !entry
                        .file_name()
                        .to_str()
                        .is_some_and(|name| name.starts_with("agent-"))
                {
                    continue;
                }
                files.push(source_file(
                    self.source_id(),
                    entry.path().to_path_buf(),
                    false,
                )?);
            }
        }
        files.sort_by(|left, right| left.path.cmp(&right.path));
        Ok(files)
    }

    fn parse_file(&self, input: ParseFileInput) -> anyhow::Result<ParseFileOutput> {
        if input.compressed || input.offset > 0 {
            bail!("Claude transcripts require a full uncompressed scan");
        }
        parse_claude_file(&input.path)
    }
}

fn claude_root_has_content(root: &Path) -> bool {
    [
        "settings.json",
        "projects",
        "statusline-snapshot.json",
        "kaboo-statusline.json",
        "anthropic-statusline.json",
    ]
    .iter()
    .any(|name| root.join(name).exists())
}

#[derive(Default)]
struct TurnCharacters {
    thinking: usize,
    other: usize,
    seen: HashSet<[u8; 32]>,
}

impl TurnCharacters {
    fn add(&mut self, kind: &str, payload: &str, thinking: bool) {
        if payload.is_empty() {
            return;
        }
        let digest: [u8; 32] = Sha256::digest(format!("{kind}\0{payload}")).into();
        if !self.seen.insert(digest) {
            return;
        }
        if thinking {
            self.thinking += payload.len();
        } else {
            self.other += payload.len();
        }
    }
}

fn parse_claude_file(path: &Path) -> anyhow::Result<ParseFileOutput> {
    let (bytes, next_offset, complete_line_end) = read_complete_jsonl(path)?;
    let project_fallback = claude_project_from_path(path);
    let mut warnings = Vec::new();
    let records = parse_records(&bytes, &mut warnings);
    let turn_characters = aggregate_turn_characters(&records);
    let mut entries = Vec::new();

    for (_, obj) in records {
        if obj.get("type").and_then(Value::as_str) != Some("assistant") {
            continue;
        }
        let Some(timestamp) = obj
            .get("timestamp")
            .and_then(Value::as_str)
            .and_then(parse_timestamp)
        else {
            continue;
        };
        let Some(message) = obj.get("message").and_then(Value::as_object) else {
            continue;
        };
        let Some(usage) = message.get("usage").and_then(Value::as_object) else {
            continue;
        };

        let model = nonempty_string(message.get("model")).unwrap_or("unknown");
        let stable_id = nonempty_string(message.get("id"))
            .or_else(|| nonempty_string(obj.get("uuid")))
            .unwrap_or("");
        let project = nonempty_string(obj.get("cwd"))
            .map(project_from_cwd)
            .unwrap_or_else(|| project_fallback.clone());

        let mut tokens = TokenBreakdown {
            input_tokens: json_i64(usage, "input_tokens").max(0),
            output_tokens: json_i64(usage, "output_tokens").max(0),
            cached_input_tokens: json_i64(usage, "cache_read_input_tokens").max(0),
            cache_creation_input_tokens: json_i64(usage, "cache_creation_input_tokens").max(0),
            reasoning_output_tokens: json_i64(usage, "reasoning_output_tokens").max(0),
        };

        if !is_subagent_directory(path)
            && tokens.reasoning_output_tokens == 0
            && tokens.output_tokens > 0
            && is_anthropic_model(model)
        {
            if let Some(characters) = turn_characters.get(stable_id) {
                let reasoning = split_output_tokens(
                    characters.thinking,
                    characters.other,
                    tokens.output_tokens,
                );
                tokens.reasoning_output_tokens = reasoning;
                tokens.output_tokens -= reasoning;
            }
        }

        let dedup_key = if stable_id.is_empty() {
            content_dedup_key(SOURCE, timestamp, model, tokens, &[])
        } else {
            format!("{SOURCE}:{stable_id}")
        };
        entries.push(TokenEntry {
            source: SOURCE.to_string(),
            model: model.to_string(),
            project,
            timestamp,
            tokens,
            dedup_key: Some(dedup_key),
        });
    }

    Ok(ParseFileOutput {
        entries,
        next_offset,
        parser_state: json!({ "mode": "full" }),
        complete_line_end,
        warnings,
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

fn aggregate_turn_characters(records: &[(usize, Value)]) -> HashMap<String, TurnCharacters> {
    let mut turns = HashMap::new();
    for (_, obj) in records {
        if obj.get("type").and_then(Value::as_str) != Some("assistant") {
            continue;
        }
        let Some(message) = obj.get("message").and_then(Value::as_object) else {
            continue;
        };
        let Some(stable_id) =
            nonempty_string(message.get("id")).or_else(|| nonempty_string(obj.get("uuid")))
        else {
            continue;
        };
        let Some(content) = message.get("content").and_then(Value::as_array) else {
            continue;
        };
        let turn = turns
            .entry(stable_id.to_string())
            .or_insert_with(TurnCharacters::default);
        for block in content {
            let Some(block) = block.as_object() else {
                continue;
            };
            match block.get("type").and_then(Value::as_str) {
                Some("thinking") => turn.add(
                    "t",
                    nonempty_string(block.get("thinking")).unwrap_or(""),
                    true,
                ),
                Some("text") => {
                    turn.add("x", nonempty_string(block.get("text")).unwrap_or(""), false)
                }
                Some("tool_use") => {
                    let name = nonempty_string(block.get("name")).unwrap_or("");
                    let input = block
                        .get("input")
                        .and_then(|value| serde_json::to_string(value).ok())
                        .unwrap_or_default();
                    turn.add("u", &format!("{name}\0{input}"), false);
                }
                _ => {}
            }
        }
    }
    turns
}

fn split_output_tokens(thinking: usize, other: usize, output: i64) -> i64 {
    if thinking == 0 || output <= 0 {
        return 0;
    }
    let denominator = (thinking + other) as i64;
    ((output * thinking as i64 + denominator / 2) / denominator).min(output)
}

fn is_anthropic_model(model: &str) -> bool {
    let model = model.to_lowercase();
    ["claude", "sonnet", "haiku", "opus"]
        .iter()
        .any(|needle| model.contains(needle))
}

fn parse_timestamp(raw: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(raw)
        .ok()
        .map(|timestamp| timestamp.with_timezone(&Utc))
}

fn json_i64(object: &Map<String, Value>, key: &str) -> i64 {
    object
        .get(key)
        .and_then(|value| value.as_i64().or_else(|| value.as_u64().map(|n| n as i64)))
        .unwrap_or(0)
}

fn nonempty_string(value: Option<&Value>) -> Option<&str> {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

fn claude_project_from_path(path: &Path) -> String {
    let mut components = path.components();
    while let Some(component) = components.next() {
        if component.as_os_str() != "projects" {
            continue;
        }
        return components
            .next()
            .and_then(|component| component.as_os_str().to_str())
            .and_then(|encoded| encoded.split('-').rfind(|segment| !segment.is_empty()))
            .unwrap_or("unknown")
            .to_string();
    }
    "unknown".to_string()
}

fn is_subagent_directory(path: &Path) -> bool {
    path.parent()
        .and_then(Path::file_name)
        .and_then(|name| name.to_str())
        == Some("subagents")
}

fn project_from_cwd(cwd: &str) -> String {
    Path::new(cwd)
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.trim().is_empty())
        .unwrap_or("unknown")
        .to_string()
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
        ClaudeCollector
            .parse_file(ParseFileInput {
                path: path.to_path_buf(),
                offset: 0,
                parser_state: json!({}),
                compressed: false,
            })
            .unwrap()
    }

    #[test]
    fn discovers_main_and_subagent_transcripts() {
        let temp = tempdir().unwrap();
        let main = temp.path().join("projects/-tmp-amos/session.jsonl");
        let subagent = temp
            .path()
            .join("projects/-tmp-amos/session/subagents/agent-a.jsonl");
        let subagent_metadata = temp
            .path()
            .join("projects/-tmp-amos/session/subagents/summary.jsonl");
        fs::create_dir_all(main.parent().unwrap()).unwrap();
        fs::create_dir_all(subagent.parent().unwrap()).unwrap();
        fs::write(&main, "{}\n").unwrap();
        fs::write(&subagent, "{}\n").unwrap();
        fs::write(&subagent_metadata, "{}\n").unwrap();
        fs::write(main.with_extension("txt"), "{}\n").unwrap();

        let files = ClaudeCollector
            .discover_files(&[temp.path().to_path_buf()])
            .unwrap();

        assert_eq!(files.len(), 2);
        assert!(files.iter().all(|file| !file.supports_append));
        assert!(files.iter().any(|file| file.path == main));
        assert!(files.iter().any(|file| file.path == subagent));
    }

    #[test]
    fn parses_usage_and_carves_anthropic_thinking_like_kaboo() {
        let temp = tempdir().unwrap();
        let path = temp.path().join("projects/-tmp-amos/session.jsonl");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let thinking = "x".repeat(300);
        let text = "y".repeat(100);
        fs::write(
            &path,
            format!(
                "{{\"timestamp\":\"2026-06-05T10:00:30.000Z\",\"type\":\"assistant\",\"uuid\":\"u1\",\"message\":{{\"id\":\"msg_T\",\"model\":\"claude-opus-4-8\",\"usage\":{{\"input_tokens\":100,\"output_tokens\":1000,\"cache_read_input_tokens\":50,\"cache_creation_input_tokens\":10}},\"content\":[{{\"type\":\"thinking\",\"thinking\":\"{thinking}\"}}]}}}}\n\
                 {{\"timestamp\":\"2026-06-05T10:00:30.100Z\",\"type\":\"assistant\",\"uuid\":\"u2\",\"message\":{{\"id\":\"msg_T\",\"model\":\"claude-opus-4-8\",\"usage\":{{\"input_tokens\":100,\"output_tokens\":1000,\"cache_read_input_tokens\":50,\"cache_creation_input_tokens\":10}},\"content\":[{{\"type\":\"text\",\"text\":\"{text}\"}}]}}}}\n"
            ),
        )
        .unwrap();

        let output = parse(&path);

        assert_eq!(output.entries.len(), 2);
        for entry in output.entries {
            assert_eq!(entry.source, SOURCE);
            assert_eq!(entry.project, "amos");
            assert_eq!(entry.dedup_key.as_deref(), Some("claude-code:msg_T"));
            assert_eq!(entry.tokens.input_tokens, 100);
            assert_eq!(entry.tokens.output_tokens, 250);
            assert_eq!(entry.tokens.cached_input_tokens, 50);
            assert_eq!(entry.tokens.cache_creation_input_tokens, 10);
            assert_eq!(entry.tokens.reasoning_output_tokens, 750);
            assert_eq!(entry.tokens.total_tokens(), 1_160);
        }
    }

    #[test]
    fn respects_native_reasoning_and_cwd_project() {
        let temp = tempdir().unwrap();
        let path = temp.path().join("projects/-tmp-fallback/session.jsonl");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            &path,
            "{\"timestamp\":\"2026-06-05T11:00:00Z\",\"type\":\"assistant\",\"cwd\":\"/work/real-project\",\"uuid\":\"u1\",\"message\":{\"model\":\"claude-sonnet-4-6\",\"usage\":{\"input_tokens\":10,\"output_tokens\":20,\"reasoning_output_tokens\":5}}}\n",
        )
        .unwrap();

        let output = parse(&path);
        let entry = &output.entries[0];

        assert_eq!(entry.project, "real-project");
        assert_eq!(entry.tokens.output_tokens, 20);
        assert_eq!(entry.tokens.reasoning_output_tokens, 5);
        assert!(entry
            .dedup_key
            .as_deref()
            .is_some_and(|key| key.starts_with("claude-code:")));
    }

    #[test]
    fn leaves_non_anthropic_thinking_in_output() {
        let temp = tempdir().unwrap();
        let path = temp.path().join("projects/-tmp-amos/session.jsonl");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            &path,
            "{\"timestamp\":\"2026-06-05T12:00:00Z\",\"type\":\"assistant\",\"uuid\":\"u1\",\"message\":{\"id\":\"msg_G\",\"model\":\"gemini-2.5-pro\",\"usage\":{\"input_tokens\":100,\"output_tokens\":1000},\"content\":[{\"type\":\"thinking\",\"thinking\":\"xxxxxxxxxx\"}]}}\n",
        )
        .unwrap();

        let output = parse(&path);
        let entry = &output.entries[0];

        assert_eq!(entry.tokens.output_tokens, 1_000);
        assert_eq!(entry.tokens.reasoning_output_tokens, 0);
    }

    #[test]
    fn keeps_subagent_output_unsplit_like_kaboo() {
        let temp = tempdir().unwrap();
        let path = temp
            .path()
            .join("projects/-tmp-amos/session/subagents/agent-a.jsonl");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            &path,
            "{\"timestamp\":\"2026-06-05T12:00:00Z\",\"type\":\"assistant\",\"uuid\":\"u1\",\"message\":{\"id\":\"msg_sub\",\"model\":\"claude-sonnet-4-6\",\"usage\":{\"input_tokens\":100,\"output_tokens\":1000},\"content\":[{\"type\":\"thinking\",\"thinking\":\"xxxxxxxxxx\"}]}}\n",
        )
        .unwrap();

        let output = parse(&path);
        let entry = &output.entries[0];

        assert_eq!(entry.tokens.output_tokens, 1_000);
        assert_eq!(entry.tokens.reasoning_output_tokens, 0);
    }
}
