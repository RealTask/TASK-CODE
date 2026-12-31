use crate::{
    object_schema, prop, req_str, truncate_output, BgProcess, Tool, ToolContext, ToolError,
    ToolOutput, ToolResult,
};
use async_trait::async_trait;
use serde_json::{Map, Value};
use std::fs::{self, OpenOptions};
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;
use taskcode_safety::{redact_secrets, Permission, Sandbox};

/// Build the platform shell command with the built-in sandbox applied.
pub fn shell_command(
    ctx: &ToolContext,
    command: &str,
) -> Result<tokio::process::Command, ToolError> {
    let sandbox = Sandbox::new(ctx.sandbox.clone(), &ctx.root);
    sandbox.check_command(command).map_err(ToolError::msg)?;
    #[cfg(windows)]
    let (program, args) = ("powershell", vec!["-NoProfile", "-Command", command]);
    #[cfg(not(windows))]
    let (program, args) = ("bash", vec!["-lc", command]);
    let std_cmd = sandbox.build_command(&ctx.root, program, &args);
    Ok(tokio::process::Command::from(std_cmd))
}

/// Run a command in the project root with a timeout and capped output.
pub async fn run_shell(
    ctx: &ToolContext,
    command: &str,
    timeout_ms: u64,
) -> Result<(Option<i32>, String), ToolError> {
    let mut cmd = shell_command(ctx, command)?;
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let child = cmd
        .spawn()
        .map_err(|e| ToolError::msg(format!("failed to start command: {e}")))?;
    let dur = Duration::from_millis(timeout_ms.max(100));
    let cancel = ctx.cancel_token();
    let wait = tokio::time::timeout(dur, child.wait_with_output());
    tokio::pin!(wait);
    let outcome = tokio::select! {
        _ = cancel.cancelled() => return Err(ToolError::msg("command cancelled")),
        r = &mut wait => r,
    };
    match outcome {
        Ok(Ok(output)) => {
            let code = output.status.code();
            let mut combined = String::new();
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);
            if !stdout.trim().is_empty() {
                combined.push_str(stdout.trim_end());
            }
            if !stderr.trim().is_empty() {
                if !combined.is_empty() {
                    combined.push_str("\n--- stderr ---\n");
                }
                combined.push_str(stderr.trim_end());
            }
            if combined.is_empty() {
                combined.push_str("(no output)");
            }
            Ok((code, redact_secrets(&combined)))
        }
        Ok(Err(e)) => Err(ToolError::msg(format!("command failed: {e}"))),
        Err(_) => Err(ToolError::msg(format!(
            "command timed out after {timeout_ms} ms and was killed: {}",
            command.chars().take(120).collect::<String>()
        ))),
    }
}

pub struct BashTool;

#[async_trait]
impl Tool for BashTool {
    fn name(&self) -> &'static str {
        "bash"
    }

    fn description(&self) -> &'static str {
        "Run a shell command in the project root (bash on Unix, PowerShell on Windows) and \
         return its exit code, stdout and stderr. Commands run inside the built-in sandbox with \
         a credential-scrubbed environment and a default timeout. Use dedicated file/search tools \
         for reading and editing files; use this for builds, tests, package managers, git and \
         one-off inspection. Set `timeout_ms` for long builds; prefer `bg_start` for servers and \
         watch modes."
    }

    fn schema(&self) -> Value {
        let mut props = Map::new();
        props.insert("command".into(), prop("string", "Shell command to run"));
        props.insert(
            "timeout_ms".into(),
            prop("integer", "Timeout in milliseconds"),
        );
        object_schema(props, &["command"])
    }

    fn permission(&self, _args: &Value) -> Permission {
        Permission::Ask
    }

    async fn run(&self, args: Value, ctx: &ToolContext) -> ToolResult {
        let command = req_str(&args, "command")?;
        if command.trim().is_empty() {
            return Err(ToolError::msg("command must not be empty"));
        }
        let timeout_ms = args
            .get("timeout_ms")
            .and_then(|v| v.as_u64())
            .unwrap_or(ctx.bash_timeout_ms);
        let (code, output) = run_shell(ctx, command, timeout_ms).await?;
        let status = match code {
            Some(0) => "exit code 0".to_string(),
            Some(c) => format!("exit code {c}"),
            None => "terminated by signal".to_string(),
        };
        let body = truncate_output(&output, ctx.output_limit);
        Ok(ToolOutput {
            content: format!("{status}\n{body}"),
            is_error: code != Some(0),
        })
    }
}

pub struct BgStartTool;

#[async_trait]
impl Tool for BgStartTool {
    fn name(&self) -> &'static str {
        "bg_start"
    }

    fn description(&self) -> &'static str {
        "Start a long-running command (dev server, watcher, long build) in the background \
         without blocking the turn. Returns an id; read its output with `bg_output` and stop it \
         with `bg_kill`. Output is also written under `.taskcode/bg/`."
    }

    fn schema(&self) -> Value {
        let mut props = Map::new();
        props.insert(
            "command".into(),
            prop("string", "Shell command to run in the background"),
        );
        object_schema(props, &["command"])
    }

    fn permission(&self, _args: &Value) -> Permission {
        Permission::Ask
    }

    async fn run(&self, args: Value, ctx: &ToolContext) -> ToolResult {
        let command = req_str(&args, "command")?;
        let id = ctx
            .bg_counter
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
            + 1;
        let id = format!("bg-{id}");
        let dir = ctx.root.join(".taskcode").join("bg");
        fs::create_dir_all(&dir)
            .map_err(|e| ToolError::msg(format!("cannot create bg dir: {e}")))?;
        let log_path: PathBuf = dir.join(format!("{id}.log"));
        let log = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log_path)
            .map_err(|e| ToolError::msg(format!("cannot open log: {e}")))?;
        let err_log = log
            .try_clone()
            .map_err(|e| ToolError::msg(format!("cannot clone log handle: {e}")))?;
        let mut cmd = shell_command(ctx, command)?;
        cmd.stdin(Stdio::null())
            .stdout(Stdio::from(log))
            .stderr(Stdio::from(err_log))
            .kill_on_drop(false);
        let child = cmd
            .spawn()
            .map_err(|e| ToolError::msg(format!("failed to start background command: {e}")))?;
        {
            let mut bg = ctx
                .bg
                .lock()
                .map_err(|_| ToolError::msg("background process lock poisoned"))?;
            bg.insert(
                id.clone(),
                BgProcess {
                    child,
                    log_path: log_path.clone(),
                    command: command.to_string(),
                    started: std::time::Instant::now(),
                },
            );
        }
        Ok(ToolOutput::ok(format!(
            "Started {id}: {command}\nLog: {}",
            crate::rel_path(&ctx.root, &log_path)
        )))
    }
}

pub struct BgOutputTool;

#[async_trait]
impl Tool for BgOutputTool {
    fn name(&self) -> &'static str {
        "bg_output"
    }

    fn description(&self) -> &'static str {
        "Check whether a background process started with `bg_start` is still running and read \
         its output so far (the full log, truncated to the output limit). Use it after starting a \
         server to confirm it is ready, and again after a change to inspect new log lines."
    }

    fn schema(&self) -> Value {
        let mut props = Map::new();
        props.insert("id".into(), prop("string", "Id returned by bg_start"));
        object_schema(props, &["id"])
    }

    fn permission(&self, _args: &Value) -> Permission {
        Permission::Allow
    }

    async fn run(&self, args: Value, ctx: &ToolContext) -> ToolResult {
        let id = req_str(&args, "id")?;
        let (status, log_path) = {
            let mut bg = ctx
                .bg
                .lock()
                .map_err(|_| ToolError::msg("background process lock poisoned"))?;
            let Some(proc) = bg.get_mut(id) else {
                return Err(ToolError::msg(format!("unknown background process `{id}`")));
            };
            let status = match proc.child.try_wait() {
                Ok(Some(st)) => format!(
                    "exited with {}",
                    st.code()
                        .map(|c| format!("code {c}"))
                        .unwrap_or_else(|| "signal".into())
                ),
                Ok(None) => format!("running ({}s)", proc.started.elapsed().as_secs()),
                Err(e) => format!("status error: {e}"),
            };
            (status, proc.log_path.clone())
        };
        let log = fs::read_to_string(&log_path).unwrap_or_default();
        let body = truncate_output(&redact_secrets(&log), ctx.output_limit);
        Ok(ToolOutput::ok(format!("{id}: {status}\n{body}")))
    }
}

pub struct BgKillTool;

#[async_trait]
impl Tool for BgKillTool {
    fn name(&self) -> &'static str {
        "bg_kill"
    }

    fn description(&self) -> &'static str {
        "Stop a background process started with `bg_start`. Use this to clean up dev servers \
         or watchers when they are no longer needed."
    }

    fn schema(&self) -> Value {
        let mut props = Map::new();
        props.insert("id".into(), prop("string", "Id returned by bg_start"));
        object_schema(props, &["id"])
    }

    fn permission(&self, _args: &Value) -> Permission {
        Permission::Ask
    }

    async fn run(&self, args: Value, ctx: &ToolContext) -> ToolResult {
        let id = req_str(&args, "id")?;
        let mut bg = ctx
            .bg
            .lock()
            .map_err(|_| ToolError::msg("background process lock poisoned"))?;
        let Some(proc) = bg.get_mut(id) else {
            return Err(ToolError::msg(format!("unknown background process `{id}`")));
        };
        proc.child
            .start_kill()
            .map_err(|e| ToolError::msg(format!("failed to kill {id}: {e}")))?;
        let _ = proc.child.try_wait();
        Ok(ToolOutput::ok(format!("Killed {id}")))
    }
}
