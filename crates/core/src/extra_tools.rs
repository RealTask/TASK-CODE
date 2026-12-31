//! Tools that need core state: skills, memory and subagents.

use crate::memory;
use crate::subagent;
use async_trait::async_trait;
use serde_json::{Map, Value};
use std::sync::Arc;
use taskcode_llm::Provider;
use taskcode_safety::Permission;
use taskcode_skills::SkillRegistry;
use taskcode_tools::{
    object_schema, prop, req_str, Tool, ToolContext, ToolError, ToolOutput, ToolResult,
};

pub struct LoadSkillTool {
    pub skills: Arc<SkillRegistry>,
}

#[async_trait]
impl Tool for LoadSkillTool {
    fn name(&self) -> &'static str {
        "load_skill"
    }

    fn description(&self) -> &'static str {
        "Load the full instructions of a skill by name. The system prompt lists available \
         skills with one-line descriptions; call this when a task matches one, then follow the \
         skill's workflow and rules. Loading a skill does not change permissions or tools."
    }

    fn schema(&self) -> Value {
        let mut props = Map::new();
        props.insert("name".into(), prop("string", "Skill name"));
        object_schema(props, &["name"])
    }

    fn permission(&self, _args: &Value) -> Permission {
        Permission::Allow
    }

    async fn run(&self, args: Value, _ctx: &ToolContext) -> ToolResult {
        let name = req_str(&args, "name")?;
        match self.skills.render(name) {
            Some(text) => Ok(ToolOutput::ok(text)),
            None => {
                let names: Vec<String> =
                    self.skills.list().iter().map(|s| s.name.clone()).collect();
                Err(ToolError::msg(format!(
                    "unknown skill `{name}`. Available: {}",
                    names.join(", ")
                )))
            }
        }
    }
}

pub struct MemoryTool;

#[async_trait]
impl Tool for MemoryTool {
    fn name(&self) -> &'static str {
        "memory"
    }

    fn description(&self) -> &'static str {
        "Manage durable project notes stored in `.taskcode/memory.md` and injected into future \
         sessions. Actions: `add` (with `content`) for stable facts such as build commands, \
         conventions and architectural decisions; `list` to read them; `clear` to remove them. \
         Do not store transient state, secrets or information already obvious from the code."
    }

    fn schema(&self) -> Value {
        let mut props = Map::new();
        props.insert(
            "action".into(),
            serde_json::json!({"type": "string", "enum": ["add", "list", "clear"]}),
        );
        props.insert(
            "content".into(),
            prop("string", "Note to add (required for `add`)"),
        );
        object_schema(props, &["action"])
    }

    fn permission(&self, _args: &Value) -> Permission {
        Permission::Ask
    }

    async fn run(&self, args: Value, ctx: &ToolContext) -> ToolResult {
        let action = req_str(&args, "action")?;
        match action {
            "add" => {
                let content = req_str(&args, "content")?;
                memory::append_memory(&ctx.root, content).map_err(ToolError::from)?;
                Ok(ToolOutput::ok("Memory updated."))
            }
            "list" => {
                let mem = memory::load_memory(&ctx.root);
                Ok(ToolOutput::ok(if mem.is_empty() {
                    "(memory is empty)".into()
                } else {
                    mem
                }))
            }
            "clear" => {
                memory::clear_memory(&ctx.root).map_err(ToolError::from)?;
                Ok(ToolOutput::ok("Memory cleared."))
            }
            other => Err(ToolError::msg(format!("unknown memory action `{other}`"))),
        }
    }
}

pub struct SpawnSubagentTool {
    pub provider: Arc<dyn Provider>,
    pub ctx: Arc<ToolContext>,
}

#[async_trait]
impl Tool for SpawnSubagentTool {
    fn name(&self) -> &'static str {
        "spawn_subagent"
    }

    fn description(&self) -> &'static str {
        "Run a read-only research subagent with its own context window to investigate a \
         question, explore a large area, or review code without cluttering this conversation. \
         Give it a specific prompt with the files or questions to focus on and what to report \
         back. It cannot edit files or run commands. Use it for independent parallel \
         investigation, not for changes you can make directly."
    }

    fn schema(&self) -> Value {
        let mut props = Map::new();
        props.insert("prompt".into(), prop("string", "Task for the subagent"));
        props.insert(
            "max_turns".into(),
            prop("integer", "Maximum turns for the subagent (default 8)"),
        );
        object_schema(props, &["prompt"])
    }

    fn permission(&self, _args: &Value) -> Permission {
        Permission::Ask
    }

    fn parallel_safe(&self) -> bool {
        false
    }

    async fn run(&self, args: Value, _ctx: &ToolContext) -> ToolResult {
        let prompt = req_str(&args, "prompt")?;
        let max_turns = args
            .get("max_turns")
            .and_then(|v| v.as_u64())
            .unwrap_or(8)
            .clamp(1, 20) as u32;
        match subagent::run_subagent(self.provider.clone(), self.ctx.clone(), prompt, max_turns)
            .await
        {
            Ok(text) => Ok(ToolOutput::ok(text)),
            Err(e) => Ok(ToolOutput::error(format!("subagent failed: {e}"))),
        }
    }
}
