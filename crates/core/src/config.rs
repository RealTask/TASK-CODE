use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use taskcode_safety::Mode;
use taskcode_tools::WebSearchConfig;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ProviderSection {
    /// `anthropic`, `openai`, `ollama` or `mock`.
    pub kind: String,
    pub model: String,
    pub base_url: Option<String>,
    /// Environment variable that holds the API key (defaults per provider kind).
    pub api_key_env: Option<String>,
    pub max_tokens: u32,
    pub temperature: Option<f32>,
    /// Context window used to decide when to compact.
    pub context_tokens: u32,
    pub input_cost_per_mtok: f64,
    pub output_cost_per_mtok: f64,
}

impl Default for ProviderSection {
    fn default() -> Self {
        Self {
            kind: "anthropic".into(),
            model: taskcode_llm::DEFAULT_MODEL.into(),
            base_url: None,
            api_key_env: None,
            max_tokens: 8192,
            temperature: None,
            context_tokens: 200_000,
            input_cost_per_mtok: 3.0,
            output_cost_per_mtok: 15.0,
        }
    }
}

impl ProviderSection {
    pub fn default_api_key_env(&self) -> &'static str {
        taskcode_llm::preset(&self.kind)
            .map(|preset| preset.api_key_env)
            .unwrap_or("TASKCODE_API_KEY")
    }

    pub fn api_key_env_name(&self) -> String {
        self.api_key_env
            .clone()
            .unwrap_or_else(|| self.default_api_key_env().to_string())
    }

    /// Effective API base URL: explicit `base_url`, otherwise the provider preset default.
    pub fn base_url_or_default(&self) -> String {
        if let Some(url) = self.base_url.as_ref().filter(|u| !u.trim().is_empty()) {
            return url.clone();
        }
        taskcode_llm::preset(&self.kind)
            .map(|preset| preset.base_url.to_string())
            .unwrap_or_default()
    }

    /// Whether this provider kind needs an API key.
    pub fn requires_api_key(&self) -> bool {
        taskcode_llm::preset(&self.kind)
            .map(|preset| preset.requires_key)
            .unwrap_or(true)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AgentSection {
    pub max_turns: u32,
    pub max_tokens: u32,
    pub max_cost_usd: f64,
    pub max_time_secs: u64,
    /// Run diagnostics/tests automatically when the model finishes after editing code.
    pub verify_after_edits: bool,
    pub max_verify_rounds: u32,
    /// Hard cap for `/loop`, `/goal`, `/fix` and `/review-loop`.
    pub loop_max_rounds: u32,
    /// System prompt profile: `standard`, `architect`, `fast` or `secure`.
    pub prompt_profile: String,
}

impl Default for AgentSection {
    fn default() -> Self {
        Self {
            max_turns: 30,
            max_tokens: 2_000_000,
            max_cost_usd: 5.0,
            max_time_secs: 1800,
            verify_after_edits: true,
            max_verify_rounds: 2,
            loop_max_rounds: 10,
            prompt_profile: "standard".into(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct SandboxSection {
    /// Enable the built-in sandbox for shell commands (default true).
    pub enabled: bool,
    /// Restrict TCP bind/connect at the OS level where supported (default false).
    pub restrict_network: bool,
    /// Strip credential-like environment variables from child commands (default true).
    pub scrub_env: bool,
}

impl Default for SandboxSection {
    fn default() -> Self {
        let cfg = taskcode_safety::SandboxConfig::default();
        Self {
            enabled: cfg.enabled,
            restrict_network: cfg.restrict_network,
            scrub_env: cfg.scrub_env,
        }
    }
}

impl SandboxSection {
    pub fn to_safety_config(&self) -> taskcode_safety::SandboxConfig {
        taskcode_safety::SandboxConfig {
            enabled: self.enabled,
            restrict_network: self.restrict_network,
            scrub_env: self.scrub_env,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct SafetySection {
    pub mode: Mode,
    pub sandbox: SandboxSection,
}

impl Default for SafetySection {
    fn default() -> Self {
        Self {
            mode: Mode::Ask,
            sandbox: SandboxSection::default(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct UiSection {
    /// `dark`, `light`, `warm`, `neon` or `mono`.
    pub theme: String,
    pub anim: bool,
    /// Enable mouse wheel scrolling in the interactive UI.
    pub mouse: bool,
    /// Show the keybinding hint bar at the bottom.
    pub hints: bool,
}

impl Default for UiSection {
    fn default() -> Self {
        Self {
            theme: "dark".into(),
            anim: true,
            mouse: true,
            hints: true,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ToolsSection {
    pub bash_timeout_ms: u64,
    pub output_limit: usize,
}

impl Default for ToolsSection {
    fn default() -> Self {
        Self {
            bash_timeout_ms: 120_000,
            output_limit: 30_000,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct WebSearchSection {
    pub provider: String,
    pub api_key_env: String,
    pub base_url: Option<String>,
}

impl Default for WebSearchSection {
    fn default() -> Self {
        Self {
            provider: "brave".into(),
            api_key_env: "BRAVE_API_KEY".into(),
            base_url: None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct HooksSection {
    pub before_tool: Option<String>,
    pub after_tool: Option<String>,
    pub on_finish: Option<String>,
    pub timeout_secs: u64,
}

impl Default for HooksSection {
    fn default() -> Self {
        Self {
            before_tool: None,
            after_tool: None,
            on_finish: None,
            timeout_secs: 30,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct McpServerSection {
    pub name: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub provider: ProviderSection,
    /// Saved provider profiles keyed by provider name (`[providers.<name>]`).
    /// The active provider is always `[provider]`; profiles keep custom
    /// OpenAI-compatible endpoints and per-provider models/keys around so they
    /// can be switched from `/provider` or `taskcode provider use`.
    pub providers: BTreeMap<String, ProviderSection>,
    pub agent: AgentSection,
    pub safety: SafetySection,
    pub ui: UiSection,
    pub tools: ToolsSection,
    pub web_search: Option<WebSearchSection>,
    pub hooks: HooksSection,
    pub mcp_servers: Vec<McpServerSection>,
}

pub fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn user_config_path() -> PathBuf {
    home_dir().join(".taskcode").join("config.toml")
}

pub fn project_config_path(root: &Path) -> PathBuf {
    root.join(".taskcode").join("config.toml")
}

fn credentials_path() -> PathBuf {
    home_dir().join(".taskcode").join("credentials.toml")
}

impl Config {
    /// Load defaults, then the user config, then the project config, then environment overrides.
    pub fn load(root: &Path) -> Result<Config> {
        let mut cfg = Config::default();
        cfg.apply_file(&user_config_path())?;
        cfg.apply_file(&project_config_path(root))?;
        cfg.apply_env();
        Ok(cfg)
    }

    fn apply_file(&mut self, path: &Path) -> Result<()> {
        let text = match fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e).with_context(|| format!("read {}", path.display())),
        };
        let value: toml::Value =
            toml::from_str(&text).with_context(|| format!("parse {}", path.display()))?;
        self.apply_value(value)
            .with_context(|| format!("invalid config in {}", path.display()))
    }

    fn apply_value(&mut self, value: toml::Value) -> Result<()> {
        let Some(table) = value.as_table() else {
            anyhow::bail!("config root must be a table");
        };
        for (key, val) in table {
            match key.as_str() {
                "provider" => self.provider = val.clone().try_into().context("[provider]")?,
                "providers" => {
                    let profiles = val.as_table().context("[providers] must be a table")?;
                    for (name, profile) in profiles {
                        let mut section: ProviderSection = profile
                            .clone()
                            .try_into()
                            .with_context(|| format!("[providers.{name}]"))?;
                        // The table key is the canonical provider name.
                        section.kind = name.clone();
                        self.providers.insert(name.clone(), section);
                    }
                }
                "agent" => self.agent = val.clone().try_into().context("[agent]")?,
                "safety" => self.safety = val.clone().try_into().context("[safety]")?,
                "ui" => self.ui = val.clone().try_into().context("[ui]")?,
                "tools" => self.tools = val.clone().try_into().context("[tools]")?,
                "web_search" => {
                    self.web_search = Some(val.clone().try_into().context("[web_search]")?)
                }
                "hooks" => self.hooks = val.clone().try_into().context("[hooks]")?,
                "mcp_servers" => {
                    self.mcp_servers = val.clone().try_into().context("[[mcp_servers]]")?
                }
                other => tracing::warn!("ignoring unknown config section `{other}`"),
            }
        }
        Ok(())
    }

    fn apply_env(&mut self) {
        if let Ok(v) = std::env::var("TASKCODE_PROVIDER") {
            if !v.trim().is_empty() {
                self.provider.kind = v;
            }
        }
        if let Ok(v) = std::env::var("TASKCODE_MODEL") {
            if !v.trim().is_empty() {
                self.provider.model = v;
            }
        }
        if let Ok(v) = std::env::var("TASKCODE_BASE_URL") {
            if !v.trim().is_empty() {
                self.provider.base_url = Some(v);
            }
        }
        if let Ok(v) = std::env::var("TASKCODE_MODE") {
            if let Some(m) = Mode::parse(&v) {
                self.safety.mode = m;
            }
        }
        if let Ok(v) = std::env::var("TASKCODE_BUILTIN_SANDBOX") {
            match v.trim().to_ascii_lowercase().as_str() {
                "0" | "off" | "false" | "none" => self.safety.sandbox.enabled = false,
                "1" | "on" | "true" => self.safety.sandbox.enabled = true,
                _ => {}
            }
        }
        if let Ok(v) = std::env::var("TASKCODE_SANDBOX_NETWORK") {
            match v.trim().to_ascii_lowercase().as_str() {
                "0" | "off" | "false" => self.safety.sandbox.restrict_network = false,
                "1" | "on" | "true" => self.safety.sandbox.restrict_network = true,
                _ => {}
            }
        }
        if let Ok(v) = std::env::var("TASKCODE_PROMPT_PROFILE") {
            if !v.trim().is_empty() {
                self.agent.prompt_profile = v.trim().to_ascii_lowercase();
            }
        }
        if let Ok(v) = std::env::var("TASKCODE_THEME") {
            if !v.trim().is_empty() {
                self.ui.theme = v;
            }
        }
        if let Ok(v) = std::env::var("TASKCODE_MAX_TURNS") {
            if let Ok(n) = v.parse::<u32>() {
                self.agent.max_turns = n;
            }
        }
        if std::env::var("NO_COLOR").is_ok() || std::env::var("TASKCODE_NO_ANIM").is_ok() {
            self.ui.anim = false;
        }
    }

    /// Resolve the API key: environment variable first, then `~/.taskcode/credentials.toml`.
    pub fn api_key(&self) -> Option<String> {
        resolve_api_key(&self.provider.kind, &self.provider.api_key_env_name())
    }

    pub fn web_search_config(&self) -> Option<WebSearchConfig> {
        let Some(section) = self.web_search.as_ref() else {
            // DuckDuckGo needs no API key, so search works out of the box.
            return Some(WebSearchConfig {
                provider: "duckduckgo".into(),
                api_key: String::new(),
                base_url: None,
            });
        };
        let provider = section.provider.to_ascii_lowercase();
        if matches!(provider.as_str(), "duckduckgo" | "ddg") {
            let key = std::env::var(&section.api_key_env).unwrap_or_default();
            return Some(WebSearchConfig {
                provider: "duckduckgo".into(),
                api_key: key,
                base_url: section.base_url.clone(),
            });
        }
        let key = std::env::var(&section.api_key_env).ok()?;
        if key.trim().is_empty() {
            return None;
        }
        Some(WebSearchConfig {
            provider: section.provider.clone(),
            api_key: key,
            base_url: section.base_url.clone(),
        })
    }

    /// Path to the project config template written by `taskcode doctor --init-config` style helpers.
    pub fn sample_toml() -> &'static str {
        include_str!("../../../config.example.toml")
    }
}

/// API key was found in the provider's environment variable.
pub const KEY_SOURCE_ENV: &str = "env";
/// API key was found in `~/.taskcode/credentials.toml`.
pub const KEY_SOURCE_SAVED: &str = "saved";

fn credentials_api_key(path: &Path, kind: &str) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    let value: toml::Value = toml::from_str(&text).ok()?;
    let keys = value.get("api_keys")?.as_table()?;
    let kind = kind.to_ascii_lowercase();
    let mut candidates = vec![kind.clone()];
    if let Some(preset) = taskcode_llm::preset(&kind) {
        if preset.kind != kind {
            candidates.push(preset.kind.to_string());
        }
    }
    if kind == "openai-compatible" {
        candidates.push("openai".to_string());
    }
    for candidate in candidates {
        if let Some(key) = keys.get(&candidate).and_then(|v| v.as_str()) {
            let key = key.trim();
            if !key.is_empty() {
                return Some(key.to_string());
            }
        }
    }
    None
}

/// Resolve an API key for a provider kind: environment variable first, then
/// `~/.taskcode/credentials.toml`.
pub fn resolve_api_key(kind: &str, env_name: &str) -> Option<String> {
    if let Ok(key) = std::env::var(env_name) {
        if !key.trim().is_empty() {
            return Some(key.trim().to_string());
        }
    }
    credentials_api_key(&credentials_path(), kind)
}

/// Where a provider's key comes from (`env`, `saved`) or `None` if missing.
pub fn api_key_source(kind: &str, env_name: &str) -> Option<&'static str> {
    if std::env::var(env_name)
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false)
    {
        return Some(KEY_SOURCE_ENV);
    }
    if credentials_api_key(&credentials_path(), kind).is_some() {
        return Some(KEY_SOURCE_SAVED);
    }
    None
}

/// Where provider settings should be persisted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfigScope {
    User,
    Project,
}

fn provider_section_value(section: &ProviderSection) -> toml::Value {
    let mut table = toml::map::Map::new();
    table.insert(
        "kind".to_string(),
        toml::Value::String(section.kind.clone()),
    );
    table.insert(
        "model".to_string(),
        toml::Value::String(section.model.clone()),
    );
    if let Some(url) = section.base_url.as_ref().filter(|u| !u.trim().is_empty()) {
        table.insert("base_url".to_string(), toml::Value::String(url.clone()));
    }
    if let Some(env) = section
        .api_key_env
        .as_ref()
        .filter(|e| !e.trim().is_empty())
    {
        table.insert("api_key_env".to_string(), toml::Value::String(env.clone()));
    }
    table.insert(
        "max_tokens".to_string(),
        toml::Value::Integer(section.max_tokens as i64),
    );
    if let Some(temp) = section.temperature {
        table.insert("temperature".to_string(), toml::Value::Float(temp as f64));
    }
    table.insert(
        "context_tokens".to_string(),
        toml::Value::Integer(section.context_tokens as i64),
    );
    table.insert(
        "input_cost_per_mtok".to_string(),
        toml::Value::Float(section.input_cost_per_mtok),
    );
    table.insert(
        "output_cost_per_mtok".to_string(),
        toml::Value::Float(section.output_cost_per_mtok),
    );
    toml::Value::Table(table)
}

/// Write a provider profile into a config file, preserving unrelated sections
/// and other saved profiles. When `activate` is true the profile is also
/// written to `[provider]`.
pub fn save_provider_section(path: &Path, section: &ProviderSection, activate: bool) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
    }
    let mut root: toml::Value = match fs::read_to_string(path) {
        Ok(text) => toml::from_str(&text).with_context(|| format!("parse {}", path.display()))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            toml::Value::Table(toml::map::Map::new())
        }
        Err(e) => return Err(e).with_context(|| format!("read {}", path.display())),
    };
    let table = root.as_table_mut().context("config root must be a table")?;
    let profiles = table
        .entry("providers".to_string())
        .or_insert_with(|| toml::Value::Table(toml::map::Map::new()));
    if !profiles.is_table() {
        *profiles = toml::Value::Table(toml::map::Map::new());
    }
    let profiles = profiles.as_table_mut().context("[providers]")?;
    profiles.insert(section.kind.clone(), provider_section_value(section));
    if activate {
        table.insert("provider".to_string(), provider_section_value(section));
    }
    fs::write(path, toml::to_string_pretty(&root)?)
        .with_context(|| format!("write {}", path.display()))?;
    Ok(())
}

/// Persist a provider profile to the user or project config file.
pub fn save_provider(
    root: &Path,
    section: &ProviderSection,
    activate: bool,
    scope: ConfigScope,
) -> Result<PathBuf> {
    let path = match scope {
        ConfigScope::User => user_config_path(),
        ConfigScope::Project => project_config_path(root),
    };
    save_provider_section(&path, section, activate)?;
    Ok(path)
}

/// Store an API key in `~/.taskcode/credentials.toml` with owner-only permissions on Unix.
pub fn save_api_key(kind: &str, key: &str) -> Result<PathBuf> {
    let path = credentials_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut root: toml::Value = fs::read_to_string(&path)
        .ok()
        .and_then(|t| toml::from_str(&t).ok())
        .unwrap_or_else(|| toml::Value::Table(toml::map::Map::new()));
    let table = root.as_table_mut().context("credentials root")?;
    let keys = table
        .entry("api_keys".to_string())
        .or_insert_with(|| toml::Value::Table(toml::map::Map::new()))
        .as_table_mut()
        .context("[api_keys]")?;
    keys.insert(kind.to_string(), toml::Value::String(key.to_string()));
    fs::write(&path, toml::to_string(&root)?)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_sane() {
        let cfg = Config::default();
        assert_eq!(cfg.provider.kind, "anthropic");
        assert_eq!(cfg.safety.mode, Mode::Ask);
        assert_eq!(cfg.tools.output_limit, 30_000);
        assert_eq!(cfg.agent.prompt_profile, "standard");
        assert!(cfg.safety.sandbox.enabled);
        assert!(cfg.safety.sandbox.scrub_env);
        assert!(!cfg.safety.sandbox.restrict_network);
        assert!(cfg.ui.anim);
    }

    #[test]
    fn project_config_overrides_defaults() {
        let root = std::env::temp_dir().join(format!("taskcode-config-{}", std::process::id()));
        let dir = root.join(".taskcode");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("config.toml"),
            "[provider]\nkind = \"openai\"\nmodel = \"gpt-test\"\n\n[agent]\nmax_turns = 7\n\n[safety]\nmode = \"auto-edit\"\n",
        )
        .unwrap();
        let cfg = Config::load(&root).unwrap();
        assert_eq!(cfg.provider.kind, "openai");
        assert_eq!(cfg.provider.model, "gpt-test");
        assert_eq!(cfg.agent.max_turns, 7);
        assert_eq!(
            cfg.agent.max_cost_usd, 5.0,
            "untouched fields keep defaults"
        );
        assert_eq!(cfg.safety.mode, Mode::AutoEdit);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn parses_prompt_profile_and_sandbox_section() {
        let value: toml::Value = toml::from_str(
            "[agent]\nprompt_profile = \"architect\"\n\n[safety.sandbox]\nenabled = false\nrestrict_network = true\nscrub_env = false\n",
        )
        .unwrap();
        let mut cfg = Config::default();
        cfg.apply_value(value).unwrap();
        assert_eq!(cfg.agent.prompt_profile, "architect");
        assert!(!cfg.safety.sandbox.enabled);
        assert!(cfg.safety.sandbox.restrict_network);
        assert!(!cfg.safety.sandbox.scrub_env);
        let safety = cfg.safety.sandbox.to_safety_config();
        assert!(!safety.enabled);
        assert!(safety.restrict_network);
    }

    #[test]
    fn sample_config_parses() {
        let value: toml::Value = toml::from_str(Config::sample_toml()).unwrap();
        let mut cfg = Config::default();
        cfg.apply_value(value).unwrap();
        assert_eq!(cfg.provider.kind, "anthropic");
        assert!(
            cfg.mcp_servers.is_empty(),
            "sample has MCP servers commented out"
        );
    }

    #[test]
    fn provider_presets_supply_env_and_base_url() {
        let mut cfg = Config::default();
        cfg.provider.kind = "deepseek".into();
        assert_eq!(cfg.provider.api_key_env_name(), "DEEPSEEK_API_KEY");
        assert_eq!(
            cfg.provider.base_url_or_default(),
            "https://api.deepseek.com/v1"
        );
        assert!(cfg.provider.requires_api_key());

        cfg.provider.kind = "ollama".into();
        assert!(!cfg.provider.requires_api_key());

        cfg.provider.kind = "openai-compatible".into();
        cfg.provider.base_url = Some("http://localhost:8000/v1".into());
        assert_eq!(cfg.provider.api_key_env_name(), "OPENAI_API_KEY");
        assert_eq!(
            cfg.provider.base_url_or_default(),
            "http://localhost:8000/v1"
        );
    }

    #[test]
    fn parses_mcp_servers_and_web_search() {
        let raw = r#"
[web_search]
provider = "tavily"
api_key_env = "TAVILY_API_KEY"

[[mcp_servers]]
name = "fs"
command = "npx"
args = ["-y", "server"]

[[mcp_servers]]
name = "two"
command = "srv"
env = { TOKEN = "x" }
"#;
        let value: toml::Value = toml::from_str(raw).unwrap();
        let mut cfg = Config::default();
        cfg.apply_value(value).unwrap();
        assert_eq!(cfg.web_search.as_ref().unwrap().provider, "tavily");
        assert_eq!(cfg.mcp_servers.len(), 2);
        assert_eq!(cfg.mcp_servers[0].args, vec!["-y", "server"]);
        assert_eq!(
            cfg.mcp_servers[1].env.get("TOKEN").map(|s| s.as_str()),
            Some("x")
        );
    }

    #[test]
    fn parses_saved_provider_profiles() {
        let raw = r#"
[provider]
kind = "openai"
model = "gpt-4o"

[providers.my-vllm]
base_url = "http://localhost:8000/v1"
model = "qwen2.5-coder"
api_key_env = "MY_VLLM_API_KEY"
context_tokens = 32768
input_cost_per_mtok = 0.0
output_cost_per_mtok = 0.0
"#;
        let value: toml::Value = toml::from_str(raw).unwrap();
        let mut cfg = Config::default();
        cfg.apply_value(value).unwrap();
        let profile = cfg.providers.get("my-vllm").expect("profile loaded");
        assert_eq!(profile.kind, "my-vllm");
        assert_eq!(profile.model, "qwen2.5-coder");
        assert_eq!(
            profile.base_url.as_deref(),
            Some("http://localhost:8000/v1")
        );
        assert_eq!(profile.api_key_env.as_deref(), Some("MY_VLLM_API_KEY"));
        assert_eq!(profile.context_tokens, 32768);
    }

    #[test]
    fn save_provider_section_preserves_other_sections_and_profiles() {
        let dir = std::env::temp_dir().join(format!(
            "taskcode-save-provider-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        fs::write(&path, "[agent]\nmax_turns = 7\n").unwrap();

        let mut section = ProviderSection {
            kind: "my-vllm".into(),
            model: "qwen2.5-coder".into(),
            base_url: Some("http://localhost:8000/v1".into()),
            api_key_env: Some("MY_VLLM_API_KEY".into()),
            context_tokens: 32768,
            input_cost_per_mtok: 0.0,
            output_cost_per_mtok: 0.0,
            ..ProviderSection::default()
        };
        save_provider_section(&path, &section, true).unwrap();

        section.kind = "deepseek".into();
        section.model = "deepseek-chat".into();
        section.base_url = None;
        save_provider_section(&path, &section, false).unwrap();

        let text = fs::read_to_string(&path).unwrap();
        let value: toml::Value = toml::from_str(&text).unwrap();
        assert_eq!(value["agent"]["max_turns"].as_integer(), Some(7));
        assert_eq!(value["provider"]["kind"].as_str(), Some("my-vllm"));
        assert_eq!(
            value["provider"]["base_url"].as_str(),
            Some("http://localhost:8000/v1")
        );
        assert_eq!(
            value["providers"]["deepseek"]["model"].as_str(),
            Some("deepseek-chat")
        );
        assert_eq!(
            value["providers"]["my-vllm"]["context_tokens"].as_integer(),
            Some(32768)
        );

        let mut cfg = Config::default();
        cfg.apply_file(&path).unwrap();
        assert_eq!(cfg.provider.kind, "my-vllm");
        assert_eq!(cfg.providers.len(), 2);
        assert_eq!(cfg.providers["my-vllm"].kind, "my-vllm");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn resolves_api_key_from_environment() {
        let env_name = format!("TASKCODE_TEST_KEY_{}", std::process::id());
        std::env::set_var(&env_name, "env-key-value");
        assert_eq!(
            resolve_api_key("definitely-custom-provider", &env_name).as_deref(),
            Some("env-key-value")
        );
        assert_eq!(
            api_key_source("definitely-custom-provider", &env_name),
            Some(KEY_SOURCE_ENV)
        );
        std::env::remove_var(&env_name);
    }
}
