use anyhow::Result;
use std::path::Path;
use taskcode_core::config::{project_config_path, user_config_path, Config};
use taskcode_skills::SkillRegistry;

fn row(ok: bool, warn_only: bool, label: &str, detail: &str) {
    let tag = if ok {
        "[ ok ]"
    } else if warn_only {
        "[warn]"
    } else {
        "[fail]"
    };
    println!("{tag} {label:<16} {detail}");
}

pub fn run(root: &Path, config: &Config) -> Result<i32> {
    println!("TASK CODE doctor\n");
    let mut failures = 0;

    row(
        true,
        false,
        "version",
        &format!("taskcode {}", env!("CARGO_PKG_VERSION")),
    );
    row(true, false, "project root", &root.display().to_string());

    let user_cfg = user_config_path();
    let project_cfg = project_config_path(root);
    row(
        true,
        false,
        "user config",
        &format!(
            "{} ({})",
            user_cfg.display(),
            if user_cfg.exists() {
                "present"
            } else {
                "not created"
            }
        ),
    );
    row(
        true,
        false,
        "project config",
        &format!(
            "{} ({})",
            project_cfg.display(),
            if project_cfg.exists() {
                "present"
            } else {
                "not created"
            }
        ),
    );

    row(
        true,
        false,
        "provider",
        &format!(
            "{} / {} @ {} (max_tokens {}, context {})",
            config.provider.kind,
            config.provider.model,
            config.provider.base_url_or_default(),
            config.provider.max_tokens,
            config.provider.context_tokens
        ),
    );

    let env_name = config.provider.api_key_env_name();
    let key_ok = config.api_key().is_some();
    let needs_key = config.provider.requires_api_key();
    if key_ok {
        let detail = match taskcode_core::config::api_key_source(&config.provider.kind, &env_name) {
            Some(taskcode_core::config::KEY_SOURCE_ENV) => {
                format!("found in environment ({env_name})")
            }
            Some(taskcode_core::config::KEY_SOURCE_SAVED) => {
                "found in ~/.taskcode/credentials.toml".to_string()
            }
            _ => format!("found (env {env_name} or ~/.taskcode/credentials.toml)"),
        };
        row(true, false, "api key", &detail);
    } else if needs_key {
        failures += 1;
        row(
            false,
            false,
            "api key",
            &format!(
                "missing: export {env_name}=... or run with a provider that needs no key (ollama)"
            ),
        );
    } else {
        row(true, false, "api key", "not required for this provider");
    }

    match &config.web_search {
        Some(ws) => {
            let present = std::env::var(&ws.api_key_env)
                .map(|v| !v.trim().is_empty())
                .unwrap_or(false);
            row(
                present,
                true,
                "web_search",
                &format!(
                    "{} via {} ({})",
                    ws.provider,
                    ws.api_key_env,
                    if present { "key set" } else { "key missing" }
                ),
            );
        }
        None => row(
            true,
            false,
            "web_search",
            "duckduckgo (no API key needed; override under [web_search])",
        ),
    }

    row(
        true,
        false,
        "safety",
        &format!(
            "mode {} — {}",
            config.safety.mode.as_str(),
            config.safety.mode.description()
        ),
    );
    let sandbox = taskcode_safety::SandboxStatus::from_config(
        &config.safety.sandbox.to_safety_config(),
        root,
    );
    row(
        sandbox.active,
        true,
        "sandbox",
        &format!("{}: {}", sandbox.kind, sandbox.detail),
    );
    row(
        true,
        false,
        "prompt",
        &format!(
            "profile {} — {}",
            config.agent.prompt_profile,
            taskcode_core::prompts::PromptProfile::parse(&config.agent.prompt_profile)
                .description()
        ),
    );
    row(
        true,
        false,
        "ui",
        &format!(
            "theme {}, animation {}, mouse {}, hints {}",
            config.ui.theme,
            if config.ui.anim { "on" } else { "off" },
            if config.ui.mouse { "on" } else { "off" },
            if config.ui.hints { "on" } else { "off" }
        ),
    );

    let skills = SkillRegistry::load(root);
    let builtin = skills
        .list()
        .iter()
        .filter(|s| s.source == taskcode_skills::SkillSource::Builtin)
        .count();
    let project = skills
        .list()
        .iter()
        .filter(|s| s.source == taskcode_skills::SkillSource::Project)
        .count();
    row(
        true,
        false,
        "skills",
        &format!(
            "{} total ({builtin} built-in, {project} project)",
            skills.len()
        ),
    );

    if config.mcp_servers.is_empty() {
        row(true, true, "mcp servers", "none configured");
    } else {
        let names: Vec<String> = config
            .mcp_servers
            .iter()
            .map(|s| format!("{} ({})", s.name, s.command))
            .collect();
        row(true, false, "mcp servers", &names.join(", "));
    }

    let git_ok = root.join(".git").exists();
    row(
        git_ok,
        true,
        "git",
        if git_ok {
            "repository detected"
        } else {
            "not a git repository"
        },
    );
    row(
        taskcode_tools::misc::detect_test_command(root).is_some(),
        true,
        "tests",
        &taskcode_tools::misc::detect_test_command(root)
            .unwrap_or_else(|| "no test command detected".into()),
    );
    row(
        true,
        false,
        "shell",
        if cfg!(windows) {
            "PowerShell"
        } else {
            "bash -lc"
        },
    );

    println!();
    if failures > 0 {
        println!("{failures} problem(s) need attention.");
        Ok(1)
    } else {
        println!("Setup looks good.");
        Ok(0)
    }
}
