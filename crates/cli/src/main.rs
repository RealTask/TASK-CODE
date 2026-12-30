mod args;
mod doctor;
mod headless;
mod provider;
mod sessions;
mod slash;
mod tui_runner;
mod update;

use args::{Args, Command, CommandCmd, SkillCmd};
use clap::{CommandFactory, Parser};
use std::io::IsTerminal;
use std::process::ExitCode;
use taskcode_core::commands::CommandRegistry;
use taskcode_core::config::{project_config_path, user_config_path, Config};
use taskcode_safety::Mode;
use taskcode_skills::SkillRegistry;

#[tokio::main]
async fn main() -> ExitCode {
    update::cleanup_old_binary();
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .with_writer(std::io::stderr)
        .try_init();

    let args = Args::parse();
    match run(args).await {
        Ok(code) => ExitCode::from(code.clamp(0, 255) as u8),
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::from(1)
        }
    }
}

async fn run(args: Args) -> anyhow::Result<i32> {
    let root = std::env::current_dir()?;
    let mut config = Config::load(&root)?;

    if let Some(mode) = &args.mode {
        config.safety.mode = Mode::parse(mode).ok_or_else(|| {
            anyhow::anyhow!("unknown mode `{mode}` (use plan, ask, auto-edit or full-auto)")
        })?;
    }
    if args.sandbox {
        config.safety.sandbox.enabled = true;
    }
    if args.no_sandbox {
        config.safety.sandbox.enabled = false;
    }
    if let Some(profile) = &args.prompt_profile {
        config.agent.prompt_profile = profile.to_ascii_lowercase();
    }
    if let Some(model) = &args.model {
        config.provider.model = model.clone();
    }
    if let Some(provider) = &args.provider {
        if taskcode_llm::preset(provider).is_none() {
            let kinds: Vec<&str> = taskcode_llm::presets().iter().map(|p| p.kind).collect();
            anyhow::bail!("unknown provider `{provider}` (use {})", kinds.join(", "));
        }
        config.provider.kind = provider.clone();
    }
    if let Some(theme) = &args.theme {
        if taskcode_tui::ThemeKind::parse(theme).is_none() {
            anyhow::bail!("unknown theme `{theme}` (use dark, light or neon)");
        }
        config.ui.theme = theme.clone();
    }
    if args.no_anim {
        config.ui.anim = false;
    }
    if let Some(turns) = args.max_turns {
        config.agent.max_turns = turns.max(1);
    }

    if let Some(command) = &args.command {
        return match command {
            Command::Doctor => doctor::run(&root, &config),
            Command::Config => {
                println!("user config:    {}", user_config_path().display());
                println!("project config: {}", project_config_path(&root).display());
                println!(
                    "credentials:    {}",
                    taskcode_core::config::home_dir()
                        .join(".taskcode")
                        .join("credentials.toml")
                        .display()
                );
                println!(
                    "provider:       {} / {}",
                    config.provider.kind, config.provider.model
                );
                println!("base url:       {}", config.provider.base_url_or_default());
                println!("api key env:    {}", config.provider.api_key_env_name());
                println!(
                    "providers:      {} saved profile(s)",
                    config.providers.len()
                );
                println!("mode:           {}", config.safety.mode.as_str());
                println!("sandbox:        {}", config.safety.sandbox.enabled);
                println!("prompt profile: {}", config.agent.prompt_profile);
                println!("theme:          {}", config.ui.theme);
                Ok(0)
            }
            Command::Provider { cmd } => provider::run_cli(&root, &mut config, cmd.clone()).await,
            Command::Skill { cmd } => match cmd {
                SkillCmd::New { name } => {
                    let path = SkillRegistry::create_project_skill(&root, name)?;
                    println!("Created {}", path.display());
                    Ok(0)
                }
                SkillCmd::List => {
                    let registry = SkillRegistry::load(&root);
                    for skill in registry.list() {
                        println!(
                            "{:<16} [{}] {}",
                            skill.name,
                            skill.source.as_str(),
                            skill.description
                        );
                    }
                    Ok(0)
                }
            },
            Command::Custom { cmd } => {
                match cmd {
                    CommandCmd::New { name } => {
                        let path = CommandRegistry::create_project_command(&root, name)?;
                        println!("Created {}", path.display());
                        Ok(0)
                    }
                    CommandCmd::List => {
                        let registry = CommandRegistry::load(&root);
                        if registry.is_empty() {
                            println!("No custom commands. Create one with `taskcode command new <name>`.");
                        } else {
                            for command in registry.list() {
                                let hint = command
                                    .argument_hint
                                    .as_ref()
                                    .map(|h| format!(" {h}"))
                                    .unwrap_or_default();
                                println!("/{}{}  {}", command.name, hint, command.description);
                            }
                        }
                        Ok(0)
                    }
                }
            }
            Command::Sessions { cmd } => sessions::run(&root, cmd),
            Command::Completions { shell } => {
                let mut command = Args::command();
                clap_complete::generate(*shell, &mut command, "taskcode", &mut std::io::stdout());
                Ok(0)
            }
            Command::Update {
                version,
                check,
                force,
            } => update::run(version.clone(), *check, *force).await,
            Command::Init => {
                let path = root.join("TASKCODE.md");
                if path.exists() {
                    println!("{} already exists", path.display());
                } else {
                    let content = "# TASKCODE.md\n\nProject rules for TASK CODE. Keep this short and concrete.\n\n## Build and test\n\n- `cargo test`\n\n## Conventions\n\n- ...\n";
                    std::fs::write(&path, content)?;
                    println!("Created {}", path.display());
                }
                Ok(0)
            }
        };
    }

    let headless = args.print || args.json || !std::io::stdout().is_terminal();
    if headless {
        headless::run(config, &root, args.prompt, args.json, args.yes, args.resume).await
    } else {
        tui_runner::run(config, root, args.prompt, args.resume).await
    }
}
