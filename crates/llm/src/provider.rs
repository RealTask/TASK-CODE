use crate::types::{Completion, CompletionRequest, StreamEvent};
use async_trait::async_trait;
use serde_json::Value;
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
        // Custom OpenAI-compatible endpoints default to a widely supported model
        // name; users normally set an explicit model for their server.
        _ => {
            if configured.is_empty() || configured.eq_ignore_ascii_case(DEFAULT_MODEL) {
                "gpt-4o"
            } else {
                configured
            }
        }
    }
    .to_string()
}

/// All provider kinds with built-in defaults, in display order.
pub fn presets() -> &'static [ProviderPreset] {
    PRESETS
}

pub fn build_provider(cfg: &ProviderConfig) -> Result<Arc<dyn Provider>, LlmError> {
    let base_url = cfg.base_url.clone().filter(|u| !u.trim().is_empty());
    let Some(preset) = preset(&cfg.kind) else {
        // Any named provider with an explicit base URL speaks the OpenAI API.
        // This is how custom endpoints (vLLM, LM Studio, llama.cpp, gateways)
        // are configured from `/provider` or `[providers.<name>]`.
        let Some(base) = base_url else {
            return Err(LlmError::Config(format!(
                "unknown provider `{}`: use a built-in provider or set base_url for an OpenAI-compatible endpoint (built-in: {})",
                cfg.kind,
                presets()
                    .iter()
                    .map(|p| p.kind)
                    .collect::<Vec<_>>()
                    .join(", ")
            )));
        };
        let key = cfg
            .api_key
            .clone()
            .filter(|k| !k.trim().is_empty())
            .unwrap_or_default();
        return Ok(Arc::new(
            crate::OpenAiProvider::new(key, cfg.model.clone(), Some(base))?
                .with_api_model(api_model(&cfg.kind, &cfg.model)),
        ));
    };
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

/// Probe a provider endpoint without running a completion. Returns a short
/// human-readable summary of the connection and discovered models.
pub async fn test_connection(cfg: &ProviderConfig) -> Result<String, LlmError> {
    let client = http_client()?;
    let base_url = cfg.base_url.clone().filter(|u| !u.trim().is_empty());
    let preset = preset(&cfg.kind);
    let style = match preset {
        Some(p) => p.api_style,
        None if base_url.is_some() => ApiStyle::OpenAi,
        None => {
            return Err(LlmError::Config(format!(
                "unknown provider `{}`: set a base URL to test a custom OpenAI-compatible endpoint",
                cfg.kind
            )))
        }
    };
    let key = cfg
        .api_key
        .clone()
        .filter(|k| !k.trim().is_empty())
        .unwrap_or_default();
    match style {
        ApiStyle::Mock => Ok("mock provider is ready (no network call)".into()),
        ApiStyle::Anthropic => {
            let base = base_url
                .unwrap_or_else(|| preset.map(|p| p.base_url.to_string()).unwrap_or_default());
            if key.is_empty() {
                return Err(LlmError::Config(
                    "missing Anthropic API key: enter a key or set ANTHROPIC_API_KEY".into(),
                ));
            }
            let url = format!("{}/v1/models", base.trim_end_matches('/'));
            let resp = client
                .get(&url)
                .header("x-api-key", &key)
                .header("anthropic-version", "2023-06-01")
                .send()
                .await
                .map_err(|e| LlmError::Network(e.to_string()))?;
            summarize_models(resp, false).await
        }
        ApiStyle::OpenAi | ApiStyle::Ollama => {
            if let Some(p) = preset {
                if p.requires_key && key.is_empty() {
                    return Err(LlmError::Config(format!(
                        "missing {} API key (set {} or enter a key)",
                        p.kind, p.api_key_env
                    )));
                }
            }
            let base = base_url
                .unwrap_or_else(|| preset.map(|p| p.base_url.to_string()).unwrap_or_default());
            let base = base.trim_end_matches('/');
            let url = format!("{base}/models");
            let mut req = client.get(&url);
            if !key.is_empty() {
                req = req.bearer_auth(&key);
            }
            let resp = req
                .send()
                .await
                .map_err(|e| LlmError::Network(e.to_string()))?;
            if style == ApiStyle::Ollama && resp.status().as_u16() == 404 {
                // Older Ollama servers only expose the native /api/tags endpoint.
                let root = base.trim_end_matches("/v1");
                let url = format!("{root}/api/tags");
                let resp = client
                    .get(&url)
                    .send()
                    .await
                    .map_err(|e| LlmError::Network(e.to_string()))?;
                return summarize_models(resp, true).await;
            }
            summarize_models(resp, false).await
        }
    }
}

async fn summarize_models(resp: reqwest::Response, ollama_tags: bool) -> Result<String, LlmError> {
    let status = resp.status();
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        let message = serde_json::from_str::<Value>(&body)
            .ok()
            .and_then(|v| {
                v.pointer("/error/message")
                    .and_then(|m| m.as_str())
                    .map(String::from)
            })
            .unwrap_or_else(|| body.chars().take(200).collect());
        return Err(LlmError::Api {
            status: status.as_u16(),
            message,
        });
    }
    let body = resp
        .text()
        .await
        .map_err(|e| LlmError::Network(e.to_string()))?;
    let value: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
    let ids: Vec<String> = if ollama_tags {
        value
            .get("models")
            .and_then(|m| m.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|m| m.get("name").and_then(|n| n.as_str()).map(String::from))
                    .collect()
            })
            .unwrap_or_default()
    } else {
        value
            .get("data")
            .and_then(|d| d.as_array())
            .or_else(|| value.get("models").and_then(|d| d.as_array()))
            .map(|arr| {
                arr.iter()
                    .filter_map(|m| {
                        m.get("id")
                            .or_else(|| m.get("name"))
                            .and_then(|n| n.as_str())
                            .map(String::from)
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    if ids.is_empty() {
        Ok("connected · endpoint reachable".into())
    } else {
        let sample: Vec<&str> = ids.iter().take(3).map(|s| s.as_str()).collect();
        Ok(format!(
            "connected · {} model(s) · {}",
            ids.len(),
            sample.join(", ")
        ))
    }
}

pub fn http_client() -> Result<reqwest::Client, LlmError> {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(600))
        .build()
        .map_err(|e| LlmError::Config(format!("could not build HTTP client: {e}")))
}

/// Placeholder provider used by the interactive TUI when the active provider
/// is not configured yet. It lets the UI open so the user can pick a provider
/// from the `/provider` manager; any completion attempt returns `reason`.
pub struct UnconfiguredProvider {
    model: String,
    reason: String,
}

impl UnconfiguredProvider {
    pub fn new(model: impl Into<String>, reason: impl Into<String>) -> Self {
        Self {
            model: model.into(),
            reason: reason.into(),
        }
    }
}

#[async_trait]
impl Provider for UnconfiguredProvider {
    fn name(&self) -> &str {
        "unconfigured"
    }

    fn model(&self) -> &str {
        &self.model
    }

    async fn stream(
        &self,
        _req: &CompletionRequest,
        _sink: &mut (dyn FnMut(StreamEvent) + Send),
    ) -> Result<Completion, LlmError> {
        Err(LlmError::Config(self.reason.clone()))
    }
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

    #[test]
    fn custom_openai_compatible_provider_builds_with_base_url() {
        let provider = build_provider(&ProviderConfig {
            kind: "my-vllm".into(),
            model: "qwen2.5-coder".into(),
            base_url: Some("http://localhost:8000/v1".into()),
            api_key: None,
        })
        .expect("custom openai-compatible endpoint should build without a key");
        assert_eq!(provider.name(), "openai");
        assert_eq!(provider.model(), "qwen2.5-coder");
        assert_eq!(api_model("my-vllm", DEFAULT_MODEL), "gpt-4o");
    }

    #[test]
    fn custom_provider_without_base_url_is_rejected() {
        let err = build_provider(&ProviderConfig {
            kind: "my-vllm".into(),
            model: "qwen2.5-coder".into(),
            base_url: None,
            api_key: None,
        })
        .err()
        .expect("custom provider needs base_url");
        assert!(err.to_string().contains("base_url"));
    }

    #[tokio::test]
    async fn test_connection_mock_succeeds() {
        let msg = test_connection(&ProviderConfig {
            kind: "mock".into(),
            model: "mock-model".into(),
            base_url: None,
            api_key: None,
        })
        .await
        .expect("mock test_connection");
        assert!(msg.contains("mock"));
    }
}
