use crate::config::HooksSection;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HookEvent {
    BeforeTool,
    AfterTool,
    Finish,
}

impl HookEvent {
    pub fn as_str(&self) -> &'static str {
        match self {
            HookEvent::BeforeTool => "before_tool",
            HookEvent::AfterTool => "after_tool",
            HookEvent::Finish => "on_finish",
        }
    }
}

#[derive(Clone, Debug)]
pub struct HookOutcome {
    pub success: bool,
    pub output: String,
}

#[derive(Clone, Debug)]
pub struct Hooks {
    config: HooksSection,
    root: PathBuf,
}

impl Hooks {
    pub fn new(config: HooksSection, root: &Path) -> Self {
        Self {
            config,
            root: root.to_path_buf(),
        }
    }

    fn command_for(&self, event: HookEvent) -> Option<&str> {
        match event {
            HookEvent::BeforeTool => self.config.before_tool.as_deref(),
            HookEvent::AfterTool => self.config.after_tool.as_deref(),
            HookEvent::Finish => self.config.on_finish.as_deref(),
        }
        .map(str::trim)
        .filter(|s| !s.is_empty())
    }

    pub fn has_hook(&self, event: HookEvent) -> bool {
        self.command_for(event).is_some()
    }

    /// Run the hook for `event`, if configured. Returns `None` when no hook is configured.
    pub async fn run(&self, event: HookEvent, env: &[(&str, &str)]) -> Option<HookOutcome> {
        let command = self.command_for(event)?.to_string();
        #[cfg(windows)]
        let mut cmd = {
            let mut c = tokio::process::Command::new("powershell");
            c.args(["-NoProfile", "-Command", &command]);
            c
        };
        #[cfg(not(windows))]
        let mut cmd = {
            let mut c = tokio::process::Command::new("bash");
            c.args(["-lc", &command]);
            c
        };
        cmd.current_dir(&self.root)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .env("TASKCODE_EVENT", event.as_str())
            .env("TASKCODE_ROOT", &self.root);
        for (k, v) in env {
            cmd.env(k, v);
        }
        let timeout = Duration::from_secs(self.config.timeout_secs.max(1));
        match tokio::time::timeout(timeout, cmd.output()).await {
            Ok(Ok(out)) => {
                let mut text = String::from_utf8_lossy(&out.stdout).trim_end().to_string();
                let err = String::from_utf8_lossy(&out.stderr).trim_end().to_string();
                if !err.is_empty() {
                    if !text.is_empty() {
                        text.push('\n');
                    }
                    text.push_str(&err);
                }
                Some(HookOutcome {
                    success: out.status.success(),
                    output: text,
                })
            }
            Ok(Err(e)) => Some(HookOutcome {
                success: false,
                output: format!("hook failed to start: {e}"),
            }),
            Err(_) => Some(HookOutcome {
                success: false,
                output: format!("hook timed out after {}s", timeout.as_secs()),
            }),
        }
    }
}
