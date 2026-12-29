use crate::{Tool, ToolContext, ToolError, ToolResult};
use serde_json::Value;
use std::collections::BTreeMap;
use taskcode_llm::ToolSpec;

#[derive(Default)]
pub struct ToolRegistry {
    tools: BTreeMap<String, Box<dyn Tool>>,
}

impl ToolRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, tool: Box<dyn Tool>) {
        self.tools.insert(tool.name().to_string(), tool);
    }

    pub fn get(&self, name: &str) -> Option<&dyn Tool> {
        self.tools.get(name).map(|b| b.as_ref())
    }

    pub fn names(&self) -> Vec<String> {
        self.tools.keys().cloned().collect()
    }

    pub fn len(&self) -> usize {
        self.tools.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tools.is_empty()
    }

    pub fn specs(&self) -> Vec<ToolSpec> {
        self.tools
            .values()
            .map(|t| ToolSpec {
                name: t.name().to_string(),
                description: t.description().to_string(),
                input_schema: t.schema(),
            })
            .collect()
    }

    pub async fn execute(&self, name: &str, args: Value, ctx: &ToolContext) -> ToolResult {
        let Some(tool) = self.get(name) else {
            return Err(ToolError::msg(format!("unknown tool `{name}`")));
        };
        tool.run(args, ctx).await
    }
}

impl ToolRegistry {
    /// Tool specs as JSON values (used by tests and MCP adapters).
    pub fn schema_of(&self, name: &str) -> Option<Value> {
        self.get(name).map(|t| t.schema())
    }
}
