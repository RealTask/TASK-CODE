use crate::{
    object_schema, prop, rel_path, truncate_output, Tool, ToolContext, ToolError, ToolOutput,
    ToolResult,
};
use async_trait::async_trait;
use globset::GlobBuilder;
use ignore::WalkBuilder;
use regex::RegexBuilder;
use serde_json::{Map, Value};
use std::fs;
use taskcode_safety::Permission;

const SKIP_DIRS: &[&str] = &[
    ".git",
    "target",
    "node_modules",
    ".taskcode",
    "dist",
    "build",
    ".venv",
    "__pycache__",
];

fn walk_files(root: &std::path::Path, base: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut files = Vec::new();
    for entry in WalkBuilder::new(base)
        .hidden(false)
        .git_ignore(true)
        .git_global(false)
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            !SKIP_DIRS.contains(&name.as_ref())
        })
        .build()
        .filter_map(|e| e.ok())
    {
        if entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
            let p = entry.path().to_path_buf();
            if p.starts_with(root) || base.starts_with(root) {
                files.push(p);
            }
        }
    }
    files
}

fn resolve_base(ctx: &ToolContext, args: &Value) -> Result<std::path::PathBuf, ToolError> {
    let rel = args.get("path").and_then(|v| v.as_str()).unwrap_or(".");
    let base = ctx.resolve(rel);
    if !base.exists() {
        return Err(ToolError::msg(format!("path does not exist: `{rel}`")));
    }
    if !taskcode_safety::is_inside(&ctx.root, &base) {
        return Err(ToolError::msg(format!(
            "path is outside the project root: `{rel}`"
        )));
    }
    Ok(base)
}

fn read_text(path: &std::path::Path) -> Option<String> {
    let bytes = fs::read(path).ok()?;
    if bytes.len() > 2_000_000 {
        return None;
    }
    if bytes.iter().take(1024).any(|b| *b == 0) {
        return None;
    }
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

pub struct GlobTool;

#[async_trait]
impl Tool for GlobTool {
    fn name(&self) -> &'static str {
        "glob"
    }

    fn description(&self) -> &'static str {
        "Find files whose path matches a glob pattern (for example `**/*.rs`, `src/**/*.ts` \
         or `**/test_*.py`). Matches are relative to the project root, sorted, and ignore common \
         build/VCS directories. Use `path` to restrict the search root."
    }

    fn schema(&self) -> Value {
        let mut props = Map::new();
        props.insert(
            "pattern".into(),
            prop("string", "Glob pattern matched against relative paths"),
        );
        props.insert(
            "path".into(),
            prop("string", "Directory to search under (default '.')"),
        );
        object_schema(props, &["pattern"])
    }

    fn permission(&self, _args: &Value) -> Permission {
        Permission::Allow
    }

    async fn run(&self, args: Value, ctx: &ToolContext) -> ToolResult {
        let pattern = crate::req_str(&args, "pattern")?;
        let base = resolve_base(ctx, &args)?;
        let matcher = GlobBuilder::new(pattern)
            .literal_separator(false)
            .build()
            .map_err(|e| ToolError::msg(format!("invalid glob `{pattern}`: {e}")))?
            .compile_matcher();
        let files = if base.is_file() {
            vec![base.clone()]
        } else {
            walk_files(&ctx.root, &base)
        };
        let mut matches: Vec<String> = files
            .into_iter()
            .filter(|p| {
                let rel = p.strip_prefix(&base).unwrap_or(p);
                matcher.is_match(rel) || matcher.is_match(rel_path(&ctx.root, p))
            })
            .map(|p| rel_path(&ctx.root, &p))
            .collect();
        matches.sort();
        let total = matches.len();
        let cap = 500;
        let mut out = matches.into_iter().take(cap).collect::<Vec<_>>().join("\n");
        if total == 0 {
            out = format!("No files match `{pattern}`.");
        } else if total > cap {
            out.push_str(&format!("\n...[{} more matches cut]", total - cap));
        }
        Ok(ToolOutput::ok(truncate_output(&out, ctx.output_limit)))
    }
}

pub struct GrepTool;

#[async_trait]
impl Tool for GrepTool {
    fn name(&self) -> &'static str {
        "grep"
    }

    fn description(&self) -> &'static str {
        "Search file contents with a regular expression and return `path:line:text` matches. \
         Narrow the search with `path` and `glob` to keep output focused; use `context` to show \
         surrounding lines and `max_results` to bound output. Skips binary files and common \
         build/VCS directories. Prefer this over shell `grep`."
    }

    fn schema(&self) -> Value {
        let mut props = Map::new();
        props.insert("pattern".into(), prop("string", "Regular expression"));
        props.insert(
            "path".into(),
            prop("string", "File or directory to search (default '.')"),
        );
        props.insert(
            "glob".into(),
            prop(
                "string",
                "Only search files matching this glob, e.g. `*.rs`",
            ),
        );
        props.insert(
            "case_insensitive".into(),
            prop("boolean", "Case-insensitive search"),
        );
        props.insert(
            "max_results".into(),
            prop("integer", "Maximum matching lines (default 200)"),
        );
        props.insert(
            "context".into(),
            prop(
                "integer",
                "Lines of context before and after each match (0-5, default 0)",
            ),
        );
        object_schema(props, &["pattern"])
    }

    fn permission(&self, _args: &Value) -> Permission {
        Permission::Allow
    }

    async fn run(&self, args: Value, ctx: &ToolContext) -> ToolResult {
        let pattern = crate::req_str(&args, "pattern")?;
        let case_insensitive = args
            .get("case_insensitive")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let max_results = args
            .get("max_results")
            .and_then(|v| v.as_u64())
            .unwrap_or(200)
            .clamp(1, 2000) as usize;
        let base = resolve_base(ctx, &args)?;
        let re = RegexBuilder::new(pattern)
            .case_insensitive(case_insensitive)
            .build()
            .map_err(|e| ToolError::msg(format!("invalid regex `{pattern}`: {e}")))?;
        let glob_filter = match args.get("glob").and_then(|v| v.as_str()) {
            Some(g) => Some(
                GlobBuilder::new(g)
                    .literal_separator(false)
                    .build()
                    .map_err(|e| ToolError::msg(format!("invalid glob `{g}`: {e}")))?
                    .compile_matcher(),
            ),
            None => None,
        };
        let context = args
            .get("context")
            .and_then(|v| v.as_u64())
            .unwrap_or(0)
            .min(5) as usize;
        let mut files = if base.is_file() {
            vec![base.clone()]
        } else {
            walk_files(&ctx.root, &base)
        };
        files.sort();
        let mut out = Vec::new();
        let mut matches = 0usize;
        let mut truncated = false;
        'files: for file in files {
            let rel = rel_path(&ctx.root, &file);
            if let Some(g) = &glob_filter {
                if !g.is_match(
                    file.file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default(),
                ) && !g.is_match(&rel)
                {
                    continue;
                }
            }
            let Some(text) = read_text(&file) else {
                continue;
            };
            let lines: Vec<&str> = text.lines().collect();
            let hits: Vec<usize> = lines
                .iter()
                .enumerate()
                .filter(|(_, line)| re.is_match(line))
                .map(|(i, _)| i)
                .collect();
            if hits.is_empty() {
                continue;
            }
            let mut emitted: Vec<usize> = Vec::new();
            for &idx in &hits {
                if matches >= max_results {
                    truncated = true;
                    break 'files;
                }
                matches += 1;
                let start = idx.saturating_sub(context);
                let end = (idx + context + 1).min(lines.len());
                if context > 0 && !emitted.is_empty() && start > emitted[emitted.len() - 1] + 1 {
                    out.push("--".to_string());
                }
                for (offset, line) in lines[start..end].iter().enumerate() {
                    let j = start + offset;
                    if emitted.contains(&j) {
                        continue;
                    }
                    emitted.push(j);
                    let mut snippet: String = line.chars().take(300).collect();
                    if line.chars().count() > 300 {
                        snippet.push('…');
                    }
                    if j == idx {
                        out.push(format!("{rel}:{}:{snippet}", j + 1));
                    } else {
                        out.push(format!("{rel}-{}-{snippet}", j + 1));
                    }
                }
            }
        }
        let mut result = if out.is_empty() {
            format!("No matches for `{pattern}`.")
        } else {
            out.join("\n")
        };
        if truncated {
            result.push_str(&format!("\n...[stopped after {max_results} matches]"));
        }
        Ok(ToolOutput::ok(truncate_output(&result, ctx.output_limit)))
    }
}

pub struct FindSymbolTool;

#[async_trait]
impl Tool for FindSymbolTool {
    fn name(&self) -> &'static str {
        "find_symbol"
    }

    fn description(&self) -> &'static str {
        "Find declarations (function, struct, enum, trait, impl, class, def, interface, \
         module, constant) whose name matches the query, case-insensitively. Returns \
         `path:line: declaration` snippets. Use it to jump to a symbol's definition, then read \
         the surrounding code with `read_file`."
    }

    fn schema(&self) -> Value {
        let mut props = Map::new();
        props.insert("name".into(), prop("string", "Symbol name (or part of it)"));
        props.insert(
            "path".into(),
            prop("string", "Directory to search under (default '.')"),
        );
        object_schema(props, &["name"])
    }

    fn permission(&self, _args: &Value) -> Permission {
        Permission::Allow
    }

    async fn run(&self, args: Value, ctx: &ToolContext) -> ToolResult {
        let name = crate::req_str(&args, "name")?;
        let base = resolve_base(ctx, &args)?;
        let escaped = regex::escape(name);
        let re = RegexBuilder::new(&format!(
            r"(?i)\b(fn|struct|enum|trait|impl|type|const|static|mod|class|def|function|interface|func|var|let)\b[^\n;]*\b{escaped}\b"
        ))
        .build()
        .map_err(|e| ToolError::msg(e.to_string()))?;
        let mut files = if base.is_file() {
            vec![base.clone()]
        } else {
            walk_files(&ctx.root, &base)
        };
        files.sort();
        let mut out = Vec::new();
        'outer: for file in files {
            let Some(text) = read_text(&file) else {
                continue;
            };
            let rel = rel_path(&ctx.root, &file);
            for (i, line) in text.lines().enumerate() {
                if re.is_match(line) {
                    out.push(format!(
                        "{rel}:{}:{}",
                        i + 1,
                        line.trim().chars().take(200).collect::<String>()
                    ));
                    if out.len() >= 100 {
                        break 'outer;
                    }
                }
            }
        }
        let result = if out.is_empty() {
            format!("No symbol declarations found for `{name}`.")
        } else {
            out.join("\n")
        };
        Ok(ToolOutput::ok(truncate_output(&result, ctx.output_limit)))
    }
}
