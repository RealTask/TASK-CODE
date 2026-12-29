use clap::{Parser, Subcommand};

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

    /// Model name (overrides config).
    #[arg(long)]
    pub model: Option<String>,

    /// Provider: anthropic, openai, ollama.
    #[arg(long)]
    pub provider: Option<String>,

    /// Disable the boot animation and animated widgets.
    #[arg(long)]
    pub no_anim: bool,

    /// Theme: dark, light, neon.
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
    /// Show config file locations and the effective provider settings.
    Config,
}

#[derive(Subcommand, Debug, Clone)]
pub enum SkillCmd {
    /// Create a new project skill in .taskcode/skills/<name>/SKILL.md.
    New { name: String },
    /// List available skills (built-in, user and project).
    List,
}
