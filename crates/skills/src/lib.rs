//! Skill loading: built-in skills, user skills (`~/.taskcode/skills`) and
//! project skills (`.taskcode/skills`). Each skill is a folder with `SKILL.md`
//! containing YAML-ish front matter (`name`, `description`) and a body.

use anyhow::{bail, Context, Result};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkillSource {
    Builtin,
    User,
    Project,
}

impl SkillSource {
    pub fn as_str(&self) -> &'static str {
        match self {
            SkillSource::Builtin => "builtin",
            SkillSource::User => "user",
            SkillSource::Project => "project",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Skill {
    pub name: String,
    pub description: String,
    pub body: String,
    pub source: SkillSource,
    pub path: Option<PathBuf>,
}

const BUILTINS: &[(&str, &str)] = &[
    ("planner", include_str!("../builtin/planner/SKILL.md")),
    ("debug", include_str!("../builtin/debug/SKILL.md")),
    (
        "code-review",
        include_str!("../builtin/code-review/SKILL.md"),
    ),
    (
        "test-writer",
        include_str!("../builtin/test-writer/SKILL.md"),
    ),
    ("refactor", include_str!("../builtin/refactor/SKILL.md")),
    ("git-commit", include_str!("../builtin/git-commit/SKILL.md")),
    (
        "docs-writer",
        include_str!("../builtin/docs-writer/SKILL.md"),
    ),
    (
        "security-audit",
        include_str!("../builtin/security-audit/SKILL.md"),
    ),
    (
        "rust-expert",
        include_str!("../builtin/rust-expert/SKILL.md"),
    ),
    (
        "frontend-design",
        include_str!("../builtin/frontend-design/SKILL.md"),
    ),
    ("api-design", include_str!("../builtin/api-design/SKILL.md")),
    (
        "performance",
        include_str!("../builtin/performance/SKILL.md"),
    ),
    ("migration", include_str!("../builtin/migration/SKILL.md")),
    ("release", include_str!("../builtin/release/SKILL.md")),
];

#[derive(Debug, Clone, Default)]
pub struct SkillRegistry {
    skills: BTreeMap<String, Skill>,
}

impl SkillRegistry {
    /// Load built-ins, then user, then project skills (later sources override by name).
    pub fn load(project_root: &Path) -> SkillRegistry {
        let mut reg = SkillRegistry::default();
        for (name, raw) in BUILTINS {
            let (description, body) =
                parse_skill(raw).unwrap_or_else(|_| (String::new(), raw.to_string()));
            reg.insert(Skill {
                name: (*name).to_string(),
                description,
                body,
                source: SkillSource::Builtin,
                path: None,
            });
        }
        if let Some(home) = directories_home() {
            reg.load_dir(&home.join(".taskcode").join("skills"), SkillSource::User);
        }
        reg.load_dir(
            &project_root.join(".taskcode").join("skills"),
            SkillSource::Project,
        );
        reg
    }

    fn load_dir(&mut self, dir: &Path, source: SkillSource) {
        let Ok(read) = fs::read_dir(dir) else { return };
        for entry in read.filter_map(|e| e.ok()) {
            let path = entry.path();
            let skill_file = if path.is_dir() {
                path.join("SKILL.md")
            } else {
                path.clone()
            };
            if skill_file
                .file_name()
                .map(|n| n != "SKILL.md")
                .unwrap_or(true)
            {
                continue;
            }
            let Ok(raw) = fs::read_to_string(&skill_file) else {
                continue;
            };
            let fallback_name = path
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "skill".into());
            match parse_skill(&raw) {
                Ok((description, body)) => {
                    let name = parse_name(&raw).unwrap_or(fallback_name);
                    self.insert(Skill {
                        name,
                        description,
                        body,
                        source,
                        path: Some(skill_file),
                    });
                }
                Err(_) => continue,
            }
        }
    }

    fn insert(&mut self, skill: Skill) {
        self.skills.insert(skill.name.clone(), skill);
    }

    pub fn get(&self, name: &str) -> Option<&Skill> {
        self.skills.get(name)
    }

    pub fn list(&self) -> Vec<&Skill> {
        self.skills.values().collect()
    }

    pub fn len(&self) -> usize {
        self.skills.len()
    }

    pub fn is_empty(&self) -> bool {
        self.skills.is_empty()
    }

    /// Names and descriptions only, for the system prompt. Non-builtin skills
    /// are tagged with their source so the agent knows project/user overrides.
    pub fn summary_for_prompt(&self) -> String {
        self.skills
            .values()
            .map(|s| {
                let tag = match s.source {
                    SkillSource::Builtin => String::new(),
                    other => format!(" [{}]", other.as_str()),
                };
                format!("- {}{}: {}", s.name, tag, s.description)
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Full skill text, wrapped with a short header.
    pub fn render(&self, name: &str) -> Option<String> {
        let skill = self.get(name)?;
        let mut header = format!(
            "# Skill: {}\n\n{}\n\nSource: {}",
            skill.name,
            skill.description,
            skill.source.as_str()
        );
        if let Some(path) = &skill.path {
            header.push_str(&format!(" ({})", path.display()));
        }
        Some(format!("{header}\n\n{}", skill.body))
    }

    /// Validate a project or user skill file without registering it.
    pub fn validate_skill(raw: &str) -> Result<(String, String)> {
        parse_skill(raw)
    }

    /// Create a new project skill skeleton. Returns the path of the new `SKILL.md`.
    pub fn create_project_skill(project_root: &Path, name: &str) -> Result<PathBuf> {
        let clean = name.trim();
        if clean.is_empty()
            || !clean
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            bail!("skill name must contain only letters, digits, '-' or '_'");
        }
        let dir = project_root.join(".taskcode").join("skills").join(clean);
        fs::create_dir_all(&dir).with_context(|| format!("create {}", dir.display()))?;
        let file = dir.join("SKILL.md");
        if file.exists() {
            bail!("skill `{clean}` already exists at {}", file.display());
        }
        let template = format!(
            "---\nname: {clean}\ndescription: One line describing when the agent should use this skill.\n---\n\n# {clean}\n\nUse when ...\n\n## Workflow\n\n1. ...\n2. ...\n\n## Rules\n\n- ...\n\n## Output\n\nDescribe what the final report should contain.\n"
        );
        fs::write(&file, template)?;
        Ok(file)
    }
}

fn directories_home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

fn parse_name(raw: &str) -> Option<String> {
    front_matter(raw).and_then(|fm| {
        fm.lines().find_map(|line| {
            let (k, v) = line.split_once(':')?;
            if k.trim() == "name" {
                Some(v.trim().trim_matches('"').to_string())
            } else {
                None
            }
        })
    })
}

fn front_matter(raw: &str) -> Option<&str> {
    let trimmed = raw.trim_start_matches('\u{feff}');
    let rest = trimmed.strip_prefix("---")?;
    let end = rest.find("\n---")?;
    Some(&rest[..end])
}

fn parse_skill(raw: &str) -> Result<(String, String)> {
    let normalized = raw.replace("\r\n", "\n");
    let Some(fm) = front_matter(&normalized) else {
        bail!("missing front matter");
    };
    let mut description = String::new();
    for line in fm.lines() {
        if let Some((k, v)) = line.split_once(':') {
            if k.trim() == "description" {
                description = v
                    .trim()
                    .trim_matches('"')
                    .trim_matches('\'')
                    .trim()
                    .to_string();
            }
        }
    }
    if description.is_empty() {
        bail!("missing description");
    }
    let rest = normalized.trim_start_matches('\u{feff}');
    let after = &rest[rest.find("\n---").map(|i| i + 4).unwrap_or(rest.len())..];
    let body = after.trim_start_matches('\n').trim().to_string();
    if body.is_empty() {
        bail!("skill body is empty");
    }
    Ok((description, body))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtins_load_and_have_content() {
        let root = std::env::temp_dir().join("taskcode-skills-empty-root");
        let _ = fs::create_dir_all(&root);
        let reg = SkillRegistry::load(&root);
        for name in [
            "planner",
            "debug",
            "code-review",
            "test-writer",
            "refactor",
            "git-commit",
            "docs-writer",
            "security-audit",
            "rust-expert",
            "frontend-design",
            "api-design",
            "performance",
            "migration",
            "release",
        ] {
            let s = reg
                .get(name)
                .unwrap_or_else(|| panic!("missing builtin skill {name}"));
            assert!(!s.description.is_empty(), "{name} description");
            assert!(s.body.len() > 200, "{name} body too short");
            assert_eq!(s.source, SkillSource::Builtin);
        }
        let summary = reg.summary_for_prompt();
        assert!(summary.contains("- debug:"));
        assert!(summary.contains("- release:"));
        let rendered = reg.render("debug").unwrap();
        assert!(rendered.starts_with("# Skill: debug\n"));
        assert!(rendered.contains("Source: builtin"));
        assert!(SkillRegistry::validate_skill(
            "---\nname: x\ndescription: \"Do a thing\"\n---\n\nBody here.\n"
        )
        .is_ok());
        assert!(SkillRegistry::validate_skill("---\nname: x\ndescription: d\n---\n").is_err());
    }

    #[test]
    fn project_skills_override_builtins() {
        let root = std::env::temp_dir().join(format!("taskcode-skills-{}", std::process::id()));
        let dir = root.join(".taskcode").join("skills").join("debug");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("SKILL.md"),
            "---\nname: debug\ndescription: Project debug flow\n---\n\nUse the project debugger.\n",
        )
        .unwrap();
        let reg = SkillRegistry::load(&root);
        let s = reg.get("debug").unwrap();
        assert_eq!(s.source, SkillSource::Project);
        assert_eq!(s.description, "Project debug flow");
        assert!(reg.render("debug").unwrap().contains("project debugger"));
        assert!(reg.summary_for_prompt().contains("- debug [project]:"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn creates_project_skill_and_rejects_bad_names() {
        let root = std::env::temp_dir().join(format!("taskcode-skill-new-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let path = SkillRegistry::create_project_skill(&root, "my-skill").unwrap();
        assert!(path.exists());
        assert!(SkillRegistry::create_project_skill(&root, "my-skill").is_err());
        assert!(SkillRegistry::create_project_skill(&root, "../evil").is_err());
        let _ = fs::remove_dir_all(&root);
    }
}
