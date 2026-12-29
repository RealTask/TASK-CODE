use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    Plan,
    Ask,
    AutoEdit,
    FullAuto,
}

impl Mode {
    pub fn parse(s: &str) -> Option<Mode> {
        match s.trim().to_ascii_lowercase().replace('_', "-").as_str() {
            "plan" => Some(Mode::Plan),
            "ask" => Some(Mode::Ask),
            "auto-edit" | "autoedit" => Some(Mode::AutoEdit),
            "full-auto" | "fullauto" | "yolo" => Some(Mode::FullAuto),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Mode::Plan => "plan",
            Mode::Ask => "ask",
            Mode::AutoEdit => "auto-edit",
            Mode::FullAuto => "full-auto",
        }
    }

    pub fn cycle(&self) -> Mode {
        match self {
            Mode::Plan => Mode::Ask,
            Mode::Ask => Mode::AutoEdit,
            Mode::AutoEdit => Mode::FullAuto,
            Mode::FullAuto => Mode::Plan,
        }
    }

    pub fn description(&self) -> &'static str {
        match self {
            Mode::Plan => "read-only planning; no edits or commands",
            Mode::Ask => "ask before edits, commands and network access",
            Mode::AutoEdit => "edits inside the project run automatically; commands still ask",
            Mode::FullAuto => "run everything; destructive commands and outside paths still ask",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permission {
    Allow,
    Ask,
    Deny,
}

impl Permission {
    pub fn as_str(&self) -> &'static str {
        match self {
            Permission::Allow => "allow",
            Permission::Ask => "ask",
            Permission::Deny => "deny",
        }
    }
}

const WRITE_TOOLS: &[&str] = &[
    "write_file",
    "edit_file",
    "multi_edit",
    "apply_patch",
    "undo",
    "memory",
    "todo_write",
];

#[derive(Clone, Debug)]
pub struct SafetyPolicy {
    pub mode: Mode,
    pub root: PathBuf,
}

impl SafetyPolicy {
    pub fn new(mode: Mode, root: impl Into<PathBuf>) -> Self {
        Self {
            mode,
            root: root.into(),
        }
    }

    /// Combine a tool's base permission with the active mode and argument inspection.
    /// Returns the effective permission and an optional reason shown to the user.
    pub fn decide(
        &self,
        tool: &str,
        base: Permission,
        args: &serde_json::Value,
    ) -> (Permission, Option<String>) {
        if base == Permission::Deny {
            return (Permission::Deny, Some(format!("tool `{tool}` is disabled")));
        }
        if self.mode == Mode::Plan && base != Permission::Allow {
            return (Permission::Deny, Some("plan mode is read-only".into()));
        }
        if tool == "bash" || tool == "bg_start" {
            let cmd = args.get("command").and_then(|v| v.as_str()).unwrap_or("");
            if is_destructive_command(cmd) {
                return (
                    Permission::Ask,
                    Some(format!("destructive command: {}", first_line(cmd, 80))),
                );
            }
        }
        if let Some(p) = path_arg(args) {
            let resolved = resolve_path(&self.root, &p);
            if !is_inside(&self.root, &resolved) && base != Permission::Allow {
                return (
                    Permission::Ask,
                    Some(format!(
                        "path is outside the project: {}",
                        resolved.display()
                    )),
                );
            }
        }
        match self.mode {
            Mode::Plan | Mode::Ask => (base, None),
            Mode::AutoEdit => {
                if WRITE_TOOLS.contains(&tool) && base == Permission::Ask {
                    (Permission::Allow, None)
                } else {
                    (base, None)
                }
            }
            Mode::FullAuto => match base {
                Permission::Ask => (Permission::Allow, None),
                other => (other, None),
            },
        }
    }
}

fn path_arg(args: &serde_json::Value) -> Option<String> {
    for key in ["path", "file_path", "cwd"] {
        if let Some(s) = args.get(key).and_then(|v| v.as_str()) {
            if !s.is_empty() {
                return Some(s.to_string());
            }
        }
    }
    None
}

fn first_line(s: &str, max: usize) -> String {
    let line = s.lines().next().unwrap_or("").trim();
    if line.chars().count() > max {
        format!("{}…", line.chars().take(max).collect::<String>())
    } else {
        line.to_string()
    }
}

/// Resolve `path` relative to `root` and normalize `..` / `.` lexically.
pub fn resolve_path(root: &Path, path: &str) -> PathBuf {
    let raw = Path::new(path);
    let joined = if raw.is_absolute() {
        raw.to_path_buf()
    } else {
        root.join(raw)
    };
    let mut out = PathBuf::new();
    for comp in joined.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// True when `path` is inside `root` (after resolving symlinks of the deepest existing ancestor).
pub fn is_inside(root: &Path, path: &Path) -> bool {
    let root_canon = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let mut probe = path.to_path_buf();
    let mut tail: Vec<std::ffi::OsString> = Vec::new();
    loop {
        if let Ok(canon) = std::fs::canonicalize(&probe) {
            let mut full = canon;
            for t in tail.iter().rev() {
                full.push(t);
            }
            return full.starts_with(&root_canon);
        }
        match probe.file_name() {
            Some(name) => {
                tail.push(name.to_os_string());
                if !probe.pop() {
                    break;
                }
            }
            None => break,
        }
    }
    path.starts_with(&root_canon)
}

/// Heuristic filter for commands that are destructive in every mode.
pub fn is_destructive_command(cmd: &str) -> bool {
    let lower = cmd.to_ascii_lowercase();
    let compact = lower.split_whitespace().collect::<Vec<_>>().join(" ");
    const HARD: &[&str] = &[
        "git push --force",
        "git push -f",
        "git push --mirror",
        "git reset --hard",
        "git clean -fdx",
        "mkfs",
        "dd if=",
        "shutdown",
        "reboot",
        "poweroff",
        "halt",
        ":(){",
        "> /dev/sd",
        "del /f /s /q",
        "format c:",
        "remove-item -recurse -force",
        "chmod -r 777 /",
        "chown -r",
    ];
    if HARD.iter().any(|p| compact.contains(p)) {
        return true;
    }
    // rm with both recursive and force flags in any order/spelling.
    for segment in compact.split(['&', ';', '|', '\n']) {
        let seg = segment.trim();
        if seg.starts_with("rm ") || seg.contains(" rm ") || seg.starts_with("sudo rm ") {
            let has_r = seg
                .split_whitespace()
                .any(|w| w.starts_with('-') && !w.starts_with("--") && w.contains('r'));
            let has_f = seg
                .split_whitespace()
                .any(|w| w.starts_with('-') && !w.starts_with("--") && w.contains('f'));
            if has_r && has_f {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_parsing_and_cycle() {
        assert_eq!(Mode::parse("auto_edit"), Some(Mode::AutoEdit));
        assert_eq!(Mode::parse("full-auto"), Some(Mode::FullAuto));
        assert_eq!(Mode::parse("nope"), None);
        assert_eq!(Mode::FullAuto.cycle(), Mode::Plan);
    }

    #[test]
    fn plan_mode_denies_writes() {
        let p = SafetyPolicy::new(Mode::Plan, "/tmp/project");
        let (perm, _) = p.decide(
            "write_file",
            Permission::Ask,
            &serde_json::json!({"path": "a.txt"}),
        );
        assert_eq!(perm, Permission::Deny);
        let (perm, _) = p.decide(
            "read_file",
            Permission::Allow,
            &serde_json::json!({"path": "a.txt"}),
        );
        assert_eq!(perm, Permission::Allow);
    }

    #[test]
    fn destructive_command_always_asks() {
        let p = SafetyPolicy::new(Mode::FullAuto, "/tmp/project");
        let (perm, reason) = p.decide(
            "bash",
            Permission::Ask,
            &serde_json::json!({"command": "rm -rf build"}),
        );
        assert_eq!(perm, Permission::Ask);
        assert!(reason.unwrap().contains("destructive"));
    }

    #[test]
    fn auto_edit_allows_edits_but_not_shell() {
        let p = SafetyPolicy::new(Mode::AutoEdit, "/tmp/project");
        let (edit, _) = p.decide(
            "edit_file",
            Permission::Ask,
            &serde_json::json!({"path": "src/lib.rs"}),
        );
        assert_eq!(edit, Permission::Allow);
        let (shell, _) = p.decide(
            "bash",
            Permission::Ask,
            &serde_json::json!({"command": "cargo test"}),
        );
        assert_eq!(shell, Permission::Ask);
    }

    #[test]
    fn outside_path_requires_approval_even_in_full_auto() {
        let p = SafetyPolicy::new(Mode::FullAuto, "/tmp/project");
        let (perm, _) = p.decide(
            "write_file",
            Permission::Ask,
            &serde_json::json!({"path": "../outside.txt"}),
        );
        assert_eq!(perm, Permission::Ask);
    }

    #[test]
    fn resolves_relative_paths() {
        let root = Path::new("/tmp/project");
        assert_eq!(
            resolve_path(root, "src/main.rs"),
            PathBuf::from("/tmp/project/src/main.rs")
        );
        assert_eq!(
            resolve_path(root, "../other/x"),
            PathBuf::from("/tmp/other/x")
        );
        assert!(is_inside(root, &resolve_path(root, "a/b")));
        assert!(!is_inside(root, &resolve_path(root, "../a")));
    }

    #[test]
    fn detects_destructive_commands() {
        assert!(is_destructive_command("rm -rf /tmp/x"));
        assert!(is_destructive_command("sudo rm -r -f build"));
        assert!(is_destructive_command("git push --force origin main"));
        assert!(!is_destructive_command("rm file.txt"));
        assert!(!is_destructive_command("cargo test"));
    }
}
