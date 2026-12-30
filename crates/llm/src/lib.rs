//! LLM providers with streaming: Anthropic, any OpenAI-compatible API, Ollama,
//! and a scripted mock provider used by tests.

pub mod anthropic;
pub mod mock;
pub mod ollama;
pub mod openai;
pub mod provider;
pub mod stream;
pub mod types;

pub use anthropic::AnthropicProvider;
pub use mock::MockProvider;
pub use ollama::OllamaProvider;
pub use openai::OpenAiProvider;
pub use provider::{
    api_model, build_provider, preset, presets, test_connection, ApiStyle, LlmError, Provider,
    ProviderConfig, ProviderPreset, UnconfiguredProvider, DEFAULT_MODEL,
};
pub use types::{
    estimate_tokens, Completion, CompletionRequest, ContentBlock, Message, Role, StopReason,
    StreamEvent, ToolCall, ToolSpec, Usage,
};
