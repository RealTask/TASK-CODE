//! Provider manager state: provider list, edit form, validation and
//! connection-test status. Kept UI-framework-free so it can be unit-tested.

/// One provider shown in the `/provider` menu.
#[derive(Clone, Debug, PartialEq)]
pub struct ProviderEntry {
    /// Canonical provider name (preset kind or custom profile name).
    pub kind: String,
    /// Human-friendly label.
    pub label: String,
    /// Short description shown in the details panel.
    pub description: String,
    /// Effective base URL.
    pub base_url: String,
    /// Configured model (may be `taskcode-default`).
    pub model: String,
    /// Model used when `model` is the default alias.
    pub default_model: String,
    /// Environment variable that holds the API key.
    pub api_key_env: String,
    /// Where the key comes from: `env`, `saved` or empty when missing.
    pub key_source: String,
    /// Whether this is the active `[provider]`.
    pub active: bool,
    /// Custom OpenAI-compatible endpoint (not a built-in preset).
    pub custom: bool,
    /// Whether an API key is required to use this provider.
    pub requires_key: bool,
    /// Wire protocol label: `anthropic`, `openai`, `ollama` or `mock`.
    pub api_style: String,
    pub context_tokens: u32,
    pub input_cost_per_mtok: f64,
    pub output_cost_per_mtok: f64,
}

impl ProviderEntry {
    pub fn has_key(&self) -> bool {
        !self.key_source.is_empty()
    }

    pub fn key_label(&self) -> String {
        match self.key_source.as_str() {
            "env" => format!("key ✓ env {}", self.api_key_env),
            "saved" => "key ✓ saved".to_string(),
            _ if self.requires_key => "key — missing".to_string(),
            _ => "no key needed".to_string(),
        }
    }
}

/// Field indices in the provider edit form.
pub const FIELD_KIND: usize = 0;
pub const FIELD_BASE_URL: usize = 1;
pub const FIELD_MODEL: usize = 2;
pub const FIELD_API_KEY: usize = 3;
pub const FIELD_API_KEY_ENV: usize = 4;
pub const FIELD_CONTEXT: usize = 5;
pub const FIELD_INPUT_COST: usize = 6;
pub const FIELD_OUTPUT_COST: usize = 7;
pub const FIELD_COUNT: usize = 8;

pub const FIELD_LABELS: [&str; FIELD_COUNT] = [
    "Name",
    "Base URL",
    "Model",
    "API key",
    "API key env",
    "Context tokens",
    "Input $/MTok",
    "Output $/MTok",
];

/// Result of a connection test.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProviderTestState {
    Running,
    Passed(String),
    Failed(String),
}

/// Which screen the provider manager overlay is showing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProviderScreen {
    List,
    Form,
}

/// Editable provider form.
#[derive(Clone, Debug)]
pub struct ProviderForm {
    pub original_kind: String,
    pub custom: bool,
    pub requires_key: bool,
    pub fields: Vec<String>,
    pub focus: usize,
    pub cursor: usize,
    pub has_stored_key: bool,
    pub key_source: String,
    pub error: Option<String>,
    pub test: Option<ProviderTestState>,
}

/// Values submitted from the provider form.
#[derive(Clone, Debug, PartialEq)]
pub struct ProviderFormData {
    pub kind: String,
    pub base_url: Option<String>,
    pub model: String,
    /// Newly typed API key, or `None` to keep the existing key.
    pub api_key: Option<String>,
    pub api_key_env: Option<String>,
    pub context_tokens: u32,
    pub input_cost_per_mtok: f64,
    pub output_cost_per_mtok: f64,
    pub custom: bool,
}

impl ProviderFormData {
    /// Build test/submit data from an existing list entry without changing it.
    pub fn from_entry(entry: &ProviderEntry) -> Self {
        Self {
            kind: entry.kind.clone(),
            base_url: if entry.base_url.trim().is_empty() {
                None
            } else {
                Some(entry.base_url.clone())
            },
            model: entry.model.clone(),
            api_key: None,
            api_key_env: if entry.api_key_env.trim().is_empty() {
                None
            } else {
                Some(entry.api_key_env.clone())
            },
            context_tokens: entry.context_tokens,
            input_cost_per_mtok: entry.input_cost_per_mtok,
            output_cost_per_mtok: entry.output_cost_per_mtok,
            custom: entry.custom,
        }
    }
}

fn format_number(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{value:.0}")
    } else {
        let text = format!("{value:.4}");
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

impl ProviderForm {
    pub fn from_entry(entry: &ProviderEntry) -> Self {
        let mut fields = vec![String::new(); FIELD_COUNT];
        fields[FIELD_KIND] = entry.kind.clone();
        fields[FIELD_BASE_URL] = entry.base_url.clone();
        fields[FIELD_MODEL] = entry.model.clone();
        fields[FIELD_API_KEY_ENV] = entry.api_key_env.clone();
        fields[FIELD_CONTEXT] = entry.context_tokens.to_string();
        fields[FIELD_INPUT_COST] = format_number(entry.input_cost_per_mtok);
        fields[FIELD_OUTPUT_COST] = format_number(entry.output_cost_per_mtok);
        Self {
            original_kind: entry.kind.clone(),
            custom: entry.custom,
            requires_key: entry.requires_key,
            fields,
            focus: if entry.custom {
                FIELD_KIND
            } else {
                FIELD_BASE_URL
            },
            cursor: if entry.custom {
                entry.kind.chars().count()
            } else {
                entry.base_url.chars().count()
            },
            has_stored_key: entry.has_key(),
            key_source: entry.key_source.clone(),
            error: None,
            test: None,
        }
    }

    pub fn new_custom() -> Self {
        let mut fields = vec![String::new(); FIELD_COUNT];
        fields[FIELD_KIND] = "custom".into();
        fields[FIELD_MODEL] = "taskcode-default".into();
        fields[FIELD_API_KEY_ENV] = "TASKCODE_API_KEY".into();
        fields[FIELD_CONTEXT] = "128000".into();
        fields[FIELD_INPUT_COST] = "0".into();
        fields[FIELD_OUTPUT_COST] = "0".into();
        Self {
            original_kind: String::new(),
            custom: true,
            requires_key: false,
            fields,
            focus: FIELD_KIND,
            cursor: "custom".chars().count(),
            has_stored_key: false,
            key_source: String::new(),
            error: None,
            test: None,
        }
    }

    pub fn field(&self, index: usize) -> &str {
        self.fields.get(index).map(String::as_str).unwrap_or("")
    }

    pub fn editable(&self, index: usize) -> bool {
        index != FIELD_KIND || self.custom
    }

    pub fn focused(&self) -> &str {
        self.field(self.focus)
    }

    pub fn focused_editable(&self) -> bool {
        self.editable(self.focus)
    }

    /// Byte offset of the cursor inside the focused field.
    pub fn cursor_byte(&self) -> usize {
        self.focused()
            .char_indices()
            .nth(self.cursor)
            .map(|(i, _)| i)
            .unwrap_or(self.focused().len())
    }

    pub fn next_field(&mut self) {
        for step in 1..=FIELD_COUNT {
            let index = (self.focus + step) % FIELD_COUNT;
            if self.editable(index) {
                self.set_focus(index);
                return;
            }
        }
    }

    pub fn prev_field(&mut self) {
        for step in 1..=FIELD_COUNT {
            let index = (self.focus + FIELD_COUNT - step) % FIELD_COUNT;
            if self.editable(index) {
                self.set_focus(index);
                return;
            }
        }
    }

    pub fn set_focus(&mut self, index: usize) {
        self.focus = index;
        self.cursor = self.field(index).chars().count();
    }

    pub fn focus_is_last(&self) -> bool {
        (self.focus + 1..FIELD_COUNT).all(|i| !self.editable(i))
    }

    fn is_numeric(&self, index: usize) -> bool {
        index == FIELD_CONTEXT || index == FIELD_INPUT_COST || index == FIELD_OUTPUT_COST
    }

    pub fn insert_char(&mut self, c: char) {
        if !self.focused_editable() {
            return;
        }
        if self.is_numeric(self.focus) {
            let ok = c.is_ascii_digit() || (c == '.' && self.focus != FIELD_CONTEXT);
            if !ok {
                return;
            }
        }
        let byte = self.cursor_byte();
        let field = &mut self.fields[self.focus];
        field.insert(byte, c);
        self.cursor += 1;
        self.error = None;
    }

    pub fn backspace(&mut self) {
        if !self.focused_editable() || self.cursor == 0 {
            return;
        }
        let byte = self.cursor_byte();
        let prev = self.focused()[..byte]
            .char_indices()
            .last()
            .map(|(i, _)| i)
            .unwrap_or(0);
        self.fields[self.focus].remove(prev);
        self.cursor -= 1;
        self.error = None;
    }

    pub fn delete(&mut self) {
        if !self.focused_editable() {
            return;
        }
        let byte = self.cursor_byte();
        if byte < self.focused().len() {
            self.fields[self.focus].remove(byte);
            self.error = None;
        }
    }

    pub fn move_left(&mut self) {
        self.cursor = self.cursor.saturating_sub(1);
    }

    pub fn move_right(&mut self) {
        let len = self.focused().chars().count();
        if self.cursor < len {
            self.cursor += 1;
        }
    }

    pub fn move_home(&mut self) {
        self.cursor = 0;
    }

    pub fn move_end(&mut self) {
        self.cursor = self.focused().chars().count();
    }

    pub fn clear_focused(&mut self) {
        if self.focused_editable() {
            self.fields[self.focus].clear();
            self.cursor = 0;
            self.error = None;
        }
    }

    /// Validate the form and produce values for persistence / connection tests.
    pub fn submit(&self) -> Result<ProviderFormData, String> {
        let kind = self.field(FIELD_KIND).trim().to_ascii_lowercase();
        if kind.is_empty() {
            return Err("provider name is required".into());
        }
        if self.custom {
            if kind.len() > 48 {
                return Err("provider name is too long (max 48 characters)".into());
            }
            if !kind
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
            {
                return Err(
                    "provider name may only contain letters, digits, '-', '_' and '.'".into(),
                );
            }
        }
        let base_url = self.field(FIELD_BASE_URL).trim().to_string();
        if self.custom && base_url.is_empty() {
            return Err("base URL is required for a custom provider".into());
        }
        if !base_url.is_empty()
            && !(base_url.starts_with("http://") || base_url.starts_with("https://"))
        {
            return Err("base URL must start with http:// or https://".into());
        }
        let model = {
            let model = self.field(FIELD_MODEL).trim();
            if model.is_empty() {
                "taskcode-default".to_string()
            } else {
                model.to_string()
            }
        };
        let api_key = {
            let key = self.field(FIELD_API_KEY).trim();
            if key.is_empty() {
                None
            } else {
                Some(key.to_string())
            }
        };
        let api_key_env = {
            let env = self.field(FIELD_API_KEY_ENV).trim();
            if env.is_empty() {
                None
            } else {
                if !env.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                    return Err("API key env must contain only letters, digits and '_'".into());
                }
                Some(env.to_string())
            }
        };
        let context_tokens = match self.field(FIELD_CONTEXT).trim() {
            "" => 200_000,
            text => text
                .parse::<u32>()
                .map_err(|_| "context tokens must be a whole number".to_string())?,
        };
        if context_tokens == 0 {
            return Err("context tokens must be greater than zero".into());
        }
        let parse_cost = |index: usize, label: &str| -> Result<f64, String> {
            let text = self.field(index).trim();
            if text.is_empty() {
                return Ok(0.0);
            }
            let value = text
                .parse::<f64>()
                .map_err(|_| format!("{label} must be a number"))?;
            if !value.is_finite() || value < 0.0 {
                return Err(format!("{label} must be zero or greater"));
            }
            Ok(value)
        };
        let input_cost_per_mtok = parse_cost(FIELD_INPUT_COST, "input cost")?;
        let output_cost_per_mtok = parse_cost(FIELD_OUTPUT_COST, "output cost")?;
        Ok(ProviderFormData {
            kind,
            base_url: if base_url.is_empty() {
                None
            } else {
                Some(base_url)
            },
            model,
            api_key,
            api_key_env,
            context_tokens,
            input_cost_per_mtok,
            output_cost_per_mtok,
            custom: self.custom,
        })
    }
}

/// State of the `/provider` overlay.
#[derive(Clone, Debug)]
pub struct ProviderManager {
    pub entries: Vec<ProviderEntry>,
    /// Index into `entries`, or `entries.len()` for the "Add" row.
    pub selected: usize,
    pub screen: ProviderScreen,
    pub form: Option<ProviderForm>,
    pub test: Option<ProviderTestState>,
    pub scroll: usize,
}

impl Default for ProviderManager {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            selected: 0,
            screen: ProviderScreen::List,
            form: None,
            test: None,
            scroll: 0,
        }
    }
}

impl ProviderManager {
    /// Open the list screen with fresh entries, selecting the active provider.
    pub fn open(&mut self, entries: Vec<ProviderEntry>) {
        self.entries = entries;
        self.selected = self.entries.iter().position(|e| e.active).unwrap_or(0);
        self.screen = ProviderScreen::List;
        self.form = None;
        self.test = None;
        self.scroll = 0;
    }

    /// Replace entries in place while keeping the current selection on the
    /// same provider when possible (used after saving a provider).
    pub fn refresh_entries(&mut self, entries: Vec<ProviderEntry>, keep_kind: Option<&str>) {
        let previous_kind = keep_kind
            .map(String::from)
            .or_else(|| self.selected_entry().map(|e| e.kind.clone()));
        self.entries = entries;
        if let Some(kind) = previous_kind {
            if let Some(index) = self.entries.iter().position(|e| e.kind == kind) {
                self.selected = index;
                return;
            }
        }
        self.selected = self
            .entries
            .iter()
            .position(|e| e.active)
            .unwrap_or(0)
            .min(self.entries.len());
    }

    pub fn list_len(&self) -> usize {
        self.entries.len() + 1
    }

    pub fn is_add_row(&self) -> bool {
        self.selected >= self.entries.len()
    }

    pub fn selected_entry(&self) -> Option<&ProviderEntry> {
        self.entries.get(self.selected)
    }

    pub fn select(&mut self, delta: isize) {
        let len = self.list_len() as isize;
        if len <= 0 {
            return;
        }
        self.selected = (self.selected as isize + delta).rem_euclid(len) as usize;
        self.test = None;
    }

    pub fn open_edit_selected(&mut self) {
        if self.is_add_row() {
            self.open_add_custom();
            return;
        }
        if let Some(entry) = self.selected_entry() {
            self.form = Some(ProviderForm::from_entry(entry));
            self.screen = ProviderScreen::Form;
            self.test = None;
        }
    }

    pub fn open_add_custom(&mut self) {
        self.form = Some(ProviderForm::new_custom());
        self.screen = ProviderScreen::Form;
        self.test = None;
    }

    pub fn back_to_list(&mut self) {
        self.screen = ProviderScreen::List;
        self.form = None;
        self.test = None;
    }

    pub fn submit_form(&mut self) -> Result<ProviderFormData, String> {
        let result = match &self.form {
            Some(form) => form.submit(),
            None => Err("no provider form is open".into()),
        };
        if let Err(message) = &result {
            if let Some(form) = &mut self.form {
                form.error = Some(message.clone());
            }
        }
        result
    }

    pub fn set_form_error(&mut self, message: impl Into<String>) {
        if let Some(form) = &mut self.form {
            form.error = Some(message.into());
        }
    }

    pub fn set_form_test(&mut self, state: ProviderTestState) {
        self.test = Some(state.clone());
        if let Some(form) = &mut self.form {
            form.test = Some(state);
        }
    }

    pub fn form_insert_char(&mut self, c: char) {
        if let Some(form) = &mut self.form {
            form.insert_char(c);
        }
    }

    pub fn form_backspace(&mut self) {
        if let Some(form) = &mut self.form {
            form.backspace();
        }
    }

    pub fn form_delete(&mut self) {
        if let Some(form) = &mut self.form {
            form.delete();
        }
    }

    pub fn form_move_left(&mut self) {
        if let Some(form) = &mut self.form {
            form.move_left();
        }
    }

    pub fn form_move_right(&mut self) {
        if let Some(form) = &mut self.form {
            form.move_right();
        }
    }

    pub fn form_move_home(&mut self) {
        if let Some(form) = &mut self.form {
            form.move_home();
        }
    }

    pub fn form_move_end(&mut self) {
        if let Some(form) = &mut self.form {
            form.move_end();
        }
    }

    pub fn form_next_field(&mut self) {
        if let Some(form) = &mut self.form {
            form.next_field();
        }
    }

    pub fn form_prev_field(&mut self) {
        if let Some(form) = &mut self.form {
            form.prev_field();
        }
    }

    pub fn form_clear_focused(&mut self) {
        if let Some(form) = &mut self.form {
            form.clear_focused();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(kind: &str, active: bool, custom: bool) -> ProviderEntry {
        ProviderEntry {
            kind: kind.into(),
            label: kind.into(),
            description: String::new(),
            base_url: if custom {
                "http://localhost:8000/v1".into()
            } else {
                "https://api.openai.com/v1".into()
            },
            model: "taskcode-default".into(),
            default_model: "gpt-4o".into(),
            api_key_env: "OPENAI_API_KEY".into(),
            key_source: if active {
                "saved".into()
            } else {
                String::new()
            },
            active,
            custom,
            requires_key: !custom,
            api_style: "openai".into(),
            context_tokens: 128_000,
            input_cost_per_mtok: 2.5,
            output_cost_per_mtok: 10.0,
        }
    }

    #[test]
    fn opens_on_active_provider_and_navigates_including_add_row() {
        let mut manager = ProviderManager::default();
        manager.open(vec![
            entry("anthropic", false, false),
            entry("openai", true, false),
            entry("my-vllm", false, true),
        ]);
        assert_eq!(manager.selected, 1);
        assert!(manager.selected_entry().unwrap().active);
        manager.select(1);
        assert_eq!(manager.selected, 2);
        manager.select(1);
        assert!(manager.is_add_row());
        manager.select(1);
        assert_eq!(manager.selected, 0, "wraps around");
        manager.select(-1);
        assert!(manager.is_add_row());
    }

    #[test]
    fn add_custom_form_validates_openai_compatible_setup() {
        let mut manager = ProviderManager::default();
        manager.open(vec![]);
        manager.open_add_custom();
        let mut form = manager.form.take().unwrap();
        form.fields[FIELD_BASE_URL] = "localhost:8000/v1".into();
        assert!(form.submit().unwrap_err().contains("http://"));

        form.fields[FIELD_KIND] = "my vllm".into();
        assert!(form.submit().unwrap_err().contains("name"));

        form.fields[FIELD_KIND] = "my-vllm".into();
        form.fields[FIELD_BASE_URL] = "http://localhost:8000/v1".into();
        form.fields[FIELD_MODEL] = "qwen2.5-coder".into();
        form.fields[FIELD_API_KEY] = "secret-key".into();
        let data = form.submit().unwrap();
        assert_eq!(data.kind, "my-vllm");
        assert_eq!(data.base_url.as_deref(), Some("http://localhost:8000/v1"));
        assert_eq!(data.model, "qwen2.5-coder");
        assert_eq!(data.api_key.as_deref(), Some("secret-key"));
        assert_eq!(data.context_tokens, 128_000);
        assert_eq!(data.input_cost_per_mtok, 0.0);
        assert!(data.custom);
    }

    #[test]
    fn form_edits_fields_with_cursor_and_skips_locked_kind() {
        let mut form = ProviderForm::from_entry(&entry("openai", true, false));
        assert_eq!(form.focus, FIELD_BASE_URL);
        form.clear_focused();
        for c in "https://example.test/v1".chars() {
            form.insert_char(c);
        }
        form.move_left();
        form.insert_char('x');
        assert_eq!(form.focused(), "https://example.test/vx1");
        form.backspace();
        assert_eq!(form.focused(), "https://example.test/v1");
        form.prev_field();
        assert_eq!(
            form.focus, FIELD_OUTPUT_COST,
            "built-in kind field is not editable"
        );
        form.next_field();
        assert_eq!(form.focus, FIELD_BASE_URL);
        assert!(!form.editable(FIELD_KIND));
    }

    #[test]
    fn numeric_fields_only_accept_numbers() {
        let mut form = ProviderForm::new_custom();
        form.set_focus(FIELD_CONTEXT);
        form.clear_focused();
        for c in "12x8k".chars() {
            form.insert_char(c);
        }
        assert_eq!(form.field(FIELD_CONTEXT), "128");
        form.set_focus(FIELD_INPUT_COST);
        form.clear_focused();
        for c in "0.25abc".chars() {
            form.insert_char(c);
        }
        assert_eq!(form.field(FIELD_INPUT_COST), "0.25");
    }

    #[test]
    fn saved_key_is_kept_when_key_field_is_blank() {
        let form = ProviderForm::from_entry(&entry("openai", true, false));
        assert!(form.has_stored_key);
        let data = form.submit().unwrap();
        assert!(data.api_key.is_none());
        assert_eq!(data.kind, "openai");
        assert_eq!(data.model, "taskcode-default");
    }
}
