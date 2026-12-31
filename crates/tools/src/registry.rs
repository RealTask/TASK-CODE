use crate::{Tool, ToolContext, ToolError, ToolResult};
use serde_json::Value;
use std::collections::BTreeMap;
use taskcode_llm::ToolSpec;

#[derive(Default)]
pub struct ToolRegistry {
    tools: BTreeMap<String, Box<dyn Tool>>,
}

impl ToolRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, tool: Box<dyn Tool>) {
        self.tools.insert(tool.name().to_string(), tool);
    }

    pub fn get(&self, name: &str) -> Option<&dyn Tool> {
        self.tools.get(name).map(|b| b.as_ref())
    }

    pub fn names(&self) -> Vec<String> {
        self.tools.keys().cloned().collect()
    }

    pub fn len(&self) -> usize {
        self.tools.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tools.is_empty()
    }

    pub fn specs(&self) -> Vec<ToolSpec> {
        self.tools
            .values()
            .map(|t| ToolSpec {
                name: t.name().to_string(),
                description: t.description().to_string(),
                input_schema: t.schema(),
            })
            .collect()
    }

    pub async fn execute(&self, name: &str, args: Value, ctx: &ToolContext) -> ToolResult {
        let Some(tool) = self.get(name) else {
            let suggestion = self.suggest(name);
            let hint = match suggestion {
                Some(s) => format!(" Did you mean `{s}`?"),
                None => String::new(),
            };
            return Err(ToolError::msg(format!("unknown tool `{name}`.{hint}")));
        };
        tool.run(args, ctx).await
    }

    /// Closest known tool name for a typo suggestion.
    pub fn suggest(&self, name: &str) -> Option<String> {
        let lower = name.to_ascii_lowercase();
        let mut best: Option<(usize, String)> = None;
        for candidate in self.tools.keys() {
            let dist = edit_distance(&lower, candidate);
            let score = if candidate.starts_with(&lower) || lower.starts_with(candidate.as_str()) {
                0
            } else {
                dist
            };
            if score <= 2 && best.as_ref().map(|(s, _)| score < *s).unwrap_or(true) {
                best = Some((score, candidate.clone()));
            }
        }
        best.map(|(_, name)| name)
    }
}

impl ToolRegistry {
    /// Tool specs as JSON values (used by tests and MCP adapters).
    pub fn schema_of(&self, name: &str) -> Option<Value> {
        self.get(name).map(|t| t.schema())
    }
}

/// Small Levenshtein distance used for tool-name suggestions.
fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0usize; b.len() + 1];
    for (i, ca) in a.iter().enumerate() {
        cur[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            cur[j + 1] = (prev[j + 1] + 1).min(cur[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggests_close_tool_names() {
        let reg = crate::builtin_registry();
        assert_eq!(reg.suggest("read_fil").as_deref(), Some("read_file"));
        assert_eq!(reg.suggest("grop").as_deref(), Some("grep"));
        assert!(reg.suggest("totally_unknown_xyz").is_none());
    }

    #[test]
    fn every_builtin_has_a_meaningful_description() {
        let reg = crate::builtin_registry();
        for spec in reg.specs() {
            assert!(
                spec.description.len() >= 60,
                "{} description too short: {}",
                spec.name,
                spec.description
            );
            assert!(
                spec.input_schema.get("properties").is_some(),
                "{}",
                spec.name
            );
        }
    }

    fn temp_root(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "taskcode-tools-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn ctx(root: &std::path::Path) -> ToolContext {
        ToolContext::new(
            root,
            taskcode_safety::SafetyPolicy::new(taskcode_safety::Mode::FullAuto, root),
        )
    }

    #[tokio::test]
    async fn grep_returns_context_lines() {
        let root = temp_root("grep-context");
        std::fs::write(root.join("a.txt"), "one\ntwo\nneedle\nfour\nfive\n").unwrap();
        let reg = crate::builtin_registry();
        let out = reg
            .execute(
                "grep",
                serde_json::json!({"pattern": "needle", "context": 1}),
                &ctx(&root),
            )
            .await
            .unwrap();
        assert!(out.content.contains("a.txt:3:needle"), "{}", out.content);
        assert!(out.content.contains("a.txt-2-two"), "{}", out.content);
        assert!(out.content.contains("a.txt-4-four"), "{}", out.content);
        assert!(!out.content.contains("five"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn edit_file_hints_at_near_match() {
        let root = temp_root("edit-hint");
        std::fs::write(root.join("a.txt"), "fn main() {\n    let x = 1;\n}\n").unwrap();
        let reg = crate::builtin_registry();
        let c = ctx(&root);
        reg.execute("read_file", serde_json::json!({"path": "a.txt"}), &c)
            .await
            .unwrap();
        let err = reg
            .execute(
                "edit_file",
                serde_json::json!({
                    "path": "a.txt",
                    "old_string": "    let x = 1; ",
                    "new_string": "    let x = 3;"
                }),
                &c,
            )
            .await
            .unwrap_err();
        assert!(err.0.contains("old_string not found"), "{}", err.0);
        assert!(err.0.contains("closest line is 2"), "{}", err.0);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn todo_rejects_multiple_in_progress_and_empty_content() {
        let root = temp_root("todos");
        let reg = crate::builtin_registry();
        let c = ctx(&root);
        let err = reg
            .execute(
                "todo_write",
                serde_json::json!({"todos": [
                    {"content": "a", "status": "in_progress"},
                    {"content": "b", "status": "in_progress"}
                ]}),
                &c,
            )
            .await
            .unwrap_err();
        assert!(err.0.contains("at most one"), "{}", err.0);
        let err = reg
            .execute(
                "todo_write",
                serde_json::json!({"todos": [{"content": "  ", "status": "pending"}]}),
                &c,
            )
            .await
            .unwrap_err();
        assert!(err.0.contains("must not be empty"), "{}", err.0);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn read_missing_file_has_actionable_error() {
        let root = temp_root("missing");
        let reg = crate::builtin_registry();
        let err = reg
            .execute(
                "read_file",
                serde_json::json!({"path": "nope.txt"}),
                &ctx(&root),
            )
            .await
            .unwrap_err();
        assert!(err.0.contains("file not found"), "{}", err.0);
        let _ = std::fs::remove_dir_all(&root);
    }
}
