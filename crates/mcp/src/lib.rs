//! Minimal MCP (Model Context Protocol) client over stdio: initialize,
//! tools/list and tools/call using newline-delimited JSON-RPC 2.0.

pub mod client;

pub use client::{McpClient, McpServerConfig, McpToolInfo};
