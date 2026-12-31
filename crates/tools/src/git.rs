use crate::{
    object_schema, prop, req_str, truncate_output, Tool, ToolContext, ToolError, ToolOutput,
    ToolResult,
};
use async_trait::async_trait;
use serde_json::{Map, Value};
use taskcode_safety::Permission;

async fn git(ctx: &ToolContext, args: &[&str]) -> Result<String, ToolError> {
    let mut cmd = tokio::process::Command::new("git");
    cmd.arg("-C")
        .arg(&ctx.root)
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0");
    let out = tokio::time::timeout(std::time::Duration::from_secs(30), cmd.output())
        .await
        .map_err(|_| ToolError::msg("git command timed out"))?
        .map_err(|e| ToolError::msg(format!("failed to run git: {e}")))?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim_end().to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).trim_end().to_string();
    if !out.status.success() {
        let msg = if stderr.is_empty() { stdout } else { stderr };
        return Err(ToolError::msg(format!(
            "git {} failed: {msg}",
            args.join(" ")
        )));
    }
    Ok(if stdout.is_empty() && !stderr.is_empty() {
        stderr
    } else {
        stdout
    })
}

pub struct GitStatusTool;

#[async_trait]
impl Tool for GitStatusTool {
    fn name(&self) -> &'static str {
        "git_status"
    }

    fn description(&self) -> &'static str {
        "Show the working tree status and current branch (`git status --short --branch`). \
         Use before and after edits to confirm only intended files changed."
    }

    fn schema(&self) -> Value {
        object_schema(Map::new(), &[])
    }

    fn permission(&self, _args: &Value) -> Permission {
        Permission::Allow
    }

    async fn run(&self, _args: Value, ctx: &ToolContext) -> ToolResult {
        let out = git(ctx, &["status", "--short", "--branch"]).await?;
        Ok(ToolOutput::ok(truncate_output(&out, ctx.output_limit)))
    }
}

pub struct GitDiffTool;

#[async_trait]
impl Tool for GitDiffTool {
    fn name(&self) -> &'static str {
        "git_diff"
    }

    fn description(&self) -> &'static str {
        "Show a unified diff of unstaged changes, or staged changes with `staged: true`. Use \
         `path` to limit the diff to one file or directory. Read the diff before committing or \
         reporting changes."
    }

    fn schema(&self) -> Value {
        let mut props = Map::new();
        props.insert(
            "staged".into(),
            prop("boolean", "Show staged changes instead of unstaged"),
        );
        props.insert("path".into(), prop("string", "Limit the diff to this path"));
        object_schema(props, &[])
    }

    fn permission(&self, _args: &Value) -> Permission {
        Permission::Allow
    }

    async fn run(&self, args: Value, ctx: &ToolContext) -> ToolResult {
        let staged = args
            .get("staged")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let mut argv: Vec<String> = vec!["diff".into()];
        if staged {
            argv.push("--staged".into());
        }
        if let Some(p) = args.get("path").and_then(|v| v.as_str()) {
            argv.push("--".into());
            argv.push(p.to_string());
        }
        let refs: Vec<&str> = argv.iter().map(|s| s.as_str()).collect();
        let out = git(ctx, &refs).await?;
        Ok(ToolOutput::ok(truncate_output(
            if out.is_empty() {
                "(no changes)".into()
            } else {
                out
            }
            .as_str(),
            ctx.output_limit,
        )))
    }
}

pub struct GitLogTool;

#[async_trait]
impl Tool for GitLogTool {
    fn name(&self) -> &'static str {
        "git_log"
    }

    fn description(&self) -> &'static str {
        "Show recent commits in oneline format with refs (`git log --oneline --decorate`). Use \
         `limit` to control how many commits are returned (default 10, max 100)."
    }

    fn schema(&self) -> Value {
        let mut props = Map::new();
        props.insert(
            "limit".into(),
            prop("integer", "Number of commits (default 10)"),
        );
        object_schema(props, &[])
    }

    fn permission(&self, _args: &Value) -> Permission {
        Permission::Allow
    }

    async fn run(&self, args: Value, ctx: &ToolContext) -> ToolResult {
        let limit = args
            .get("limit")
            .and_then(|v| v.as_u64())
            .unwrap_or(10)
            .clamp(1, 100)
            .to_string();
        let out = git(ctx, &["log", "--oneline", "--decorate", "-n", &limit]).await?;
        Ok(ToolOutput::ok(truncate_output(&out, ctx.output_limit)))
    }
}

pub struct GitCommitTool;

#[async_trait]
impl Tool for GitCommitTool {
    fn name(&self) -> &'static str {
        "git_commit"
    }

    fn description(&self) -> &'static str {
        "Stage changes and create a git commit with the given message. Only use when the user \
         explicitly asked to commit. Set `all: false` to commit only already-staged changes; the \
         default stages all modified files. Write an imperative subject under 72 characters and \
         explain why in the body when needed."
    }

    fn schema(&self) -> Value {
        let mut props = Map::new();
        props.insert("message".into(), prop("string", "Commit message"));
        props.insert(
            "all".into(),
            prop("boolean", "Stage all modified files (default true)"),
        );
        object_schema(props, &["message"])
    }

    fn permission(&self, _args: &Value) -> Permission {
        Permission::Ask
    }

    async fn run(&self, args: Value, ctx: &ToolContext) -> ToolResult {
        let message = req_str(&args, "message")?;
        if message.trim().is_empty() {
            return Err(ToolError::msg("commit message must not be empty"));
        }
        if args.get("all").and_then(|v| v.as_bool()).unwrap_or(true) {
            git(ctx, &["add", "-A"]).await?;
        }
        let out = git(ctx, &["commit", "-m", message]).await?;
        Ok(ToolOutput::ok(truncate_output(&out, ctx.output_limit)))
    }
}
