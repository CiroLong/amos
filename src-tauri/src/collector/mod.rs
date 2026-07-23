pub mod codex;

use std::path::PathBuf;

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
