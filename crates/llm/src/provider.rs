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
    /// Provider kind, for example `anthropic`, `openai`, `openrouter`, `deepseek`,
    /// `gemini`, `ollama`, or `mock`.
    pub kind: String,
    pub model: String,
    pub base_url: Option<String>,
    pub api_key: Option<String>,
}

/// Wire protocol spoken by a provider.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApiStyle {
    Anthropic,
    OpenAi,
    Ollama,
    Mock,
}

/// Built-in defaults for a provider kind: base URL, API key environment variable
/// and wire protocol. `base_url` in the user config always wins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProviderPreset {
    /// Canonical provider kind.
    pub kind: &'static str,
    /// Default API base URL (empty for `mock`).
    pub base_url: &'static str,
    /// Default environment variable holding the API key.
    pub api_key_env: &'static str,
    /// Whether an API key is required.
    pub requires_key: bool,
    /// Wire protocol to use.
    pub api_style: ApiStyle,
}

const PRESETS: &[ProviderPreset] = &[
    ProviderPreset {
        kind: "anthropic",
        base_url: "https://api.anthropic.com",
        api_key_env: "ANTHROPIC_API_KEY",
        requires_key: true,
        api_style: ApiStyle::Anthropic,
    },
    ProviderPreset {
        kind: "openai",
        base_url: "https://api.openai.com/v1",
        api_key_env: "OPENAI_API_KEY",
        requires_key: true,
        api_style: ApiStyle::OpenAi,
    },
    ProviderPreset {
        kind: "openrouter",
        base_url: "https://openrouter.ai/api/v1",
        api_key_env: "OPENROUTER_API_KEY",
        requires_key: true,
        api_style: ApiStyle::OpenAi,
    },
    ProviderPreset {
        kind: "deepseek",
        base_url: "https://api.deepseek.com/v1",
        api_key_env: "DEEPSEEK_API_KEY",
        requires_key: true,
        api_style: ApiStyle::OpenAi,
    },
    ProviderPreset {
        kind: "groq",
        base_url: "https://api.groq.com/openai/v1",
        api_key_env: "GROQ_API_KEY",
        requires_key: true,
        api_style: ApiStyle::OpenAi,
    },
    ProviderPreset {
        kind: "gemini",
        base_url: "https://generativelanguage.googleapis.com/v1beta/openai",
        api_key_env: "GEMINI_API_KEY",
        requires_key: true,
        api_style: ApiStyle::OpenAi,
    },
    ProviderPreset {
        kind: "mistral",
        base_url: "https://api.mistral.ai/v1",
        api_key_env: "MISTRAL_API_KEY",
        requires_key: true,
        api_style: ApiStyle::OpenAi,
    },
    ProviderPreset {
        kind: "xai",
        base_url: "https://api.x.ai/v1",
        api_key_env: "XAI_API_KEY",
        requires_key: true,
        api_style: ApiStyle::OpenAi,
    },
    ProviderPreset {
        kind: "together",
        base_url: "https://api.together.xyz/v1",
        api_key_env: "TOGETHER_API_KEY",
        requires_key: true,
        api_style: ApiStyle::OpenAi,
    },
    ProviderPreset {
        kind: "fireworks",
        base_url: "https://api.fireworks.ai/inference/v1",
        api_key_env: "FIREWORKS_API_KEY",
        requires_key: true,
        api_style: ApiStyle::OpenAi,
    },
    ProviderPreset {
        kind: "perplexity",
        base_url: "https://api.perplexity.ai",
        api_key_env: "PERPLEXITY_API_KEY",
        requires_key: true,
        api_style: ApiStyle::OpenAi,
    },
    ProviderPreset {
        kind: "cerebras",
        base_url: "https://api.cerebras.ai/v1",
        api_key_env: "CEREBRAS_API_KEY",
        requires_key: true,
        api_style: ApiStyle::OpenAi,
    },
    ProviderPreset {
        kind: "ollama",
        base_url: "http://localhost:11434/v1",
        api_key_env: "OLLAMA_API_KEY",
        requires_key: false,
        api_style: ApiStyle::Ollama,
    },
    ProviderPreset {
        kind: "mock",
        base_url: "",
        api_key_env: "TASKCODE_API_KEY",
        requires_key: false,
        api_style: ApiStyle::Mock,
    },
];

/// Neutral model alias shown in the UI and config; each provider resolves it
/// to its own default model identifier when sending API requests.
pub const DEFAULT_MODEL: &str = "taskcode-default";

/// Look up built-in defaults for a provider kind. `openai-compatible` is an
/// alias for `openai` (with `base_url` set by the user).
pub fn preset(kind: &str) -> Option<ProviderPreset> {
    let normalized = kind.trim().to_ascii_lowercase();
    let normalized = match normalized.as_str() {
        "openai-compatible" | "openai_compatible" => "openai",
        "google" => "gemini",
        "grok" => "xai",
        other => other,
    };
    PRESETS.iter().find(|p| p.kind == normalized).copied()
}

/// Resolve the model identifier sent to the provider API. A configured model
/// of `taskcode-default` (or an empty value) selects that provider's default
/// model; any explicit model name is passed through unchanged.
pub fn api_model(kind: &str, model: &str) -> String {
    let configured = model.trim();
    if !configured.is_empty() && !configured.eq_ignore_ascii_case(DEFAULT_MODEL) {
        return configured.to_string();
    }
    let provider = preset(kind).map(|p| p.kind).unwrap_or(kind);
    match provider {
        "anthropic" => "claude-sonnet-4-5",
        "openai" | "openrouter" | "together" | "fireworks" | "perplexity" | "cerebras" => "gpt-4o",
        "deepseek" => "deepseek-chat",
        "groq" => "llama-3.3-70b-versatile",
        "gemini" => "gemini-2.5-pro",
        "mistral" => "mistral-large-latest",
        "xai" => "grok-3",
        "ollama" => "llama3.2",
        _ => configured,
    }
    .to_string()
}

/// All provider kinds with built-in defaults, in display order.
pub fn presets() -> &'static [ProviderPreset] {
    PRESETS
}

pub fn build_provider(cfg: &ProviderConfig) -> Result<Arc<dyn Provider>, LlmError> {
    let Some(preset) = preset(&cfg.kind) else {
        return Err(LlmError::Config(format!(
            "unknown provider kind `{}` (supported: {})",
            cfg.kind,
            presets()
                .iter()
                .map(|p| p.kind)
                .collect::<Vec<_>>()
                .join(", ")
        )));
    };
    let base_url = cfg.base_url.clone().filter(|u| !u.trim().is_empty());
    match preset.api_style {
        ApiStyle::Anthropic => {
            let key = cfg
                .api_key
                .clone()
                .filter(|k| !k.trim().is_empty())
                .ok_or_else(|| {
                    LlmError::Config(format!(
                        "missing Anthropic API key (set {} or provider.api_key_env)",
                        preset.api_key_env
                    ))
                })?;
            Ok(Arc::new(crate::AnthropicProvider::new(
                key,
                cfg.model.clone(),
                base_url,
            )?))
        }
        ApiStyle::OpenAi => {
            let key = cfg
                .api_key
                .clone()
                .filter(|k| !k.trim().is_empty())
                .ok_or_else(|| {
                    LlmError::Config(format!(
                        "missing {} API key (set {} or provider.api_key_env)",
                        preset.kind, preset.api_key_env
                    ))
                })?;
            let base = base_url.unwrap_or_else(|| preset.base_url.to_string());
            Ok(Arc::new(
                crate::OpenAiProvider::new(key, cfg.model.clone(), Some(base))?
                    .with_api_model(api_model(preset.kind, &cfg.model)),
            ))
        }
        ApiStyle::Ollama => Ok(Arc::new(crate::OllamaProvider::new(
            cfg.model.clone(),
            base_url,
        )?)),
        ApiStyle::Mock => Ok(Arc::new(crate::MockProvider::new(cfg.model.clone()))),
    }
}

pub fn http_client() -> Result<reqwest::Client, LlmError> {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(600))
        .build()
        .map_err(|e| LlmError::Config(format!("could not build HTTP client: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_have_distinct_kinds_and_urls() {
        let mut kinds: Vec<&str> = presets().iter().map(|p| p.kind).collect();
        kinds.sort_unstable();
        let before = kinds.len();
        kinds.dedup();
        assert_eq!(kinds.len(), before, "provider kinds must be unique");
        for p in presets() {
            assert!(!p.api_key_env.is_empty(), "{} needs an env name", p.kind);
            if p.api_style != ApiStyle::Mock {
                assert!(
                    p.base_url.starts_with("http"),
                    "{} needs an http base url",
                    p.kind
                );
            }
        }
    }

    #[test]
    fn aliases_resolve_to_presets() {
        assert_eq!(preset("openai-compatible").unwrap().kind, "openai");
        assert_eq!(preset("google").unwrap().kind, "gemini");
        assert_eq!(preset("grok").unwrap().kind, "xai");
        assert_eq!(
            preset("DEEPSEEK").unwrap().base_url,
            "https://api.deepseek.com/v1"
        );
        assert!(preset("does-not-exist").is_none());
    }

    #[test]
    fn default_model_alias_resolves_per_provider() {
        assert_eq!(api_model("anthropic", DEFAULT_MODEL), "claude-sonnet-4-5");
        assert_eq!(api_model("openai", ""), "gpt-4o");
        assert_eq!(api_model("deepseek", DEFAULT_MODEL), "deepseek-chat");
        assert_eq!(api_model("openai", "gpt-4.1-mini"), "gpt-4.1-mini");
    }

    #[test]
    fn openai_compatible_provider_uses_preset_base_url() {
        let provider = build_provider(&ProviderConfig {
            kind: "deepseek".into(),
            model: "deepseek-chat".into(),
            base_url: None,
            api_key: Some("test-key".into()),
        })
        .expect("deepseek preset should build");
        assert_eq!(provider.name(), "openai");
    }

    #[test]
    fn missing_key_is_a_config_error() {
        let err = build_provider(&ProviderConfig {
            kind: "gemini".into(),
            model: "gemini-2.5-flash".into(),
            base_url: None,
            api_key: None,
        })
        .err()
        .expect("missing key must fail");
        assert!(err.to_string().contains("GEMINI_API_KEY"));
    }
}
