//! Provider catalog, form persistence and `/provider` helpers shared by the
//! TUI menu, slash commands and the `taskcode provider` CLI.

use anyhow::{Context, Result};
use std::collections::BTreeSet;
use std::path::Path;
use taskcode_core::config::{
    api_key_source, resolve_api_key, save_api_key, save_provider, Config, ConfigScope,
    ProviderSection,
};
use taskcode_llm::{ApiStyle, ProviderConfig};
use taskcode_tui::{ProviderEntry, ProviderFormData};

use crate::args::ProviderCmd;

fn canonical(kind: &str) -> String {
    let lowered = kind.trim().to_ascii_lowercase();
    taskcode_llm::preset(&lowered)
        .map(|p| p.kind.to_string())
        .unwrap_or(lowered)
}

fn preset_label(kind: &str) -> String {
    match kind {
        "anthropic" => "Anthropic (Claude)",
        "openai" => "OpenAI",
        "openrouter" => "OpenRouter",
        "deepseek" => "DeepSeek",
        "groq" => "Groq",
        "gemini" => "Google Gemini",
        "mistral" => "Mistral",
        "xai" => "xAI (Grok)",
        "together" => "Together AI",
        "fireworks" => "Fireworks AI",
        "perplexity" => "Perplexity",
        "cerebras" => "Cerebras",
        "ollama" => "Ollama (local)",
        "mock" => "Mock (offline testing)",
        other => other,
    }
    .to_string()
}

fn preset_description(kind: &str) -> &'static str {
    match kind {
        "anthropic" => "Claude models through the native Anthropic Messages API.",
        "openai" => "GPT models and any OpenAI-compatible endpoint.",
        "openrouter" => "One API key for many models hosted on OpenRouter.",
        "deepseek" => "DeepSeek chat and reasoner models.",
        "groq" => "Fast inference for open models on Groq.",
        "gemini" => "Google Gemini models via the OpenAI-compatible API.",
        "mistral" => "Mistral AI models.",
        "xai" => "Grok models from xAI.",
        "together" => "Open models hosted on Together AI.",
        "fireworks" => "Open models hosted on Fireworks AI.",
        "perplexity" => "Perplexity models and search-augmented endpoints.",
        "cerebras" => "Ultra-fast inference on Cerebras hardware.",
        "ollama" => "Local models served by Ollama on this machine.",
        "mock" => "Deterministic offline provider used by tests.",
        _ => "OpenAI-compatible provider.",
    }
}

fn api_style_label(style: ApiStyle) -> &'static str {
    match style {
        ApiStyle::Anthropic => "anthropic",
        ApiStyle::OpenAi => "openai",
        ApiStyle::Ollama => "ollama",
        ApiStyle::Mock => "mock",
    }
}

/// Sensible defaults (context window, input cost, output cost) per preset.
fn preset_defaults(kind: &str) -> (u32, f64, f64) {
    match kind {
        "anthropic" => (200_000, 3.0, 15.0),
        "openai" => (128_000, 2.5, 10.0),
        "openrouter" => (128_000, 0.0, 0.0),
        "deepseek" => (64_000, 0.27, 1.1),
        "groq" => (128_000, 0.59, 0.79),
        "gemini" => (1_000_000, 1.25, 10.0),
        "mistral" => (128_000, 2.0, 6.0),
        "xai" => (131_072, 3.0, 15.0),
        "together" => (128_000, 0.88, 0.88),
        "fireworks" => (128_000, 0.9, 0.9),
        "perplexity" => (128_000, 1.0, 1.0),
        "cerebras" => (128_000, 0.6, 0.6),
        "ollama" => (32_768, 0.0, 0.0),
        "mock" => (200_000, 0.0, 0.0),
        _ => (128_000, 0.0, 0.0),
    }
}

/// Default section for a provider kind (preset defaults or generic custom).
pub fn default_section(kind: &str) -> ProviderSection {
    let canonical = canonical(kind);
    let (ctx, input_cost, output_cost) = preset_defaults(&canonical);
    ProviderSection {
        kind: canonical,
        model: "taskcode-default".into(),
        context_tokens: ctx,
        input_cost_per_mtok: input_cost,
        output_cost_per_mtok: output_cost,
        ..ProviderSection::default()
    }
}

/// Build the provider list shown by the `/provider` menu and `provider list`.
pub fn entries(config: &Config) -> Vec<ProviderEntry> {
    let active_kind = canonical(&config.provider.kind);
    let mut out = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();

    for preset in taskcode_llm::presets() {
        seen.insert(preset.kind.to_string());
        let is_active = active_kind == preset.kind;
        let saved = config.providers.get(preset.kind);
        let effective = if is_active {
            Some(&config.provider)
        } else {
            saved
        };
        let (ctx, input_cost, output_cost) = preset_defaults(preset.kind);
        let base_url = effective
            .and_then(|s| s.base_url.clone())
            .filter(|u| !u.trim().is_empty())
            .unwrap_or_else(|| preset.base_url.to_string());
        let model = effective
            .map(|s| s.model.clone())
            .filter(|m| !m.trim().is_empty())
            .unwrap_or_else(|| "taskcode-default".to_string());
        let api_key_env = effective
            .and_then(|s| s.api_key_env.clone())
            .filter(|e| !e.trim().is_empty())
            .unwrap_or_else(|| preset.api_key_env.to_string());
        let key_source = api_key_source(preset.kind, &api_key_env)
            .unwrap_or("")
            .to_string();
        out.push(ProviderEntry {
            kind: preset.kind.to_string(),
            label: preset_label(preset.kind),
            description: preset_description(preset.kind).to_string(),
            base_url,
            default_model: taskcode_llm::api_model(preset.kind, taskcode_llm::DEFAULT_MODEL),
            model,
            api_key_env,
            key_source,
            active: is_active,
            custom: false,
            requires_key: preset.requires_key,
            api_style: api_style_label(preset.api_style).to_string(),
            context_tokens: effective.map(|s| s.context_tokens).unwrap_or(ctx),
            input_cost_per_mtok: effective
                .map(|s| s.input_cost_per_mtok)
                .unwrap_or(input_cost),
            output_cost_per_mtok: effective
                .map(|s| s.output_cost_per_mtok)
                .unwrap_or(output_cost),
        });
    }

    // Saved custom profiles (`[providers.<name>]`).
    for (name, section) in &config.providers {
        if seen.contains(name) {
            continue;
        }
        seen.insert(name.clone());
        let is_active = active_kind == *name;
        let effective = if is_active { &config.provider } else { section };
        let env_name = effective
            .api_key_env
            .clone()
            .filter(|e| !e.trim().is_empty())
            .unwrap_or_else(|| "TASKCODE_API_KEY".to_string());
        let key_source = api_key_source(name, &env_name).unwrap_or("").to_string();
        out.push(ProviderEntry {
            kind: name.clone(),
            label: name.clone(),
            description: "Custom OpenAI-compatible endpoint.".to_string(),
            base_url: effective
                .base_url
                .clone()
                .filter(|u| !u.trim().is_empty())
                .unwrap_or_default(),
            default_model: taskcode_llm::api_model(name, taskcode_llm::DEFAULT_MODEL),
            model: effective.model.clone(),
            api_key_env: env_name,
            key_source,
            active: is_active,
            custom: true,
            requires_key: false,
            api_style: "openai".to_string(),
            context_tokens: effective.context_tokens,
            input_cost_per_mtok: effective.input_cost_per_mtok,
            output_cost_per_mtok: effective.output_cost_per_mtok,
        });
    }

    // Active custom provider that has not been saved as a profile yet.
    if taskcode_llm::preset(&config.provider.kind).is_none() && !seen.contains(&active_kind) {
        let env_name = config
            .provider
            .api_key_env
            .clone()
            .filter(|e| !e.trim().is_empty())
            .unwrap_or_else(|| "TASKCODE_API_KEY".to_string());
        let key_source = api_key_source(&active_kind, &env_name)
            .unwrap_or("")
            .to_string();
        out.push(ProviderEntry {
            kind: active_kind.clone(),
            label: active_kind.clone(),
            description: "Custom OpenAI-compatible endpoint.".to_string(),
            base_url: config
                .provider
                .base_url
                .clone()
                .filter(|u| !u.trim().is_empty())
                .unwrap_or_default(),
            default_model: taskcode_llm::api_model(&active_kind, taskcode_llm::DEFAULT_MODEL),
            model: config.provider.model.clone(),
            api_key_env: env_name,
            key_source,
            active: true,
            custom: true,
            requires_key: false,
            api_style: "openai".to_string(),
            context_tokens: config.provider.context_tokens,
            input_cost_per_mtok: config.provider.input_cost_per_mtok,
            output_cost_per_mtok: config.provider.output_cost_per_mtok,
        });
    }

    out
}

/// Convert submitted form values into a persistable provider section.
pub fn section_from_form(data: &ProviderFormData, base: &ProviderSection) -> ProviderSection {
    ProviderSection {
        kind: data.kind.clone(),
        model: data.model.clone(),
        base_url: data.base_url.clone(),
        api_key_env: data.api_key_env.clone(),
        max_tokens: base.max_tokens,
        temperature: base.temperature,
        context_tokens: data.context_tokens,
        input_cost_per_mtok: data.input_cost_per_mtok,
        output_cost_per_mtok: data.output_cost_per_mtok,
    }
}

/// Base section used to preserve unrelated fields (max_tokens, temperature)
/// when editing a provider.
pub fn base_section(config: &Config, kind: &str) -> ProviderSection {
    if let Some(profile) = config.providers.get(kind) {
        return profile.clone();
    }
    if canonical(&config.provider.kind) == canonical(kind) {
        return config.provider.clone();
    }
    ProviderSection {
        kind: kind.to_string(),
        ..ProviderSection::default()
    }
}

/// Build a `ProviderConfig` for a connection test, resolving stored keys.
pub fn provider_config_for_form(data: &ProviderFormData, config: &Config) -> ProviderConfig {
    let env_name = data
        .api_key_env
        .clone()
        .filter(|e| !e.trim().is_empty())
        .unwrap_or_else(|| {
            taskcode_llm::preset(&data.kind)
                .map(|p| p.api_key_env.to_string())
                .unwrap_or_else(|| "TASKCODE_API_KEY".to_string())
        });
    let api_key = data
        .api_key
        .clone()
        .filter(|k| !k.trim().is_empty())
        .or_else(|| {
            resolve_api_key(&data.kind, &env_name).or_else(|| {
                // If the form is testing a preset that is not active, fall back
                // to the active config's key only when kinds match.
                if canonical(&config.provider.kind) == canonical(&data.kind) {
                    config.api_key()
                } else {
                    None
                }
            })
        });
    ProviderConfig {
        kind: data.kind.clone(),
        model: data.model.clone(),
        base_url: data.base_url.clone().filter(|u| !u.trim().is_empty()),
        api_key,
    }
}

/// Persist a provider profile, store a newly typed API key, and update the
/// in-memory config. Returns the section, explicit key (for live apply) and
/// the config path written.
pub fn apply_form(
    root: &Path,
    config: &mut Config,
    data: &ProviderFormData,
    scope: ConfigScope,
) -> Result<(ProviderSection, Option<String>, std::path::PathBuf)> {
    let base = base_section(config, &data.kind);
    let section = section_from_form(data, &base);
    let typed_key = data.api_key.clone().filter(|k| !k.trim().is_empty());
    if let Some(key) = &typed_key {
        save_api_key(&section.kind, key)?;
    }
    let path = save_provider(root, &section, true, scope)?;
    config
        .providers
        .insert(section.kind.clone(), section.clone());
    config.provider = section.clone();
    Ok((section, typed_key, path))
}

/// Render the provider list for terminal output.
pub fn list_text(config: &Config) -> String {
    let entries = entries(config);
    let active = entries.iter().find(|e| e.active);
    let mut out = String::new();
    match active {
        Some(entry) => out.push_str(&format!(
            "providers (active: {} · {})\n",
            entry.kind, entry.model
        )),
        None => out.push_str("providers (none active)\n"),
    }
    for entry in &entries {
        let marker = if entry.active { "◆" } else { " " };
        let badge = if entry.has_key() {
            "key ✓"
        } else if entry.requires_key {
            "key —"
        } else {
            "no key"
        };
        let url = if entry.base_url.is_empty() {
            "(no base URL)"
        } else {
            entry.base_url.as_str()
        };
        out.push_str(&format!(
            "  {marker} {:<14} {:<8} {:<28} {}\n",
            entry.kind, badge, entry.model, url
        ));
    }
    out.push_str("\nSwitch with /provider use <name> or `taskcode provider use <name>`.\n");
    out.push_str("Add an OpenAI-compatible endpoint with /provider add <name> <base-url> <model> or `taskcode provider add`.");
    out
}

/// One-line summary of a provider section for status messages.
pub fn section_summary(section: &ProviderSection) -> String {
    let url = section.base_url_or_default();
    if url.trim().is_empty() {
        format!("{} · model {}", section.kind, section.model)
    } else {
        format!("{} · model {} · {}", section.kind, section.model, url)
    }
}

/// Validate a custom provider name (same rules as the form).
pub fn validate_provider_name(name: &str) -> Result<String> {
    let name = name.trim().to_ascii_lowercase();
    if name.is_empty() {
        anyhow::bail!("provider name is required");
    }
    if name.len() > 48 {
        anyhow::bail!("provider name is too long (max 48 characters)");
    }
    if !name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    {
        anyhow::bail!("provider name may only contain letters, digits, '-', '_' and '.'");
    }
    Ok(name)
}

/// Handle `taskcode provider ...`.
pub async fn run_cli(root: &Path, config: &mut Config, cmd: ProviderCmd) -> Result<i32> {
    match cmd {
        ProviderCmd::List => {
            println!("{}", list_text(config));
            Ok(0)
        }
        ProviderCmd::Use {
            kind,
            model,
            base_url,
            api_key,
            env,
            project,
        } => {
            let scope = if project {
                ConfigScope::Project
            } else {
                ConfigScope::User
            };
            let target = canonical(&kind);
            let is_preset = taskcode_llm::preset(&target).is_some();
            let mut section = if is_preset {
                if let Some(profile) = config.providers.get(&target) {
                    profile.clone()
                } else if canonical(&config.provider.kind) == target {
                    config.provider.clone()
                } else {
                    let (ctx, input_cost, output_cost) = preset_defaults(&target);
                    ProviderSection {
                        kind: target.clone(),
                        model: "taskcode-default".into(),
                        context_tokens: ctx,
                        input_cost_per_mtok: input_cost,
                        output_cost_per_mtok: output_cost,
                        ..ProviderSection::default()
                    }
                }
            } else if let Some(profile) = config.providers.get(&target) {
                profile.clone()
            } else if base_url.is_some() {
                let (ctx, input_cost, output_cost) = preset_defaults(&target);
                ProviderSection {
                    kind: target.clone(),
                    model: "taskcode-default".into(),
                    context_tokens: ctx,
                    input_cost_per_mtok: input_cost,
                    output_cost_per_mtok: output_cost,
                    ..ProviderSection::default()
                }
            } else {
                anyhow::bail!(
                    "unknown provider `{kind}`: use a built-in provider or add a custom one with `taskcode provider add {kind} --base-url <url> --model <model>`"
                );
            };
            section.kind = target.clone();
            if let Some(model) = model {
                section.model = model;
            }
            if let Some(url) = base_url {
                section.base_url = Some(url);
            }
            if let Some(env) = env {
                section.api_key_env = Some(env);
            }
            if let Some(key) = api_key.filter(|k| !k.trim().is_empty()) {
                save_api_key(&target, &key)?;
            }
            let path = save_provider(root, &section, true, scope)?;
            config.providers.insert(target.clone(), section.clone());
            config.provider = section.clone();
            let env_name = section.api_key_env_name();
            let has_key = resolve_api_key(&target, &env_name).is_some();
            println!("provider: {}", section_summary(&section));
            println!("saved to {}", path.display());
            if !has_key && section.requires_api_key() {
                println!(
                    "warning: no API key found — set {env_name} or run `taskcode provider use {target} --api-key <key>`"
                );
            }
            Ok(0)
        }
        ProviderCmd::Add {
            name,
            base_url,
            model,
            api_key,
            env,
            context,
            project,
        } => {
            let scope = if project {
                ConfigScope::Project
            } else {
                ConfigScope::User
            };
            let name = validate_provider_name(&name)?;
            let base_url = base_url.trim().to_string();
            if !(base_url.starts_with("http://") || base_url.starts_with("https://")) {
                anyhow::bail!("base URL must start with http:// or https://");
            }
            let section = ProviderSection {
                kind: name.clone(),
                model: model
                    .filter(|m| !m.trim().is_empty())
                    .unwrap_or_else(|| "taskcode-default".into()),
                base_url: Some(base_url),
                api_key_env: env.filter(|e| !e.trim().is_empty()),
                context_tokens: context.unwrap_or(128_000),
                input_cost_per_mtok: 0.0,
                output_cost_per_mtok: 0.0,
                ..ProviderSection::default()
            };
            if let Some(key) = api_key.filter(|k| !k.trim().is_empty()) {
                save_api_key(&name, &key)?;
            }
            let path = save_provider(root, &section, true, scope)?;
            config.providers.insert(name.clone(), section.clone());
            config.provider = section.clone();
            println!("added provider: {}", section_summary(&section));
            println!("saved to {}", path.display());
            Ok(0)
        }
        ProviderCmd::Test { kind } => {
            let target = kind
                .map(|k| canonical(&k))
                .unwrap_or_else(|| canonical(&config.provider.kind));
            let section = if taskcode_llm::preset(&target).is_some()
                || canonical(&config.provider.kind) == target
            {
                if canonical(&config.provider.kind) == target {
                    config.provider.clone()
                } else {
                    config
                        .providers
                        .get(&target)
                        .cloned()
                        .unwrap_or_else(|| ProviderSection {
                            kind: target.clone(),
                            ..ProviderSection::default()
                        })
                }
            } else {
                config
                    .providers
                    .get(&target)
                    .cloned()
                    .with_context(|| format!("unknown provider `{target}`"))?
            };
            let env_name = section.api_key_env_name();
            let provider_cfg = ProviderConfig {
                kind: section.kind.clone(),
                model: section.model.clone(),
                base_url: section.base_url.clone(),
                api_key: resolve_api_key(&section.kind, &env_name),
            };
            match taskcode_llm::test_connection(&provider_cfg).await {
                Ok(message) => {
                    println!("{target}: {message}");
                    Ok(0)
                }
                Err(e) => {
                    println!("{target}: connection failed — {e}");
                    Ok(1)
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_marks_active_preset_and_custom_profiles() {
        let mut config = Config::default();
        config.provider.kind = "openai".into();
        config.provider.model = "gpt-4o-mini".into();
        config.providers.insert(
            "my-vllm".into(),
            ProviderSection {
                kind: "my-vllm".into(),
                model: "qwen2.5-coder".into(),
                base_url: Some("http://localhost:8000/v1".into()),
                ..ProviderSection::default()
            },
        );
        let listed = entries(&config);
        let openai = listed.iter().find(|e| e.kind == "openai").unwrap();
        assert!(openai.active);
        assert_eq!(openai.model, "gpt-4o-mini");
        assert_eq!(openai.default_model, "gpt-4o");
        let custom = listed.iter().find(|e| e.kind == "my-vllm").unwrap();
        assert!(custom.custom);
        assert!(!custom.active);
        assert_eq!(custom.api_style, "openai");
        assert_eq!(custom.base_url, "http://localhost:8000/v1".to_string());

        // An active custom provider must appear exactly once.
        let mut active = config.clone();
        active.provider = ProviderSection {
            kind: "my-vllm".into(),
            model: "qwen2.5-coder".into(),
            base_url: Some("http://localhost:8000/v1".into()),
            ..ProviderSection::default()
        };
        let active_entries = entries(&active);
        let matches: Vec<_> = active_entries
            .iter()
            .filter(|e| e.kind == "my-vllm")
            .collect();
        assert_eq!(matches.len(), 1);
        assert!(matches[0].active);
    }

    #[test]
    fn list_text_contains_active_marker_and_hint() {
        let mut config = Config::default();
        config.provider.kind = "mock".into();
        let text = list_text(&config);
        assert!(text.contains("active: mock"));
        assert!(text.contains("◆ mock"));
        assert!(text.contains("OpenAI-compatible"));
    }

    #[test]
    fn section_from_form_preserves_unrelated_fields() {
        let base = ProviderSection {
            max_tokens: 4096,
            temperature: Some(0.2),
            ..ProviderSection::default()
        };
        let data = ProviderFormData {
            kind: "my-vllm".into(),
            base_url: Some("http://localhost:8000/v1".into()),
            model: "qwen2.5-coder".into(),
            api_key: None,
            api_key_env: Some("MY_VLLM_API_KEY".into()),
            context_tokens: 32768,
            input_cost_per_mtok: 0.0,
            output_cost_per_mtok: 0.0,
            custom: true,
        };
        let section = section_from_form(&data, &base);
        assert_eq!(section.max_tokens, 4096);
        assert_eq!(section.temperature, Some(0.2));
        assert_eq!(section.kind, "my-vllm");
        assert_eq!(section.api_key_env.as_deref(), Some("MY_VLLM_API_KEY"));
    }

    #[test]
    fn validates_custom_provider_names() {
        assert_eq!(validate_provider_name(" My-VLLM ").unwrap(), "my-vllm");
        assert!(validate_provider_name("bad name").is_err());
        assert!(validate_provider_name("").is_err());
    }

    #[test]
    fn apply_form_persists_custom_provider_to_project_config() {
        let root = std::env::temp_dir().join(format!(
            "taskcode-provider-form-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let mut config = Config::default();
        let data = ProviderFormData {
            kind: "local-vllm".into(),
            base_url: Some("http://localhost:8000/v1".into()),
            model: "qwen2.5-coder".into(),
            api_key: None,
            api_key_env: Some("LOCAL_VLLM_KEY".into()),
            context_tokens: 32768,
            input_cost_per_mtok: 0.0,
            output_cost_per_mtok: 0.0,
            custom: true,
        };
        let (section, key, path) =
            apply_form(&root, &mut config, &data, ConfigScope::Project).unwrap();
        assert!(key.is_none());
        assert!(path.ends_with(".taskcode/config.toml"));
        assert_eq!(section.kind, "local-vllm");
        assert_eq!(config.provider.kind, "local-vllm");
        assert!(config.providers.contains_key("local-vllm"));
        let reloaded = Config::load(&root).unwrap();
        assert_eq!(reloaded.provider.kind, "local-vllm");
        assert_eq!(reloaded.provider.model, "qwen2.5-coder");
        assert_eq!(
            reloaded.provider.base_url.as_deref(),
            Some("http://localhost:8000/v1")
        );
        let entries = entries(&reloaded);
        let custom = entries.iter().find(|e| e.kind == "local-vllm").unwrap();
        assert!(custom.active);
        assert!(custom.custom);
        assert_eq!(custom.context_tokens, 32768);
        let _ = std::fs::remove_dir_all(&root);
    }
}
