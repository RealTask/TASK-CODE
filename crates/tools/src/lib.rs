//! Built-in tools for TASK CODE: files, search, shell, git, web, quality
//! checks, todos and user questions. This crate never depends on `core`.

pub mod fs;
pub mod git;
pub mod misc;
pub mod patch;
pub mod registry;
pub mod search;
pub mod shell;
pub mod web;

use async_trait::async_trait;
pub use registry::ToolRegistry;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;
use taskcode_safety::{CheckpointStore, Permission, SafetyPolicy};
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolOutput {
    pub content: String,
    pub is_error: bool,
}

impl ToolOutput {
    pub fn ok(content: impl Into<String>) -> Self {
        Self {
            content: content.into(),
            is_error: false,
        }
    }

    pub fn error(content: impl Into<String>) -> Self {
        Self {
            content: content.into(),
            is_error: true,
        }
    }
}

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct ToolError(pub String);

impl ToolError {
    pub fn msg(msg: impl Into<String>) -> Self {
        Self(msg.into())
    }
}

impl From<anyhow::Error> for ToolError {
    fn from(value: anyhow::Error) -> Self {
        ToolError(format!("{value:#}"))
    }
}

impl From<std::io::Error> for ToolError {
    fn from(value: std::io::Error) -> Self {
        ToolError(value.to_string())
    }
}

pub type ToolResult = Result<ToolOutput, ToolError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileStamp {
    pub modified: Option<SystemTime>,
    pub len: u64,
}

pub fn file_stamp(path: &Path) -> Option<FileStamp> {
    let meta = std::fs::metadata(path).ok()?;
    Some(FileStamp {
        modified: meta.modified().ok(),
        len: meta.len(),
    })
}

#[derive(Debug, Clone)]
pub struct WebSearchConfig {
    pub provider: String,
    pub api_key: String,
    pub base_url: Option<String>,
}

pub struct BgProcess {
    pub child: tokio::process::Child,
    pub log_path: PathBuf,
    pub command: String,
    pub started: std::time::Instant,
}

/// Callback used by `ask_user` when a UI can collect an answer.
pub type AskCallback = Arc<dyn Fn(&str) -> Result<String, String> + Send + Sync>;

pub struct ToolContext {
    pub root: PathBuf,
    pub policy: SafetyPolicy,
    pub checkpoints: CheckpointStore,
    pub read_files: Mutex<HashMap<PathBuf, FileStamp>>,
    pub bg: Mutex<HashMap<String, BgProcess>>,
    pub bg_counter: AtomicU64,
    pub todos: Mutex<Vec<TodoItem>>,
    pub cancel: Arc<Mutex<CancellationToken>>,
    pub output_limit: usize,
    pub bash_timeout_ms: u64,
    pub sandbox: taskcode_safety::SandboxConfig,
    pub ask: Option<AskCallback>,
    pub web_search: Option<WebSearchConfig>,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct TodoItem {
    pub content: String,
    pub status: String,
}

impl ToolContext {
    pub fn new(root: impl Into<PathBuf>, policy: SafetyPolicy) -> Self {
        let root = root.into();
        let checkpoints = CheckpointStore::new(&root);
        Self {
            root,
            policy,
            checkpoints,
            read_files: Mutex::new(HashMap::new()),
            bg: Mutex::new(HashMap::new()),
            bg_counter: AtomicU64::new(0),
            todos: Mutex::new(Vec::new()),
            cancel: Arc::new(Mutex::new(CancellationToken::new())),
            output_limit: 30_000,
            bash_timeout_ms: 120_000,
            sandbox: taskcode_safety::SandboxConfig::default(),
            ask: None,
            web_search: None,
        }
    }

    /// Clone of the current cancellation token (replaced after each cancelled run).
    pub fn cancel_token(&self) -> CancellationToken {
        match self.cancel.lock() {
            Ok(guard) => guard.clone(),
            Err(_) => CancellationToken::new(),
        }
    }

    /// Install a fresh cancellation token after a run was cancelled.
    pub fn reset_cancel(&self) -> CancellationToken {
        let token = CancellationToken::new();
        if let Ok(mut guard) = self.cancel.lock() {
            *guard = token.clone();
        }
        token
    }

    pub fn resolve(&self, path: &str) -> PathBuf {
        taskcode_safety::resolve_path(&self.root, path)
    }

    pub fn record_read(&self, path: &Path) {
        if let Some(stamp) = file_stamp(path) {
            if let Ok(mut map) = self.read_files.lock() {
                map.insert(path.to_path_buf(), stamp);
            }
        }
    }

    /// Ensure a file was read and has not changed since.
    pub fn ensure_read_unchanged(&self, path: &Path) -> Result<(), ToolError> {
        let recorded = {
            let map = self
                .read_files
                .lock()
                .map_err(|_| ToolError::msg("read state lock poisoned"))?;
            map.get(path).copied()
        };
        let Some(recorded) = recorded else {
            return Err(ToolError::msg(format!(
                "file must be read before it is edited: {}",
                path.display()
            )));
        };
        match file_stamp(path) {
            Some(current) if current == recorded => Ok(()),
            Some(_) => Err(ToolError::msg(format!(
                "file changed on disk since it was read: {}. Read it again before editing.",
                path.display()
            ))),
            None => Err(ToolError::msg(format!(
                "file no longer exists: {}",
                path.display()
            ))),
        }
    }

    /// Create a checkpoint for the given files before modifying them.
    pub fn checkpoint(&self, paths: &[PathBuf]) -> Result<(), ToolError> {
        self.checkpoints
            .begin(&self.root, paths)
            .map(|_| ())
            .map_err(ToolError::from)
    }
}

/// Cut long output and state how much was removed.
pub fn truncate_output(text: &str, limit: usize) -> String {
    let total = text.chars().count();
    if total <= limit {
        return text.to_string();
    }
    let kept: String = text.chars().take(limit).collect();
    format!(
        "{kept}\n...[output truncated: {limit} of {total} chars shown; {} chars cut]",
        total - limit
    )
}

pub fn rel_path(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// Build a JSON schema object from a property map.
pub fn object_schema(props: serde_json::Map<String, Value>, required: &[&str]) -> Value {
    let mut schema = serde_json::json!({"type": "object", "properties": Value::Object(props), "additionalProperties": false});
    if !required.is_empty() {
        schema["required"] = serde_json::json!(required);
    }
    schema
}

pub fn prop(kind: &str, description: &str) -> Value {
    serde_json::json!({"type": kind, "description": description})
}

pub fn req_str<'a>(args: &'a Value, key: &str) -> Result<&'a str, ToolError> {
    args.get(key)
        .and_then(|v| v.as_str())
        .ok_or_else(|| ToolError::msg(format!("missing required string argument `{key}`")))
}

#[async_trait]
pub trait Tool: Send + Sync {
    fn name(&self) -> &'static str;
    fn description(&self) -> &'static str;
    fn schema(&self) -> Value;
    fn permission(&self, args: &Value) -> Permission;
    /// Read-only tools with no side effects may run concurrently with other read-only tools.
    fn parallel_safe(&self) -> bool {
        self.permission(&Value::Null) == Permission::Allow
    }
    async fn run(&self, args: Value, ctx: &ToolContext) -> ToolResult;
}

/// Register every built-in tool.
pub fn builtin_registry() -> registry::ToolRegistry {
    let mut reg = registry::ToolRegistry::new();
    // Files
    reg.register(Box::new(fs::ReadFileTool));
    reg.register(Box::new(fs::WriteFileTool));
    reg.register(Box::new(fs::EditFileTool));
    reg.register(Box::new(fs::MultiEditTool));
    reg.register(Box::new(fs::ApplyPatchTool));
    reg.register(Box::new(fs::ListDirTool));
    // Search
    reg.register(Box::new(search::GlobTool));
    reg.register(Box::new(search::GrepTool));
    reg.register(Box::new(search::FindSymbolTool));
    // Shell
    reg.register(Box::new(shell::BashTool));
    reg.register(Box::new(shell::BgStartTool));
    reg.register(Box::new(shell::BgOutputTool));
    reg.register(Box::new(shell::BgKillTool));
    // Git
    reg.register(Box::new(git::GitStatusTool));
    reg.register(Box::new(git::GitDiffTool));
    reg.register(Box::new(git::GitLogTool));
    reg.register(Box::new(git::GitCommitTool));
    // Web
    reg.register(Box::new(web::WebFetchTool));
    reg.register(Box::new(web::WebSearchTool));
    // Misc / quality
    reg.register(Box::new(misc::TodoWriteTool));
    reg.register(Box::new(misc::AskUserTool));
    reg.register(Box::new(misc::RunTestsTool));
    reg.register(Box::new(misc::DiagnosticsTool));
    reg.register(Box::new(misc::UndoTool));
    reg
}
