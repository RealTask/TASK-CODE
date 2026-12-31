use crate::shell::run_shell;
use crate::{
    object_schema, prop, req_str, truncate_output, TodoItem, Tool, ToolContext, ToolError,
    ToolOutput, ToolResult,
};
use async_trait::async_trait;
use serde_json::{json, Map, Value};
use taskcode_safety::Permission;

pub struct TodoWriteTool;

#[async_trait]
impl Tool for TodoWriteTool {
    fn name(&self) -> &'static str {
        "todo_write"
    }

    fn description(&self) -> &'static str {
        "Replace the session task list shown to the user. Each todo has `content` and `status` \
         (`pending`, `in_progress` or `completed`). Use for multi-step work: keep exactly one \
         item `in_progress`, mark items `completed` as soon as they are verified, and keep the \
         list short and outcome-oriented."
    }

    fn schema(&self) -> Value {
        let todo = json!({
            "type": "object",
            "properties": {
                "content": {"type": "string"},
                "status": {"type": "string", "enum": ["pending", "in_progress", "completed"]}
            },
            "required": ["content", "status"]
        });
        let mut props = Map::new();
        props.insert("todos".into(), json!({"type": "array", "items": todo}));
        object_schema(props, &["todos"])
    }

    fn permission(&self, _args: &Value) -> Permission {
        Permission::Allow
    }

    async fn run(&self, args: Value, ctx: &ToolContext) -> ToolResult {
        let raw = args
            .get("todos")
            .and_then(|v| v.as_array())
            .ok_or_else(|| ToolError::msg("missing required array argument `todos`"))?;
        let mut items = Vec::new();
        for (i, t) in raw.iter().enumerate() {
            let content = req_str(t, "content")
                .map_err(|e| ToolError::msg(format!("todo {}: {e}", i + 1)))?
                .trim()
                .to_string();
            if content.is_empty() {
                return Err(ToolError::msg(format!(
                    "todo {}: content must not be empty",
                    i + 1
                )));
            }
            let status = t
                .get("status")
                .and_then(|v| v.as_str())
                .unwrap_or("pending")
                .to_string();
            if !["pending", "in_progress", "completed"].contains(&status.as_str()) {
                return Err(ToolError::msg(format!(
                    "todo {}: invalid status `{status}` (use pending, in_progress or completed)",
                    i + 1
                )));
            }
            items.push(TodoItem { content, status });
        }
        let in_progress = items.iter().filter(|t| t.status == "in_progress").count();
        if in_progress > 1 {
            return Err(ToolError::msg(format!(
                "{in_progress} todos are in_progress; keep at most one item in_progress at a time"
            )));
        }
        let done = items.iter().filter(|t| t.status == "completed").count();
        let total = items.len();
        {
            let mut todos = ctx
                .todos
                .lock()
                .map_err(|_| ToolError::msg("todo lock poisoned"))?;
            *todos = items.clone();
        }
        let mut out = format!("Todos updated ({done}/{total} completed)\n");
        for item in &items {
            let mark = match item.status.as_str() {
                "completed" => "[x]",
                "in_progress" => "[~]",
                _ => "[ ]",
            };
            out.push_str(&format!("{mark} {}\n", item.content));
        }
        Ok(ToolOutput::ok(out))
    }
}

pub struct AskUserTool;

#[async_trait]
impl Tool for AskUserTool {
    fn name(&self) -> &'static str {
        "ask_user"
    }

    fn description(&self) -> &'static str {
        "Ask the user a focused question and wait for their answer. Use only when genuinely \
         blocked by ambiguity or before a destructive/irreversible action; do not use it for \
         questions the codebase can answer. Provide one clear question with the options or \
         assumptions you are choosing between."
    }

    fn schema(&self) -> Value {
        let mut props = Map::new();
        props.insert("question".into(), prop("string", "Question for the user"));
        object_schema(props, &["question"])
    }

    fn permission(&self, _args: &Value) -> Permission {
        Permission::Allow
    }

    async fn run(&self, args: Value, ctx: &ToolContext) -> ToolResult {
        let question = req_str(&args, "question")?;
        match &ctx.ask {
            Some(cb) => match cb(question) {
                Ok(answer) => Ok(ToolOutput::ok(answer)),
                Err(e) => Ok(ToolOutput::error(format!("user did not answer: {e}"))),
            },
            None => Ok(ToolOutput::error(
                "ask_user is not available in this mode; state your assumption and continue",
            )),
        }
    }
}

/// Pick a test command for the project when the caller does not specify one.
pub fn detect_test_command(root: &std::path::Path) -> Option<String> {
    if root.join("Cargo.toml").exists() {
        return Some("cargo test".into());
    }
    if root.join("package.json").exists() {
        let runner = if root.join("pnpm-lock.yaml").exists() {
            "pnpm"
        } else if root.join("yarn.lock").exists() {
            "yarn"
        } else if root.join("bun.lockb").exists() || root.join("bun.lock").exists() {
            "bun"
        } else {
            "npm"
        };
        return Some(format!("{runner} test"));
    }
    if root.join("pyproject.toml").exists()
        || root.join("pytest.ini").exists()
        || root.join("setup.py").exists()
        || root.join("requirements.txt").exists()
    {
        if root.join("uv.lock").exists() {
            return Some("uv run pytest -q".into());
        }
        if root.join("poetry.lock").exists() {
            return Some("poetry run pytest -q".into());
        }
        return Some("pytest -q".into());
    }
    if root.join("go.mod").exists() {
        return Some("go test ./...".into());
    }
    if root.join("Gemfile").exists() {
        return Some("bundle exec rspec".into());
    }
    if root.join("Makefile").exists() {
        return Some("make test".into());
    }
    None
}

pub struct RunTestsTool;

#[async_trait]
impl Tool for RunTestsTool {
    fn name(&self) -> &'static str {
        "run_tests"
    }

    fn description(&self) -> &'static str {
        "Run the project's test suite and report pass/fail with output. Auto-detects the test \
         command for Cargo, npm/pnpm/yarn/bun, pytest, Go, Ruby or make; pass `command` to run a \
         targeted test command instead (for example `cargo test -p my-crate name`). Prefer a \
         targeted run while iterating, then run the broader suite before finishing."
    }

    fn schema(&self) -> Value {
        let mut props = Map::new();
        props.insert(
            "command".into(),
            prop("string", "Override the detected test command"),
        );
        props.insert(
            "timeout_ms".into(),
            prop("integer", "Timeout in milliseconds (default 300000)"),
        );
        object_schema(props, &[])
    }

    fn permission(&self, _args: &Value) -> Permission {
        Permission::Ask
    }

    async fn run(&self, args: Value, ctx: &ToolContext) -> ToolResult {
        let command = match args.get("command").and_then(|v| v.as_str()) {
            Some(c) if !c.trim().is_empty() => c.to_string(),
            _ => detect_test_command(&ctx.root).ok_or_else(|| {
                ToolError::msg("could not detect a test command; pass `command` explicitly")
            })?,
        };
        let timeout_ms = args
            .get("timeout_ms")
            .and_then(|v| v.as_u64())
            .unwrap_or(300_000);
        let (code, output) = run_shell(ctx, &command, timeout_ms).await?;
        let status = match code {
            Some(0) => "PASSED (exit code 0)".to_string(),
            Some(c) => format!("FAILED (exit code {c})"),
            None => "FAILED (terminated by signal)".to_string(),
        };
        let body = truncate_output(&output, ctx.output_limit);
        Ok(ToolOutput {
            content: format!("$ {command}\n{status}\n{body}"),
            is_error: code != Some(0),
        })
    }
}

pub struct DiagnosticsTool;

#[async_trait]
impl Tool for DiagnosticsTool {
    fn name(&self) -> &'static str {
        "diagnostics"
    }

    fn description(&self) -> &'static str {
        "Run a fast compile/type check without running tests (for example `cargo check` for \
         Rust, `tsc --noEmit` for TypeScript, `go vet` for Go, `ruff check` for Python). Use \
         while iterating to catch errors quickly before running the full test suite."
    }

    fn schema(&self) -> Value {
        object_schema(Map::new(), &[])
    }

    fn permission(&self, _args: &Value) -> Permission {
        Permission::Ask
    }

    async fn run(&self, _args: Value, ctx: &ToolContext) -> ToolResult {
        let command = if ctx.root.join("Cargo.toml").exists() {
            "cargo check --message-format short".to_string()
        } else if ctx.root.join("tsconfig.json").exists() {
            "npx tsc --noEmit".to_string()
        } else if ctx.root.join("go.mod").exists() {
            "go vet ./...".to_string()
        } else if ctx.root.join("pyproject.toml").exists()
            || ctx.root.join("requirements.txt").exists()
        {
            "ruff check .".to_string()
        } else {
            return Err(ToolError::msg(
                "no diagnostics command known for this project (supported: Cargo.toml, tsconfig.json, go.mod, pyproject.toml/requirements.txt)",
            ));
        };
        let (code, output) = run_shell(ctx, &command, 300_000).await?;
        let status = match code {
            Some(0) => "OK (exit code 0)".to_string(),
            Some(c) => format!("ISSUES FOUND (exit code {c})"),
            None => "FAILED (terminated by signal)".to_string(),
        };
        let body = truncate_output(&output, ctx.output_limit);
        Ok(ToolOutput {
            content: format!("$ {command}\n{status}\n{body}"),
            is_error: code != Some(0),
        })
    }
}

pub struct UndoTool;

#[async_trait]
impl Tool for UndoTool {
    fn name(&self) -> &'static str {
        "undo"
    }

    fn description(&self) -> &'static str {
        "Undo the most recent file edit by restoring its checkpoint. Checkpoints are created \
         automatically before file writes; call this when an edit went wrong and you want the \
         previous contents back. Returns which files were restored."
    }

    fn schema(&self) -> Value {
        object_schema(Map::new(), &[])
    }

    fn permission(&self, _args: &Value) -> Permission {
        Permission::Ask
    }

    async fn run(&self, _args: Value, ctx: &ToolContext) -> ToolResult {
        let report = ctx
            .checkpoints
            .undo_last(&ctx.root)
            .map_err(ToolError::from)?;
        match report {
            Some(r) => {
                if let Ok(mut map) = ctx.read_files.lock() {
                    for rel in &r.files {
                        map.remove(&ctx.root.join(rel));
                    }
                }
                Ok(ToolOutput::ok(format!(
                    "Undid checkpoint {}: restored {}",
                    r.id,
                    r.files.join(", ")
                )))
            }
            None => Ok(ToolOutput::ok("Nothing to undo.")),
        }
    }
}
