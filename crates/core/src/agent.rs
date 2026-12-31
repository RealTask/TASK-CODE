use crate::budget::{Budget, LimitExceeded};
use crate::commands::CommandRegistry;
use crate::config::{resolve_api_key, Config, ProviderSection};
use crate::context::{render_transcript, should_compact, total_tokens};
use crate::extra_tools::{LoadSkillTool, MemoryTool, SpawnSubagentTool};
use crate::hooks::{HookEvent, Hooks};
use crate::mcp_tools::{register_mcp_tools, McpManager};
use crate::memory::load_memory;
use crate::prompts::{build_system_prompt, PromptContext, PromptProfile};
use crate::session::Session;
use futures_util::future::join_all;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use taskcode_llm::{
    build_provider, Completion, CompletionRequest, ContentBlock, LlmError, Message, Provider,
    ProviderConfig, StreamEvent, ToolCall,
};
use taskcode_safety::{redact_secrets, Mode, Permission, SafetyPolicy};
use taskcode_skills::SkillRegistry;
use taskcode_tools::{builtin_registry, truncate_output, ToolContext, ToolOutput, ToolRegistry};
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;

/// Whether a file tool creates a new file or changes an existing one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileChangeKind {
    Create,
    Update,
}

/// Preview of a file change emitted with `ToolStarted` so the TUI can animate
/// the write/edit (and show a diff) while the tool runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolFileChange {
    pub path: String,
    pub kind: FileChangeKind,
    /// Previous text for updates, empty for new files.
    pub old: String,
    /// New text written or inserted.
    pub new: String,
}

#[derive(Debug)]
pub enum AgentEvent {
    TextDelta(String),
    ToolStarted {
        name: String,
        summary: String,
        file: Option<ToolFileChange>,
    },
    ToolFinished {
        name: String,
        output: String,
        is_error: bool,
    },
    ApprovalRequest {
        tool: String,
        summary: String,
        args: Value,
        reason: Option<String>,
        respond: oneshot::Sender<ApprovalDecision>,
    },
    UserQuestion {
        question: String,
        respond: oneshot::Sender<Option<String>>,
    },
    Usage {
        input_tokens: u32,
        output_tokens: u32,
        call_cost_usd: f64,
        total_cost_usd: f64,
        context_pct: u8,
    },
    Info(String),
    /// Model or permission mode changed outside a normal turn.
    Status {
        model: String,
        mode: Mode,
    },
    TurnFinished {
        text: String,
    },
    Error(String),
    /// The agent returned to idle without a model turn (for example after a
    /// slash command handled locally).
    Idle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApprovalDecision {
    Yes,
    No,
    Always,
}

#[derive(Debug, thiserror::Error)]
pub enum AgentError {
    #[error("cancelled")]
    Cancelled,
    #[error(transparent)]
    Llm(#[from] LlmError),
    #[error(transparent)]
    Limit(#[from] LimitExceeded),
    #[error("{0}")]
    Other(String),
}

impl From<anyhow::Error> for AgentError {
    fn from(value: anyhow::Error) -> Self {
        AgentError::Other(format!("{value:#}"))
    }
}

impl From<taskcode_tools::ToolError> for AgentError {
    fn from(value: taskcode_tools::ToolError) -> Self {
        AgentError::Other(value.to_string())
    }
}

fn is_edit_tool(name: &str) -> bool {
    matches!(
        name,
        "write_file" | "edit_file" | "multi_edit" | "apply_patch" | "undo"
    )
}

impl Agent {
    /// Build a diff preview for file-writing tools from their arguments.
    fn file_change_for(&self, name: &str, input: &Value) -> Option<ToolFileChange> {
        let text = |key: &str| {
            input
                .get(key)
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string()
        };
        let path = text("path");
        if path.is_empty() {
            return None;
        }
        match name {
            "write_file" => {
                let new = text("content");
                let old = if Path::new(&path).is_absolute() {
                    None
                } else {
                    std::fs::read_to_string(self.root.join(&path)).ok()
                };
                let kind = if old.is_some() {
                    FileChangeKind::Update
                } else {
                    FileChangeKind::Create
                };
                Some(ToolFileChange {
                    path,
                    kind,
                    old: old.unwrap_or_default(),
                    new,
                })
            }
            "edit_file" => Some(ToolFileChange {
                path,
                kind: FileChangeKind::Update,
                old: text("old_string"),
                new: text("new_string"),
            }),
            "multi_edit" => {
                let edits = input.get("edits")?.as_array()?;
                let mut old = Vec::new();
                let mut new = Vec::new();
                for edit in edits {
                    old.push(
                        edit.get("old_string")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string(),
                    );
                    new.push(
                        edit.get("new_string")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string(),
                    );
                }
                Some(ToolFileChange {
                    path,
                    kind: FileChangeKind::Update,
                    old: old.join("\n"),
                    new: new.join("\n"),
                })
            }
            _ => None,
        }
    }
}

fn summarize_call(name: &str, input: &Value) -> String {
    let pick = |key: &str| {
        input
            .get(key)
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    };
    match name {
        "read_file" | "write_file" | "edit_file" | "multi_edit" | "apply_patch" => pick("path"),
        "bash" | "bg_start" => pick("command")
            .lines()
            .next()
            .unwrap_or("")
            .chars()
            .take(70)
            .collect(),
        "grep" | "glob" => pick("pattern"),
        "find_symbol" | "load_skill" => pick("name"),
        "list_dir" => {
            let p = pick("path");
            if p.is_empty() {
                ".".into()
            } else {
                p
            }
        }
        "git_commit" => pick("message").chars().take(60).collect(),
        "spawn_subagent" => pick("prompt").chars().take(60).collect(),
        "web_fetch" => pick("url"),
        "web_search" => pick("query"),
        "ask_user" => pick("question").chars().take(60).collect(),
        _ => input.to_string().chars().take(70).collect(),
    }
}

pub struct Agent {
    pub config: Config,
    pub root: PathBuf,
    pub provider: Arc<dyn Provider>,
    pub tools: Arc<ToolRegistry>,
    pub ctx: Arc<ToolContext>,
    pub skills: Arc<SkillRegistry>,
    pub commands: Arc<CommandRegistry>,
    pub hooks: Hooks,
    pub policy: SafetyPolicy,
    pub system_prompt: String,
    pub messages: Vec<Message>,
    pub session: Session,
    pub budget: Budget,
    pub cancel: CancellationToken,
    pub last_text: String,
    events: Option<mpsc::UnboundedSender<AgentEvent>>,
    interactive: bool,
    approve_all: bool,
    always_allow: HashSet<String>,
    pub mcp: Arc<tokio::sync::Mutex<McpManager>>,
}

impl Agent {
    /// Build an agent from config. Connects configured MCP servers.
    pub async fn new(config: Config, root: &Path) -> Result<Agent, AgentError> {
        let provider_cfg = ProviderConfig {
            kind: config.provider.kind.clone(),
            model: config.provider.model.clone(),
            base_url: config.provider.base_url.clone(),
            api_key: config.api_key(),
        };
        let provider = build_provider(&provider_cfg)?;
        Agent::build(config, root, provider, true).await
    }

    /// Build an agent with an explicit provider (used by tests with `MockProvider`).
    pub fn with_provider(
        config: Config,
        root: &Path,
        provider: Arc<dyn Provider>,
    ) -> Result<Agent, AgentError> {
        let rt = tokio::runtime::Handle::try_current();
        let _ = rt; // with_provider never connects MCP servers, so it stays synchronous.
        Agent::build_sync(config, root, provider)
    }

    fn build_sync(
        config: Config,
        root: &Path,
        provider: Arc<dyn Provider>,
    ) -> Result<Agent, AgentError> {
        Ok(Agent::assemble(config, root, provider, McpManager::empty()).take_warnings())
    }

    async fn build(
        config: Config,
        root: &Path,
        provider: Arc<dyn Provider>,
        connect_mcp: bool,
    ) -> Result<Agent, AgentError> {
        let mut manager = McpManager::empty();
        if connect_mcp && !config.mcp_servers.is_empty() {
            manager = McpManager::connect_all(&config.mcp_servers).await;
        }
        let agent = Agent::assemble(config, root, provider, manager);
        Ok(agent.take_warnings())
    }

    fn assemble(
        config: Config,
        root: &Path,
        provider: Arc<dyn Provider>,
        manager: McpManager,
    ) -> Agent {
        let root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
        let policy = SafetyPolicy::new(config.safety.mode, root.clone());
        let mut ctx = ToolContext::new(root.clone(), policy.clone());
        ctx.output_limit = config.tools.output_limit;
        ctx.bash_timeout_ms = config.tools.bash_timeout_ms;
        ctx.sandbox = config.safety.sandbox.to_safety_config();
        ctx.web_search = config.web_search_config();
        let ctx = Arc::new(ctx);

        let skills = Arc::new(SkillRegistry::load(&root));
        let commands = Arc::new(CommandRegistry::load(&root));
        let memory = load_memory(&root);
        let system_prompt = build_system_prompt(&PromptContext {
            root: &root,
            skills: &skills,
            mode: config.safety.mode,
            memory: &memory,
            profile: PromptProfile::parse(&config.agent.prompt_profile),
            sandbox: &ctx.sandbox,
        });

        let mcp = Arc::new(tokio::sync::Mutex::new(manager));
        let mut registry = builtin_registry();
        registry.register(Box::new(LoadSkillTool {
            skills: skills.clone(),
        }));
        registry.register(Box::new(MemoryTool));
        registry.register(Box::new(SpawnSubagentTool {
            provider: provider.clone(),
            ctx: ctx.clone(),
        }));
        register_mcp_tools(&mut registry, mcp.clone());
        let tools = Arc::new(registry);

        let session = Session::new(
            provider.model(),
            config.safety.mode.as_str(),
            &root.to_string_lossy(),
        );
        let budget = Budget::from_config(&config);
        let hooks = Hooks::new(config.hooks.clone(), &root);

        let cancel = ctx.cancel_token();
        Agent {
            config,
            root,
            provider,
            tools,
            ctx,
            skills,
            commands,
            hooks,
            policy,
            system_prompt,
            messages: Vec::new(),
            session,
            budget,
            cancel,
            last_text: String::new(),
            events: None,
            interactive: false,
            approve_all: false,
            always_allow: HashSet::new(),
            mcp,
        }
    }

    /// Emit any MCP connection warnings collected during assembly.
    fn take_warnings(self) -> Agent {
        let warnings = match self.mcp.try_lock() {
            Ok(guard) => guard.warnings.clone(),
            Err(_) => Vec::new(),
        };
        for w in warnings {
            self.emit(AgentEvent::Info(w));
        }
        self
    }

    /// Attach an event channel. `interactive` enables approval prompts and ask_user.
    pub fn attach_events(&mut self, tx: mpsc::UnboundedSender<AgentEvent>, interactive: bool) {
        self.events = Some(tx);
        self.interactive = interactive;
    }

    /// Approve every tool call without prompting (headless `--yes`).
    pub fn set_approve_all(&mut self, yes: bool) {
        self.approve_all = yes;
    }

    pub fn emit(&self, event: AgentEvent) {
        if let Some(tx) = &self.events {
            let _ = tx.send(event);
        }
    }

    pub fn model(&self) -> &str {
        self.provider.model()
    }

    pub fn mode(&self) -> Mode {
        self.policy.mode
    }

    pub fn context_tokens(&self) -> u32 {
        self.config.provider.context_tokens
    }

    pub fn context_used(&self) -> u32 {
        total_tokens(&self.system_prompt, &self.messages)
    }

    pub fn context_pct(&self) -> u8 {
        let window = self.config.provider.context_tokens;
        if window == 0 {
            return 0;
        }
        ((self.context_used() as u64 * 100) / window as u64).min(100) as u8
    }

    pub fn set_mode(&mut self, mode: Mode) {
        self.policy.mode = mode;
        self.config.safety.mode = mode;
        self.refresh_system_prompt();
        self.emit(AgentEvent::Info(format!(
            "mode: {} ({})",
            mode.as_str(),
            mode.description()
        )));
    }

    /// Rebuild the system prompt after memory, skills or mode changes.
    pub fn refresh_system_prompt(&mut self) {
        let memory = load_memory(&self.root);
        self.system_prompt = build_system_prompt(&PromptContext {
            root: &self.root,
            skills: &self.skills,
            mode: self.policy.mode,
            memory: &memory,
            profile: PromptProfile::parse(&self.config.agent.prompt_profile),
            sandbox: &self.ctx.sandbox,
        });
    }

    /// Switch model at runtime by rebuilding the provider from the current config.
    pub fn set_model(&mut self, model: &str) -> Result<(), AgentError> {
        let provider_cfg = ProviderConfig {
            kind: self.config.provider.kind.clone(),
            model: model.to_string(),
            base_url: self.config.provider.base_url.clone(),
            api_key: self.config.api_key(),
        };
        let provider = build_provider(&provider_cfg)?;
        self.config.provider.model = model.to_string();
        self.provider = provider;
        self.session.meta.model = model.to_string();
        Ok(())
    }

    /// Switch provider (and model/endpoint/key) at runtime, rebuilding the
    /// provider client. `api_key` overrides env/credentials for this session,
    /// which is used when a key was just entered in the provider menu.
    pub fn set_provider_section(
        &mut self,
        section: ProviderSection,
        api_key: Option<String>,
    ) -> Result<(), AgentError> {
        let env_name = section.api_key_env_name();
        let key = api_key
            .filter(|k| !k.trim().is_empty())
            .or_else(|| resolve_api_key(&section.kind, &env_name));
        let provider_cfg = ProviderConfig {
            kind: section.kind.clone(),
            model: section.model.clone(),
            base_url: section.base_url.clone(),
            api_key: key,
        };
        let provider = build_provider(&provider_cfg)?;
        self.config.provider = section;
        self.provider = provider;
        self.session.meta.model = self.provider.model().to_string();
        self.emit(AgentEvent::Status {
            model: self.provider.model().to_string(),
            mode: self.mode(),
        });
        Ok(())
    }

    /// Shared handle the UI can use to cancel the current run.
    pub fn cancel_handle(&self) -> Arc<std::sync::Mutex<CancellationToken>> {
        self.ctx.cancel.clone()
    }

    /// Cancel the current run and arm a fresh token for the next prompt.
    pub fn reset_cancel(&mut self) {
        self.cancel = self.ctx.reset_cancel();
    }

    pub fn clear_messages(&mut self) {
        self.messages.clear();
        self.last_text.clear();
    }

    /// Save the current transcript to `.taskcode/sessions/`.
    pub fn save_session(&mut self) -> anyhow::Result<PathBuf> {
        self.session.messages = self.messages.clone();
        self.session.meta.model = self.provider.model().to_string();
        self.session.meta.mode = self.policy.mode.as_str().to_string();
        self.session.save(&self.root)
    }

    /// Resume the latest session (or a specific id) from `.taskcode/sessions/`.
    pub fn resume_session(&mut self, id: Option<&str>) -> anyhow::Result<String> {
        let path = match id {
            Some(id) => Session::path_for(&self.root, id),
            None => Session::latest_path(&self.root)
                .ok_or_else(|| anyhow::anyhow!("no saved sessions in this project"))?,
        };
        let session = Session::load(&path)?;
        let session_id = session.meta.id.clone();
        self.messages = session.messages.clone();
        self.session = session;
        self.last_text = self
            .messages
            .iter()
            .rev()
            .find_map(|m| {
                if m.role == taskcode_llm::Role::Assistant {
                    let t = m.text();
                    if t.trim().is_empty() {
                        None
                    } else {
                        Some(t)
                    }
                } else {
                    None
                }
            })
            .unwrap_or_default();
        Ok(session_id)
    }

    /// Create a `TASKCODE.md` project rules file if it does not exist.
    pub fn init_project_file(&self) -> anyhow::Result<(PathBuf, bool)> {
        let path = self.root.join("TASKCODE.md");
        if path.exists() {
            return Ok((path, false));
        }
        let content = "# TASKCODE.md\n\nProject rules for TASK CODE. Keep this short and concrete.\n\n## Build and test\n\n- `cargo test`\n\n## Conventions\n\n- ...\n";
        std::fs::write(&path, content)?;
        Ok((path, true))
    }

    /// Send a user prompt and run the agent loop until a final answer or a limit.
    pub async fn run_prompt(&mut self, prompt: &str) -> Result<String, AgentError> {
        self.messages.push(Message::user_text(prompt));
        let result = self.run_loop().await;
        let _ = self.save_session();
        match &result {
            Ok(text) => self.emit(AgentEvent::TurnFinished { text: text.clone() }),
            Err(e) => self.emit(AgentEvent::Error(e.to_string())),
        }
        result
    }

    async fn run_loop(&mut self) -> Result<String, AgentError> {
        let mut verify_rounds = 0u32;
        let mut code_changed = false;
        loop {
            if self.cancel.is_cancelled() {
                return Err(AgentError::Cancelled);
            }
            self.budget.check()?;
            if should_compact(self.context_used(), self.config.provider.context_tokens) {
                self.compact_context().await?;
            }
            let mut req = CompletionRequest::new(
                self.provider.model(),
                self.system_prompt.clone(),
                self.messages.clone(),
            );
            req.tools = self.tools.specs();
            req.max_tokens = self.config.provider.max_tokens;
            req.temperature = self.config.provider.temperature;

            let completion = self.stream_with_retry(&req).await?;
            self.budget.record_turn();
            let call_cost = self.budget.record_usage(&completion.usage);
            self.emit(AgentEvent::Usage {
                input_tokens: completion.usage.input_tokens,
                output_tokens: completion.usage.output_tokens,
                call_cost_usd: call_cost,
                total_cost_usd: self.budget.cost_usd,
                context_pct: self.context_pct(),
            });

            let mut blocks: Vec<ContentBlock> = Vec::new();
            if !completion.text.is_empty() {
                blocks.push(ContentBlock::text(completion.text.clone()));
            }
            for call in &completion.tool_calls {
                blocks.push(ContentBlock::ToolUse {
                    id: call.id.clone(),
                    name: call.name.clone(),
                    input: call.input.clone(),
                });
            }
            if blocks.is_empty() {
                blocks.push(ContentBlock::text(""));
            }
            self.messages.push(Message::assistant_blocks(blocks));
            self.last_text = completion.text.clone();
            self.session.messages = self.messages.clone();
            let _ = self.session.save(&self.root);

            if completion.tool_calls.is_empty() {
                if code_changed
                    && self.config.agent.verify_after_edits
                    && verify_rounds < self.config.agent.max_verify_rounds
                {
                    if let Some(failure) = self.run_verification().await {
                        verify_rounds += 1;
                        self.emit(AgentEvent::Info(format!(
                            "verification failed; asking the model to fix it (round {verify_rounds}/{})",
                            self.config.agent.max_verify_rounds
                        )));
                        self.messages.push(Message::user_text(format!(
                            "Automatic verification failed after your edits:\n\n{failure}\n\nFix these problems, then run the checks again. Do not weaken tests."
                        )));
                        continue;
                    }
                }
                if let Some(outcome) = self
                    .hooks
                    .run(
                        HookEvent::Finish,
                        &[("TASKCODE_RESULT", completion.text.as_str())],
                    )
                    .await
                {
                    if !outcome.success {
                        self.emit(AgentEvent::Info(format!(
                            "on_finish hook failed: {}",
                            outcome.output
                        )));
                    }
                }
                return Ok(completion.text);
            }

            let results = self
                .execute_tools(&completion.tool_calls, &mut code_changed)
                .await;
            self.messages.push(Message::user_blocks(results));
            self.session.messages = self.messages.clone();
            let _ = self.session.save(&self.root);
        }
    }

    async fn stream_with_retry(
        &mut self,
        req: &CompletionRequest,
    ) -> Result<Completion, AgentError> {
        let provider = self.provider.clone();
        let mut attempt = 0u32;
        loop {
            let tx = self.events.clone();
            let mut sink = move |ev: StreamEvent| {
                if let StreamEvent::TextDelta(text) = ev {
                    if let Some(tx) = &tx {
                        let _ = tx.send(AgentEvent::TextDelta(text));
                    }
                }
            };
            let cancel = self.cancel.clone();
            let result = tokio::select! {
                r = provider.stream(req, &mut sink) => r,
                _ = cancel.cancelled() => return Err(AgentError::Cancelled),
            };
            match result {
                Ok(completion) => return Ok(completion),
                Err(e) if e.is_retryable() && attempt < 2 => {
                    attempt += 1;
                    let delay_ms = 500u64 * (1u64 << (attempt - 1));
                    self.emit(AgentEvent::Info(format!(
                        "network error: {e}; retrying in {delay_ms} ms (attempt {attempt}/2)"
                    )));
                    tokio::select! {
                        _ = tokio::time::sleep(Duration::from_millis(delay_ms)) => {}
                        _ = self.cancel.cancelled() => return Err(AgentError::Cancelled),
                    }
                }
                Err(e) => return Err(e.into()),
            }
        }
    }

    fn is_parallel_safe(&self, call: &ToolCall) -> bool {
        let Some(tool) = self.tools.get(&call.name) else {
            return false;
        };
        if !tool.parallel_safe() {
            return false;
        }
        let base = tool.permission(&call.input);
        self.policy.decide(&call.name, base, &call.input).0 == Permission::Allow
    }

    async fn execute_tools(
        &mut self,
        calls: &[ToolCall],
        code_changed: &mut bool,
    ) -> Vec<ContentBlock> {
        let hooks_active =
            self.hooks.has_hook(HookEvent::BeforeTool) || self.hooks.has_hook(HookEvent::AfterTool);
        let mut results = Vec::new();
        let mut i = 0usize;
        while i < calls.len() {
            let mut end = i;
            if !hooks_active {
                while end < calls.len() && self.is_parallel_safe(&calls[end]) {
                    end += 1;
                }
            }
            if end > i {
                let group = &calls[i..end];
                for call in group {
                    let file = self.file_change_for(&call.name, &call.input);
                    self.emit(AgentEvent::ToolStarted {
                        name: call.name.clone(),
                        summary: summarize_call(&call.name, &call.input),
                        file,
                    });
                }
                let futs = group.iter().map(|call| {
                    let tools = self.tools.clone();
                    let ctx = self.ctx.clone();
                    let name = call.name.clone();
                    let input = call.input.clone();
                    async move { tools.execute(&name, input, &ctx).await }
                });
                let outputs = join_all(futs).await;
                for (call, out) in group.iter().zip(outputs) {
                    let output = match out {
                        Ok(o) => o,
                        Err(e) => ToolOutput::error(e.to_string()),
                    };
                    results.push(self.finish_tool(call, output, code_changed));
                }
                i = end;
                continue;
            }
            let block = self.execute_one(&calls[i], code_changed).await;
            results.push(block);
            i += 1;
        }
        results
    }

    async fn execute_one(&mut self, call: &ToolCall, code_changed: &mut bool) -> ContentBlock {
        let name = call.name.clone();
        let summary = summarize_call(&name, &call.input);
        let Some(tool) = self.tools.get(&name) else {
            return self.finish_tool(
                call,
                ToolOutput::error(format!("unknown tool `{name}`")),
                code_changed,
            );
        };
        let base = tool.permission(&call.input);
        let (mut perm, reason) = self.policy.decide(&name, base, &call.input);
        if perm == Permission::Ask && (self.approve_all || self.always_allow.contains(&name)) {
            perm = Permission::Allow;
        }
        if perm == Permission::Ask {
            let reason_text = reason.clone();
            match self
                .request_approval(&name, &summary, &call.input, reason)
                .await
            {
                ApprovalDecision::Yes => {}
                ApprovalDecision::Always => {
                    self.always_allow.insert(name.clone());
                }
                ApprovalDecision::No => {
                    let why = reason_text.map(|r| format!(" ({r})")).unwrap_or_default();
                    return self.finish_tool(
                        call,
                        ToolOutput::error(format!(
                            "Permission denied for `{name}` by the user{why}. Do not retry it; ask how to proceed."
                        )),
                        code_changed,
                    );
                }
            }
        } else if perm == Permission::Deny {
            let why = reason.unwrap_or_else(|| "denied by policy".into());
            return self.finish_tool(
                call,
                ToolOutput::error(format!("Permission denied for `{name}`: {why}")),
                code_changed,
            );
        }

        if name == "ask_user" {
            let question = call
                .input
                .get("question")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let output = self.ask_user(&question).await;
            return self.finish_tool(call, output, code_changed);
        }

        let args_json = call.input.to_string();
        if let Some(outcome) = self
            .hooks
            .run(
                HookEvent::BeforeTool,
                &[("TASKCODE_TOOL", &name), ("TASKCODE_ARGS", &args_json)],
            )
            .await
        {
            if !outcome.success {
                return self.finish_tool(
                    call,
                    ToolOutput::error(format!("Blocked by before_tool hook: {}", outcome.output)),
                    code_changed,
                );
            }
        }

        let file = self.file_change_for(&name, &call.input);
        self.emit(AgentEvent::ToolStarted {
            name: name.clone(),
            summary,
            file,
        });
        let output = match self
            .tools
            .execute(&name, call.input.clone(), &self.ctx)
            .await
        {
            Ok(o) => o,
            Err(e) => ToolOutput::error(e.to_string()),
        };
        if let Some(outcome) = self
            .hooks
            .run(
                HookEvent::AfterTool,
                &[
                    ("TASKCODE_TOOL", &name),
                    ("TASKCODE_ARGS", &args_json),
                    ("TASKCODE_RESULT", &output.content),
                ],
            )
            .await
        {
            if !outcome.success {
                self.emit(AgentEvent::Info(format!(
                    "after_tool hook failed: {}",
                    outcome.output
                )));
            }
        }
        self.finish_tool(call, output, code_changed)
    }

    fn finish_tool(
        &mut self,
        call: &ToolCall,
        output: ToolOutput,
        code_changed: &mut bool,
    ) -> ContentBlock {
        if !output.is_error && is_edit_tool(&call.name) {
            *code_changed = true;
        }
        let content = truncate_output(&redact_secrets(&output.content), self.ctx.output_limit);
        self.emit(AgentEvent::ToolFinished {
            name: call.name.clone(),
            output: content.clone(),
            is_error: output.is_error,
        });
        ContentBlock::ToolResult {
            tool_use_id: call.id.clone(),
            content,
            is_error: output.is_error,
        }
    }

    async fn request_approval(
        &mut self,
        tool: &str,
        summary: &str,
        args: &Value,
        reason: Option<String>,
    ) -> ApprovalDecision {
        if self.interactive {
            if let Some(tx) = self.events.clone() {
                let (resp_tx, resp_rx) = oneshot::channel();
                let event = AgentEvent::ApprovalRequest {
                    tool: tool.to_string(),
                    summary: summary.to_string(),
                    args: args.clone(),
                    reason,
                    respond: resp_tx,
                };
                if tx.send(event).is_ok() {
                    return resp_rx.await.unwrap_or(ApprovalDecision::No);
                }
            }
        }
        self.emit(AgentEvent::Info(format!(
            "denied `{tool}`: approval is required but no interactive prompt is available (use --yes to approve in headless mode)"
        )));
        ApprovalDecision::No
    }

    async fn ask_user(&mut self, question: &str) -> ToolOutput {
        if self.interactive {
            if let Some(tx) = self.events.clone() {
                let (resp_tx, resp_rx) = oneshot::channel();
                if tx
                    .send(AgentEvent::UserQuestion {
                        question: question.to_string(),
                        respond: resp_tx,
                    })
                    .is_ok()
                {
                    return match resp_rx.await {
                        Ok(Some(answer)) if !answer.trim().is_empty() => ToolOutput::ok(answer),
                        _ => ToolOutput::error("the user did not answer"),
                    };
                }
            }
        }
        ToolOutput::error(
            "ask_user is not available in headless mode; state your assumption and continue",
        )
    }

    /// Run build/type checks and tests after edits. Returns `None` when everything passes.
    async fn run_verification(&mut self) -> Option<String> {
        let test_cmd = taskcode_tools::misc::detect_test_command(&self.root)?;
        let mut failures = String::new();
        if self.root.join("Cargo.toml").exists() || self.root.join("tsconfig.json").exists() {
            match self
                .tools
                .execute("diagnostics", json!({}), &self.ctx)
                .await
            {
                Ok(out) if out.is_error => {
                    failures.push_str(&format!(
                        "diagnostics failed:\n{}\n",
                        truncate_output(&out.content, 4000)
                    ));
                }
                Ok(_) => {}
                Err(e) => failures.push_str(&format!("diagnostics could not run: {e}\n")),
            }
        }
        if failures.is_empty() {
            match self
                .tools
                .execute("run_tests", json!({"command": test_cmd}), &self.ctx)
                .await
            {
                Ok(out) if out.is_error => {
                    failures.push_str(&format!(
                        "tests failed:\n{}\n",
                        truncate_output(&out.content, 6000)
                    ));
                }
                Ok(_) => {}
                Err(e) => failures.push_str(&format!("tests could not run: {e}\n")),
            }
        }
        if failures.is_empty() {
            self.emit(AgentEvent::Info("verification passed".into()));
            None
        } else {
            Some(failures)
        }
    }

    /// Summarize older messages with the model and replace them with the summary.
    pub async fn compact_context(&mut self) -> Result<(), AgentError> {
        if self.messages.len() < 4 {
            return Ok(());
        }
        let keep = 2usize;
        let split = self.messages.len() - keep;
        let transcript = render_transcript(&self.messages[..split]);
        let total = transcript.chars().count();
        let tail: String = if total > 60_000 {
            transcript.chars().skip(total - 60_000).collect()
        } else {
            transcript
        };
        let req = CompletionRequest::new(
            self.provider.model(),
            "You summarize coding agent conversations. Preserve the user's goal, decisions, files changed and why, commands run and results, open problems and next steps. Be concise and factual.",
            vec![Message::user_text(format!("Summarize this conversation so work can continue:\n\n{tail}"))],
        );
        let mut sink = |_: StreamEvent| {};
        let completion = self.provider.stream(&req, &mut sink).await?;
        self.budget.record_usage(&completion.usage);
        let summary = format!(
            "[Summary of earlier conversation]\n{}",
            completion.text.trim()
        );
        let mut new_messages = vec![Message::user_text(summary)];
        new_messages.extend(self.messages[split..].to_vec());
        self.messages = new_messages;
        self.emit(AgentEvent::Info("compacted conversation context".into()));
        Ok(())
    }
}
