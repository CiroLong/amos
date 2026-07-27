pub mod claude;
pub mod codex;
pub mod kimi;

use std::fs;
use std::path::PathBuf;
use std::time::UNIX_EPOCH;

use anyhow::Context;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::domain::TokenEntry;

pub trait UsageCollector: Send + Sync {
    fn source_id(&self) -> &'static str;
    fn parser_version(&self) -> &'static str;
    fn default_roots(&self) -> Vec<PathBuf>;
    fn discover_files(&self, roots: &[PathBuf]) -> anyhow::Result<Vec<SourceFile>>;
    fn parse_file(&self, input: ParseFileInput) -> anyhow::Result<ParseFileOutput>;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceFile {
    pub source: String,
    pub path: PathBuf,
    pub size: u64,
    pub mtime_unix_ms: i64,
    pub compressed: bool,
    pub supports_append: bool,
}

#[derive(Debug, Clone)]
pub struct ParseFileInput {
    pub path: PathBuf,
    pub offset: u64,
    pub parser_state: Value,
    pub compressed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParseFileOutput {
    pub entries: Vec<TokenEntry>,
    pub next_offset: u64,
    pub parser_state: Value,
    pub complete_line_end: bool,
    pub warnings: Vec<ParserWarning>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParserWarning {
    pub line: usize,
    pub message: String,
}

pub(crate) fn source_file(
    source: &str,
    path: PathBuf,
    supports_append: bool,
) -> anyhow::Result<SourceFile> {
    let metadata =
        fs::metadata(&path).with_context(|| format!("read metadata for {}", path.display()))?;
    Ok(SourceFile {
        source: source.to_string(),
        path,
        size: metadata.len(),
        mtime_unix_ms: metadata_mtime_unix_ms(&metadata),
        compressed: false,
        supports_append,
    })
}

pub(crate) fn metadata_mtime_unix_ms(metadata: &fs::Metadata) -> i64 {
    metadata
        .modified()
        .ok()
        .and_then(|mtime| mtime.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

pub(crate) fn read_complete_jsonl(path: &std::path::Path) -> anyhow::Result<(Vec<u8>, u64, bool)> {
    let bytes = fs::read(path).with_context(|| format!("read transcript {}", path.display()))?;
    let file_len = bytes.len() as u64;
    if bytes.is_empty() || bytes.ends_with(b"\n") {
        return Ok((bytes, file_len, true));
    }

    let complete_len = bytes
        .iter()
        .rposition(|byte| *byte == b'\n')
        .map(|index| index + 1)
        .unwrap_or(0);
    Ok((bytes[..complete_len].to_vec(), file_len, false))
}
