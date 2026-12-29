//! Core agent: config, prompts, context, sessions, budget, hooks, memory,
//! subagents, MCP wiring, the agent loop and loop commands.

pub mod agent;
pub mod budget;
pub mod commands;
pub mod config;
pub mod context;
pub mod extra_tools;
pub mod hooks;
pub mod loops;
pub mod mcp_tools;
pub mod memory;
pub mod prompts;
pub mod session;
pub mod subagent;

pub use agent::{Agent, AgentError, AgentEvent, ApprovalDecision};
pub use commands::{CommandRegistry, CustomCommand};
pub use config::{Config, ProviderSection};
pub use loops::{parse_duration, parse_loop_command, LoopCommand};
pub use session::{Session, SessionMeta, SessionSummary};
