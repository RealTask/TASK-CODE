//! Custom slash commands loaded from `.taskcode/commands/*.md` in the project
//! and `~/.taskcode/commands/*.md` in the home directory.
//!
//! A command file is Markdown with front matter:
//!
//! ```markdown
//! ---
//! description: Review the current diff and list real bugs
//! argument-hint: [path]
//! ---
//!
//! Review the changes under $ARGUMENTS. Focus on correctness and security.
//! ```
//!
//! The body may use `$ARGUMENTS` (all arguments) and `$1` .. `$9` (positional
//! arguments). When no placeholder is present, non-empty arguments are appended
//! to the expanded prompt.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CustomCommand {
    pub name: String,
    pub description: String,
    pub argument_hint: Option<String>,
    pub template: String,
    pub path: Option<PathBuf>,
}

#[derive(Clone, Debug, Default)]
pub struct CommandRegistry {
    commands: BTreeMap<String, CustomCommand>,
}

impl CommandRegistry {
    /// Load user commands first, then project commands (project wins by name).
    pub fn load(project_root: &Path) -> CommandRegistry {
        let mut registry = CommandRegistry::default();
        let home = crate::config::home_dir();
        registry.load_dir(&home.join(".taskcode").join("commands"));
        registry.load_dir(&project_root.join(".taskcode").join("commands"));
        registry
    }

    fn load_dir(&mut self, dir: &Path) {
        let Ok(read) = fs::read_dir(dir) else {
            return;
        };
        let mut paths: Vec<PathBuf> = read
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.path())
            .filter(|path| path.is_file())
            .filter(|path| {
                path.extension()
                    .map(|ext| ext.eq_ignore_ascii_case("md"))
                    .unwrap_or(false)
            })
            .collect();
        paths.sort();
        for path in paths {
            let Ok(raw) = fs::read_to_string(&path) else {
                continue;
            };
            let fallback_name = path
                .file_stem()
                .map(|stem| stem.to_string_lossy().to_string())
                .unwrap_or_default();
            if let Some(command) = parse_command(&raw, &fallback_name, &path) {
                self.commands.insert(command.name.clone(), command);
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }

    pub fn len(&self) -> usize {
        self.commands.len()
    }

    pub fn list(&self) -> Vec<&CustomCommand> {
        self.commands.values().collect()
    }

    pub fn get(&self, name: &str) -> Option<&CustomCommand> {
        self.commands.get(name)
    }

    /// Expand a command with raw argument text. Returns `None` if unknown.
    pub fn expand(&self, name: &str, args: &str) -> Option<String> {
        self.commands.get(name).map(|command| command.expand(args))
    }

    /// Create a starter command file in `.taskcode/commands/<name>.md`.
    pub fn create_project_command(project_root: &Path, name: &str) -> anyhow::Result<PathBuf> {
        let clean = name.trim();
        if clean.is_empty()
            || !clean
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            anyhow::bail!("command name must contain only letters, digits, '-' or '_'");
        }
        let dir = project_root.join(".taskcode").join("commands");
        fs::create_dir_all(&dir)?;
        let path = dir.join(format!("{clean}.md"));
        if path.exists() {
            anyhow::bail!("command `{clean}` already exists at {}", path.display());
        }
        let template = format!(
            "---\ndescription: Describe what this command does\nargument-hint: [arguments]\n---\n\n{clean}: $ARGUMENTS\n"
        );
        fs::write(&path, template)?;
        Ok(path)
    }
}

impl CustomCommand {
    /// Expand `$ARGUMENTS`, `$1`..`$9` and append arguments when there is no placeholder.
    pub fn expand(&self, args: &str) -> String {
        let args = args.trim();
        let tokens = split_args(args);
        let mut out = String::with_capacity(self.template.len() + args.len());
        let mut used_placeholder = false;
        let bytes = self.template.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() {
            let ch = self.template[i..].chars().next().unwrap_or('\0');
            if ch != '$' {
                out.push(ch);
                i += ch.len_utf8();
                continue;
            }
            let rest = &self.template[i + 1..];
            if rest.starts_with("ARGUMENTS") {
                out.push_str(args);
                used_placeholder = true;
                i += 1 + "ARGUMENTS".len();
            } else if let Some(after) = rest.strip_prefix('{') {
                if let Some(end) = after.find('}') {
                    let inner = &after[..end];
                    if inner == "ARGUMENTS" {
                        out.push_str(args);
                        used_placeholder = true;
                        i += 1 + 1 + end + 1;
                        continue;
                    }
                    if let Some(index) = positional_index(inner) {
                        if let Some(token) = tokens.get(index) {
                            out.push_str(token);
                        }
                        used_placeholder = true;
                        i += 1 + 1 + end + 1;
                        continue;
                    }
                }
                out.push('$');
                i += 1;
            } else if let Some(ch) = rest.chars().next() {
                let single_digit = ch.is_ascii_digit()
                    && ch != '0'
                    && !rest
                        .chars()
                        .nth(1)
                        .map(|next| next.is_ascii_digit())
                        .unwrap_or(false);
                if single_digit {
                    let index = ch.to_digit(10).unwrap_or(1) as usize - 1;
                    if let Some(token) = tokens.get(index) {
                        out.push_str(token);
                    }
                    used_placeholder = true;
                    i += 2;
                } else {
                    out.push('$');
                    i += 1;
                }
            } else {
                out.push('$');
                i += 1;
            }
        }
        if !used_placeholder && !args.is_empty() {
            if !out.ends_with('\n') {
                out.push_str("\n\n");
            }
            out.push_str(args);
        }
        out
    }
}

fn positional_index(text: &str) -> Option<usize> {
    let mut chars = text.chars();
    let first = chars.next()?;
    if !first.is_ascii_digit() || first == '0' {
        return None;
    }
    if chars.next().is_some() {
        return None;
    }
    Some(first.to_digit(10)? as usize - 1)
}

/// Split arguments on whitespace, keeping single- or double-quoted groups together.
pub fn split_args(input: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut has_token = false;
    for ch in input.chars() {
        match quote {
            Some(q) => {
                if ch == q {
                    quote = None;
                } else {
                    current.push(ch);
                }
            }
            None => match ch {
                '"' | '\'' => {
                    quote = Some(ch);
                    has_token = true;
                }
                c if c.is_whitespace() => {
                    if has_token || !current.is_empty() {
                        tokens.push(std::mem::take(&mut current));
                        has_token = false;
                    }
                }
                c => {
                    current.push(c);
                    has_token = true;
                }
            },
        }
    }
    if has_token || !current.is_empty() {
        tokens.push(current);
    }
    tokens
}

fn front_matter(raw: &str) -> Option<&str> {
    let trimmed = raw.trim_start_matches('\u{feff}');
    let rest = trimmed.strip_prefix("---")?;
    let end = rest.find("\n---")?;
    Some(&rest[..end])
}

fn parse_command(raw: &str, fallback_name: &str, path: &Path) -> Option<CustomCommand> {
    let trimmed = raw.trim_start_matches('\u{feff}');
    let (front, body) = match front_matter(trimmed) {
        Some(front) => {
            let after = &trimmed[trimmed
                .find("\n---")
                .map(|i| i + 4)
                .unwrap_or(trimmed.len())..];
            (
                front.to_string(),
                after.trim_start_matches('\n').trim().to_string(),
            )
        }
        None => (String::new(), trimmed.trim().to_string()),
    };
    if body.is_empty() {
        return None;
    }
    let mut name = fallback_name.to_string();
    let mut description = String::new();
    let mut argument_hint = None;
    for line in front.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let value = value
            .trim()
            .trim_matches('"')
            .trim_matches('\'')
            .to_string();
        match key.trim() {
            "name" if !value.is_empty() => name = value,
            "description" => description = value,
            "argument-hint" | "argument_hint" if !value.is_empty() => {
                argument_hint = Some(value);
            }
            _ => {}
        }
    }
    if description.is_empty() {
        description = body
            .lines()
            .map(|line| line.trim())
            .find(|line| !line.is_empty())
            .unwrap_or("Custom command")
            .chars()
            .take(100)
            .collect();
    }
    Some(CustomCommand {
        name,
        description,
        argument_hint,
        template: body,
        path: Some(path.to_path_buf()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("taskcode-cmd-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn loads_project_commands_and_expands_arguments() {
        let root = temp_root("load");
        let dir = root.join(".taskcode").join("commands");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("review.md"),
            "---\ndescription: Review changes\nargument-hint: [path]\n---\n\nReview $1 with mode $2. All: $ARGUMENTS\n",
        )
        .unwrap();
        fs::write(
            dir.join("plain.md"),
            "---\ndescription: No placeholder\n---\n\nSummarize the repository.\n",
        )
        .unwrap();
        let registry = CommandRegistry::load(&root);
        assert_eq!(registry.len(), 2);
        let review = registry.get("review").unwrap();
        assert_eq!(review.description, "Review changes");
        assert_eq!(review.argument_hint.as_deref(), Some("[path]"));
        assert_eq!(
            review.expand("src/lib.rs careful"),
            "Review src/lib.rs with mode careful. All: src/lib.rs careful"
        );
        assert_eq!(
            registry.expand("plain", "extra context").unwrap(),
            "Summarize the repository.\n\nextra context"
        );
        assert_eq!(
            registry.expand("plain", "  ").unwrap(),
            "Summarize the repository."
        );
        assert!(registry.expand("missing", "x").is_none());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn quoted_arguments_stay_together() {
        assert_eq!(
            split_args("one \"two words\" 'three words' four"),
            vec!["one", "two words", "three words", "four"]
        );
        assert!(split_args("   ").is_empty());
    }

    #[test]
    fn braced_placeholders_and_project_override() {
        let root = temp_root("override");
        let dir = root.join(".taskcode").join("commands");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("fix.md"),
            "---\ndescription: Fix tests\n---\n\nFix ${1} and ${ARGUMENTS}\n",
        )
        .unwrap();
        let registry = CommandRegistry::load(&root);
        let command = registry.get("fix").unwrap();
        assert_eq!(command.expand("a.rs b.rs"), "Fix a.rs and a.rs b.rs");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn creates_starter_command_and_rejects_bad_names() {
        let root = temp_root("new");
        let path = CommandRegistry::create_project_command(&root, "ship").unwrap();
        assert!(path.exists());
        assert!(CommandRegistry::create_project_command(&root, "ship").is_err());
        assert!(CommandRegistry::create_project_command(&root, "../evil").is_err());
        let _ = fs::remove_dir_all(&root);
    }
}
