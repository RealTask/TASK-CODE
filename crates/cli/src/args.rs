use clap::{Parser, Subcommand};
use clap_complete::Shell;

#[derive(Parser, Debug, Clone)]
#[command(
    name = "taskcode",
    version,
    about = "TASK CODE — a fast terminal coding agent",
    long_about = "TASK CODE reads your codebase, plans, edits files, runs commands, verifies its work and repeats until the task is done."
)]
pub struct Args {
    /// Prompt to run. Without it the interactive UI starts.
    pub prompt: Option<String>,

    /// Headless print mode: stream the answer to stdout and exit (no TUI).
    #[arg(short = 'p', long = "print")]
    pub print: bool,

    /// Emit newline-delimited JSON events (implies headless).
    #[arg(long)]
    pub json: bool,

    /// Resume a session: `--resume` for the latest, or `--resume <id>`.
    #[arg(long, num_args = 0..=1, default_missing_value = "")]
    pub resume: Option<String>,

    /// Permission mode: plan, ask, auto-edit, full-auto.
    #[arg(long)]
    pub mode: Option<String>,

    /// Enable the built-in sandbox for shell commands (default on).
    #[arg(long, overrides_with = "no_sandbox")]
    pub sandbox: bool,

    /// Disable the built-in sandbox for shell commands.
    #[arg(long, overrides_with = "sandbox")]
    pub no_sandbox: bool,

    /// System prompt profile: standard, architect, fast, secure.
    #[arg(long)]
    pub prompt_profile: Option<String>,

    /// Model name (overrides config).
    #[arg(long)]
    pub model: Option<String>,

    /// Provider: anthropic, openai, openrouter, deepseek, groq, gemini, mistral, xai, ollama, ...
    #[arg(long)]
    pub provider: Option<String>,

    /// Disable the boot animation and animated widgets.
    #[arg(long)]
    pub no_anim: bool,

    /// Theme: dark, light, warm, neon, mono.
    #[arg(long)]
    pub theme: Option<String>,

    /// Approve tool calls without prompting (headless mode).
    #[arg(short = 'y', long)]
    pub yes: bool,

    /// Maximum agent turns per prompt (overrides config).
    #[arg(long)]
    pub max_turns: Option<u32>,

    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Subcommand, Debug, Clone)]
pub enum Command {
    /// Check the setup: config, API key, tools, skills, MCP and sandbox.
    Doctor,
    /// Manage skills.
    Skill {
        #[command(subcommand)]
        cmd: SkillCmd,
    },
    /// Manage custom commands in .taskcode/commands.
    #[command(name = "command")]
    Custom {
        #[command(subcommand)]
        cmd: CommandCmd,
    },
    /// Show config file locations and the effective provider settings.
    Config,
    /// Manage providers, endpoints and API keys.
    Provider {
        #[command(subcommand)]
        cmd: ProviderCmd,
    },
    /// List, inspect or delete saved sessions in this project.
    Sessions {
        #[command(subcommand)]
        cmd: SessionsCmd,
    },
    /// Print a shell completion script (bash, zsh, fish, powershell, elvish).
    Completions { shell: Shell },
    /// Check for a newer release or update the current binary in place.
    Update {
        /// Install a specific version (for example `0.2.0` or `v0.2.0`).
        #[arg(long)]
        version: Option<String>,
        /// Only report whether an update is available.
        #[arg(long)]
        check: bool,
        /// Reinstall even when the current version is already up to date.
        #[arg(long)]
        force: bool,
    },
    /// Create a starter TASKCODE.md project rules file in the current directory.
    Init,
}

#[derive(Subcommand, Debug, Clone)]
pub enum ProviderCmd {
    /// List built-in and saved providers with key status.
    List,
    /// Activate a provider, optionally updating its model, endpoint or key.
    Use {
        /// Provider name (for example `openai`, `deepseek` or a saved custom profile).
        kind: String,
        /// Model name to use (for example `gpt-4o-mini`).
        #[arg(long)]
        model: Option<String>,
        /// Base URL for OpenAI-compatible or custom endpoints.
        #[arg(long)]
        base_url: Option<String>,
        /// API key to store in ~/.taskcode/credentials.toml.
        #[arg(long)]
        api_key: Option<String>,
        /// Environment variable that holds the API key.
        #[arg(long)]
        env: Option<String>,
        /// Save to the project config (.taskcode/config.toml) instead of user config.
        #[arg(long)]
        project: bool,
    },
    /// Add or update a custom OpenAI-compatible provider and activate it.
    Add {
        /// Provider name (letters, digits, '-', '_' or '.').
        name: String,
        /// Base URL of the OpenAI-compatible endpoint (for example http://localhost:8000/v1).
        #[arg(long)]
        base_url: String,
        /// Model name served by the endpoint.
        #[arg(long)]
        model: Option<String>,
        /// API key to store in ~/.taskcode/credentials.toml (optional for local servers).
        #[arg(long)]
        api_key: Option<String>,
        /// Environment variable that holds the API key.
        #[arg(long)]
        env: Option<String>,
        /// Context window size in tokens.
        #[arg(long)]
        context: Option<u32>,
        /// Save to the project config (.taskcode/config.toml) instead of user config.
        #[arg(long)]
        project: bool,
    },
    /// Test connectivity for a provider (defaults to the active provider).
    Test {
        /// Provider name to test (built-in or saved custom profile).
        #[arg(long)]
        kind: Option<String>,
    },
}

#[derive(Subcommand, Debug, Clone)]
pub enum SkillCmd {
    /// Create a new project skill in .taskcode/skills/<name>/SKILL.md.
    New { name: String },
    /// List available skills (built-in, user and project).
    List,
}

#[derive(Subcommand, Debug, Clone)]
pub enum CommandCmd {
    /// Create a new custom command in .taskcode/commands/<name>.md.
    New { name: String },
    /// List available custom commands.
    List,
}

#[derive(Subcommand, Debug, Clone)]
pub enum SessionsCmd {
    /// List saved sessions, most recent first.
    List {
        /// Print machine-readable JSON.
        #[arg(long)]
        json: bool,
    },
    /// Show the messages of one session.
    Show {
        /// Session id (for example 1798577899-1234).
        id: String,
        /// Print machine-readable JSON.
        #[arg(long)]
        json: bool,
    },
    /// Delete a saved session.
    Delete {
        /// Session id.
        id: String,
    },
}
