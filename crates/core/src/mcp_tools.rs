use crate::config::McpServerSection;
use async_trait::async_trait;
use serde_json::Value;
use std::sync::Arc;
use taskcode_mcp::{McpClient, McpServerConfig, McpToolInfo};
use taskcode_safety::Permission;
use taskcode_tools::{object_schema, Tool, ToolContext, ToolRegistry, ToolResult};
use tokio::sync::Mutex;

/// All connected MCP servers. Tool calls are serialized per client.
pub struct McpManager {
    clients: Vec<McpClient>,
    pub warnings: Vec<String>,
}

impl McpManager {
    pub fn empty() -> McpManager {
        McpManager {
            clients: Vec::new(),
            warnings: Vec::new(),
        }
    }

    pub async fn connect_all(configs: &[McpServerSection]) -> McpManager {
        let mut clients = Vec::new();
        let mut warnings = Vec::new();
        for cfg in configs {
            let server_cfg = McpServerConfig {
                name: cfg.name.clone(),
                command: cfg.command.clone(),
                args: cfg.args.clone(),
                env: cfg.env.clone(),
            };
            match McpClient::connect(&server_cfg).await {
                Ok(client) => {
                    tracing::info!(server = %cfg.name, tools = client.tools.len(), "connected MCP server");
                    clients.push(client);
                }
                Err(e) => warnings.push(format!("MCP server `{}` unavailable: {e:#}", cfg.name)),
            }
        }
        McpManager { clients, warnings }
    }

    pub fn is_empty(&self) -> bool {
        self.clients.is_empty()
    }

    pub fn server_count(&self) -> usize {
        self.clients.len()
    }

    pub fn tool_count(&self) -> usize {
        self.clients.iter().map(|c| c.tools.len()).sum()
    }

    /// (server name, tool info) for every tool exposed by connected servers.
    pub fn tools(&self) -> Vec<(String, McpToolInfo)> {
        let mut out = Vec::new();
        for client in &self.clients {
            for tool in &client.tools {
                out.push((client.name.clone(), tool.clone()));
            }
        }
        out
    }

    pub async fn call(&mut self, server: &str, tool: &str, args: Value) -> Result<String, String> {
        let client = self
            .clients
            .iter_mut()
            .find(|c| c.name == server)
            .ok_or_else(|| format!("MCP server `{server}` is not connected"))?;
        client
            .call_tool(tool, args)
            .await
            .map_err(|e| format!("{e:#}"))
    }
}

/// Adapter that exposes an MCP tool as a regular TASK CODE tool named
/// `mcp__<server>__<tool>`.
pub struct McpToolAdapter {
    full_name: &'static str,
    server: String,
    tool: String,
    description: &'static str,
    schema: Value,
    manager: Arc<Mutex<McpManager>>,
}

#[async_trait]
impl Tool for McpToolAdapter {
    fn name(&self) -> &'static str {
        self.full_name
    }

    fn description(&self) -> &'static str {
        self.description
    }

    fn schema(&self) -> Value {
        self.schema.clone()
    }

    fn permission(&self, _args: &Value) -> Permission {
        Permission::Ask
    }

    fn parallel_safe(&self) -> bool {
        false
    }

    async fn run(&self, args: Value, _ctx: &ToolContext) -> ToolResult {
        let mut manager = self.manager.lock().await;
        match manager.call(&self.server, &self.tool, args).await {
            Ok(text) => Ok(taskcode_tools::ToolOutput::ok(text)),
            Err(e) => Ok(taskcode_tools::ToolOutput::error(format!(
                "MCP tool `{}` failed: {e}",
                self.tool
            ))),
        }
    }
}

/// Register every MCP tool on `registry` using a shared manager.
pub fn register_mcp_tools(registry: &mut ToolRegistry, manager: Arc<Mutex<McpManager>>) {
    let tools = match manager.try_lock() {
        Ok(m) => m.tools(),
        Err(_) => return,
    };
    for (server, info) in tools {
        let full_name: &'static str =
            Box::leak(format!("mcp__{}__{}", server, info.name).into_boxed_str());
        let description: &'static str = Box::leak(
            if info.description.is_empty() {
                format!("MCP tool `{}` from server `{}`", info.name, server)
            } else {
                format!("[MCP {}] {}", server, info.description)
            }
            .into_boxed_str(),
        );
        let schema = if info.input_schema.get("type").is_some() {
            info.input_schema.clone()
        } else {
            object_schema(serde_json::Map::new(), &[])
        };
        registry.register(Box::new(McpToolAdapter {
            full_name,
            server: server.clone(),
            tool: info.name.clone(),
            description,
            schema,
            manager: manager.clone(),
        }));
    }
}
