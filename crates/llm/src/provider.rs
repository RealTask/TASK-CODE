use crate::types::{Completion, CompletionRequest, StreamEvent};
use async_trait::async_trait;
use std::sync::Arc;
use std::time::Duration;

#[derive(Debug, thiserror::Error)]
pub enum LlmError {
    #[error("network error: {0}")]
    Network(String),
    #[error("API error ({status}): {message}")]
    Api { status: u16, message: String },
    #[error("could not parse response: {0}")]
    Parse(String),
    #[error("configuration error: {0}")]
    Config(String),
}

impl LlmError {
    pub fn is_retryable(&self) -> bool {
        match self {
            LlmError::Network(_) => true,
            LlmError::Api { status, .. } => *status == 429 || *status >= 500,
            _ => false,
        }
    }
}

#[async_trait]
pub trait Provider: Send + Sync {
    fn name(&self) -> &str;
    fn model(&self) -> &str;
    /// Stream a completion, invoking `sink` for each event, and return the assembled result.
    async fn stream(
        &self,
        req: &CompletionRequest,
        sink: &mut (dyn FnMut(StreamEvent) + Send),
    ) -> Result<Completion, LlmError>;
}

#[derive(Clone, Debug)]
pub struct ProviderConfig {
    /// `anthropic`, `openai`, `ollama`, or `mock`.
    pub kind: String,
    pub model: String,
    pub base_url: Option<String>,
    pub api_key: Option<String>,
}

pub fn build_provider(cfg: &ProviderConfig) -> Result<Arc<dyn Provider>, LlmError> {
    let kind = cfg.kind.to_ascii_lowercase();
    match kind.as_str() {
        "anthropic" => {
            let key = cfg.api_key.clone().ok_or_else(|| {
                LlmError::Config(
                    "missing Anthropic API key (set ANTHROPIC_API_KEY or provider.api_key_env)"
                        .into(),
                )
            })?;
            Ok(Arc::new(crate::AnthropicProvider::new(
                key,
                cfg.model.clone(),
                cfg.base_url.clone(),
            )?))
        }
        "openai" | "openai-compatible" | "openrouter" | "deepseek" | "groq" => {
            let key = cfg.api_key.clone().ok_or_else(|| LlmError::Config("missing OpenAI-compatible API key (set OPENAI_API_KEY or provider.api_key_env)".into()))?;
            Ok(Arc::new(crate::OpenAiProvider::new(
                key,
                cfg.model.clone(),
                cfg.base_url.clone(),
            )?))
        }
        "ollama" => Ok(Arc::new(crate::OllamaProvider::new(
            cfg.model.clone(),
            cfg.base_url.clone(),
        )?)),
        "mock" => Ok(Arc::new(crate::MockProvider::new(cfg.model.clone()))),
        other => Err(LlmError::Config(format!("unknown provider kind `{other}`"))),
    }
}

pub fn http_client() -> Result<reqwest::Client, LlmError> {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(600))
        .build()
        .map_err(|e| LlmError::Config(format!("could not build HTTP client: {e}")))
}
