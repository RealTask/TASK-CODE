use crate::patch::apply_unified;
use crate::{
    file_stamp, object_schema, prop, rel_path, req_str, truncate_output, Tool, ToolContext,
    ToolError, ToolOutput, ToolResult,
};
use async_trait::async_trait;
use serde_json::{json, Map, Value};
use std::fs;
use std::path::Path;
use taskcode_safety::Permission;

fn ensure_inside(ctx: &ToolContext, path: &Path) -> Result<(), ToolError> {
    if !taskcode_safety::is_inside(&ctx.root, path) {
        // Path escapes are approved by the policy layer before we get here.
        // Re-check so a direct call cannot bypass the policy.
        return Err(ToolError::msg(format!(
            "path is outside the project root: {}",
            path.display()
        )));
    }
    Ok(())
}

/// 1-based line numbers where `needle` matches in `haystack`.
fn match_lines(haystack: &str, needle: &str) -> Vec<usize> {
    let mut out = Vec::new();
    let mut start = 0usize;
    while let Some(pos) = haystack[start..].find(needle) {
        let line = haystack[..start + pos]
            .bytes()
            .filter(|b| *b == b'\n')
            .count()
            + 1;
        out.push(line);
        start += pos + needle.len().max(1);
        if out.len() > 50 {
            break;
        }
    }
    out
}

/// Best-effort line hint when an exact edit does not match: compare the first
/// non-empty line of `needle` with trimmed lines of the file.
fn hint_for_missing(haystack: &str, needle: &str) -> Option<usize> {
    let first = needle.lines().find(|l| !l.trim().is_empty())?.trim();
    if first.len() < 4 {
        return None;
    }
    haystack
        .lines()
        .position(|l| l.trim() == first)
        .map(|i| i + 1)
}

pub struct ReadFileTool;

#[async_trait]
impl Tool for ReadFileTool {
    fn name(&self) -> &'static str {
        "read_file"
    }

    fn description(&self) -> &'static str {
        "Read a text file and return its contents with 1-based line numbers. Always read a \
         file before editing it. For large files, page through with `offset` and `limit` \
         (default 2000 lines) instead of reading the whole file at once. Binary files are rejected."
    }

    fn schema(&self) -> Value {
        let mut props = Map::new();
        props.insert(
            "path".into(),
            prop("string", "Path relative to the project root"),
        );
        props.insert(
            "offset".into(),
            prop("integer", "First line to return (1-based)"),
        );
        props.insert(
            "limit".into(),
            prop("integer", "Maximum number of lines to return"),
        );
        object_schema(props, &["path"])
    }

    fn permission(&self, _args: &Value) -> Permission {
        Permission::Allow
    }

    async fn run(&self, args: Value, ctx: &ToolContext) -> ToolResult {
        let rel = req_str(&args, "path")?;
        let path = ctx.resolve(rel);
        ensure_inside(ctx, &path)?;
        if path.is_dir() {
            return Err(ToolError::msg(format!(
                "`{rel}` is a directory; use list_dir"
            )));
        }
        let bytes = fs::read(&path).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                ToolError::msg(format!(
                    "file not found: `{rel}`. Use list_dir or glob to locate the correct path."
                ))
            } else {
                ToolError::msg(format!("cannot read `{rel}`: {e}"))
            }
        })?;
        if bytes.iter().take(4096).any(|b| *b == 0) {
            return Err(ToolError::msg(format!("`{rel}` looks like a binary file")));
        }
        let text = String::from_utf8_lossy(&bytes);
        let total_lines = text.lines().count();
        let offset = args
            .get("offset")
            .and_then(|v| v.as_u64())
            .unwrap_or(1)
            .max(1) as usize;
        let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(2000) as usize;
        let mut out = String::new();
        let mut shown = 0usize;
        for (i, line) in text.lines().enumerate() {
            let n = i + 1;
            if n < offset {
                continue;
            }
            if shown >= limit {
                break;
            }
            out.push_str(&format!("{n:>5}| {line}\n"));
            shown += 1;
        }
        if shown == 0 {
            out.push_str(&format!(
                "(no lines in range; file has {total_lines} lines)\n"
            ));
        } else if offset > 1 || offset - 1 + shown < total_lines {
            out.push_str(&format!(
                "[lines {offset}-{} of {total_lines} shown]\n",
                offset - 1 + shown
            ));
        }
        ctx.record_read(&path);
        Ok(ToolOutput::ok(truncate_output(&out, ctx.output_limit)))
    }
}

pub struct WriteFileTool;

#[async_trait]
impl Tool for WriteFileTool {
    fn name(&self) -> &'static str {
        "write_file"
    }

    fn description(&self) -> &'static str {
        "Create a new file or replace an existing file's entire contents. Prefer `edit_file` \
         or `multi_edit` for small changes to existing files. If the file already exists it must \
         have been read first and must be unchanged on disk. Parent directories are created \
         automatically."
    }

    fn schema(&self) -> Value {
        let mut props = Map::new();
        props.insert(
            "path".into(),
            prop("string", "Path relative to the project root"),
        );
        props.insert("content".into(), prop("string", "Full file contents"));
        object_schema(props, &["path", "content"])
    }

    fn permission(&self, _args: &Value) -> Permission {
        Permission::Ask
    }

    async fn run(&self, args: Value, ctx: &ToolContext) -> ToolResult {
        let rel = req_str(&args, "path")?;
        let content = req_str(&args, "content")?;
        let path = ctx.resolve(rel);
        ensure_inside(ctx, &path)?;
        if path.exists() {
            ctx.ensure_read_unchanged(&path)?;
        }
        ctx.checkpoint(std::slice::from_ref(&path))?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| ToolError::msg(format!("cannot create {}: {e}", parent.display())))?;
        }
        fs::write(&path, content)
            .map_err(|e| ToolError::msg(format!("cannot write `{rel}`: {e}")))?;
        ctx.record_read(&path);
        Ok(ToolOutput::ok(format!(
            "Wrote {} bytes ({} lines) to {rel}",
            content.len(),
            content.lines().count()
        )))
    }
}

pub struct EditFileTool;

#[async_trait]
impl Tool for EditFileTool {
    fn name(&self) -> &'static str {
        "edit_file"
    }

    fn description(&self) -> &'static str {
        "Replace an exact string in a file. `old_string` must match exactly once unless \
         `replace_all` is true; include enough surrounding context to make it unique. The file \
         must have been read with `read_file` first and must not have changed on disk since. \
         Use `multi_edit` for several changes to the same file or `write_file` for new files."
    }

    fn schema(&self) -> Value {
        let mut props = Map::new();
        props.insert(
            "path".into(),
            prop("string", "Path relative to the project root"),
        );
        props.insert(
            "old_string".into(),
            prop("string", "Exact text to replace; must match once"),
        );
        props.insert("new_string".into(), prop("string", "Replacement text"));
        props.insert(
            "replace_all".into(),
            prop(
                "boolean",
                "Replace every occurrence instead of requiring a unique match",
            ),
        );
        object_schema(props, &["path", "old_string", "new_string"])
    }

    fn permission(&self, _args: &Value) -> Permission {
        Permission::Ask
    }

    async fn run(&self, args: Value, ctx: &ToolContext) -> ToolResult {
        let rel = req_str(&args, "path")?;
        let old = req_str(&args, "old_string")?;
        let new = req_str(&args, "new_string")?;
        let replace_all = args
            .get("replace_all")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        if old == new {
            return Err(ToolError::msg("old_string and new_string are identical"));
        }
        if old.is_empty() {
            return Err(ToolError::msg("old_string must not be empty"));
        }
        let path = ctx.resolve(rel);
        ensure_inside(ctx, &path)?;
        ctx.ensure_read_unchanged(&path)?;
        let text = fs::read_to_string(&path)
            .map_err(|e| ToolError::msg(format!("cannot read `{rel}`: {e}")))?;
        let count = text.matches(old).count();
        if count == 0 {
            let hint = match hint_for_missing(&text, old) {
                Some(line) => {
                    format!(" The closest line is {line}, but its text or whitespace differs.")
                }
                None => String::new(),
            };
            return Err(ToolError::msg(format!(
                "old_string not found in {rel}.{hint} Read the file and copy the exact text."
            )));
        }
        if count > 1 && !replace_all {
            let lines = match_lines(&text, old);
            let shown = lines
                .iter()
                .take(5)
                .map(|n| n.to_string())
                .collect::<Vec<_>>()
                .join(", ");
            let more = if lines.len() > 5 { ", ..." } else { "" };
            return Err(ToolError::msg(format!(
                "old_string matched {count} times in {rel} (lines {shown}{more}); add surrounding context to make it unique or set replace_all"
            )));
        }
        let updated = if replace_all {
            text.replace(old, new)
        } else {
            text.replacen(old, new, 1)
        };
        ctx.checkpoint(std::slice::from_ref(&path))?;
        fs::write(&path, updated)
            .map_err(|e| ToolError::msg(format!("cannot write `{rel}`: {e}")))?;
        ctx.record_read(&path);
        Ok(ToolOutput::ok(format!(
            "Edited {rel}: {} replacement(s)",
            if replace_all { count } else { 1 }
        )))
    }
}

pub struct MultiEditTool;

#[async_trait]
impl Tool for MultiEditTool {
    fn name(&self) -> &'static str {
        "multi_edit"
    }

    fn description(&self) -> &'static str {
        "Apply several exact-string edits to one file atomically: either every edit matches \
         and the file is written once, or nothing changes. Edits are applied in order, so later \
         edits see the result of earlier ones. The file must be read first and unchanged on disk."
    }

    fn schema(&self) -> Value {
        let edit = json!({
            "type": "object",
            "properties": {
                "old_string": {"type": "string"},
                "new_string": {"type": "string"},
                "replace_all": {"type": "boolean"}
            },
            "required": ["old_string", "new_string"]
        });
        let mut props = Map::new();
        props.insert(
            "path".into(),
            prop("string", "Path relative to the project root"),
        );
        props.insert(
            "edits".into(),
            json!({"type": "array", "items": edit, "description": "Edits applied in order"}),
        );
        object_schema(props, &["path", "edits"])
    }

    fn permission(&self, _args: &Value) -> Permission {
        Permission::Ask
    }

    async fn run(&self, args: Value, ctx: &ToolContext) -> ToolResult {
        let rel = req_str(&args, "path")?;
        let edits = args
            .get("edits")
            .and_then(|v| v.as_array())
            .ok_or_else(|| ToolError::msg("missing required array argument `edits`"))?;
        if edits.is_empty() {
            return Err(ToolError::msg("edits must not be empty"));
        }
        let path = ctx.resolve(rel);
        ensure_inside(ctx, &path)?;
        ctx.ensure_read_unchanged(&path)?;
        let mut text = fs::read_to_string(&path)
            .map_err(|e| ToolError::msg(format!("cannot read `{rel}`: {e}")))?;
        for (i, edit) in edits.iter().enumerate() {
            let old = req_str(edit, "old_string")
                .map_err(|e| ToolError::msg(format!("edit {}: {e}", i + 1)))?;
            let new = req_str(edit, "new_string")
                .map_err(|e| ToolError::msg(format!("edit {}: {e}", i + 1)))?;
            let replace_all = edit
                .get("replace_all")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            if old.is_empty() {
                return Err(ToolError::msg(format!(
                    "edit {}: old_string must not be empty",
                    i + 1
                )));
            }
            let count = text.matches(old).count();
            if count == 0 {
                return Err(ToolError::msg(format!(
                    "edit {}: old_string not found in {rel}; no changes were written",
                    i + 1
                )));
            }
            if count > 1 && !replace_all {
                return Err(ToolError::msg(format!(
                    "edit {}: old_string matched {count} times in {rel}; no changes were written",
                    i + 1
                )));
            }
            text = if replace_all {
                text.replace(old, new)
            } else {
                text.replacen(old, new, 1)
            };
        }
        ctx.checkpoint(std::slice::from_ref(&path))?;
        fs::write(&path, text).map_err(|e| ToolError::msg(format!("cannot write `{rel}`: {e}")))?;
        ctx.record_read(&path);
        Ok(ToolOutput::ok(format!(
            "Applied {} edits to {rel}",
            edits.len()
        )))
    }
}

pub struct ApplyPatchTool;

#[async_trait]
impl Tool for ApplyPatchTool {
    fn name(&self) -> &'static str {
        "apply_patch"
    }

    fn description(&self) -> &'static str {
        "Apply a unified diff with one or more `@@` hunks to an existing file. Context lines \
         must match exactly; malformed or non-matching patches are rejected without writing. \
         Use this for larger structured changes; prefer `edit_file` for a single hunk."
    }

    fn schema(&self) -> Value {
        let mut props = Map::new();
        props.insert(
            "path".into(),
            prop("string", "Path relative to the project root"),
        );
        props.insert(
            "patch".into(),
            prop("string", "Unified diff text with one or more @@ hunks"),
        );
        object_schema(props, &["path", "patch"])
    }

    fn permission(&self, _args: &Value) -> Permission {
        Permission::Ask
    }

    async fn run(&self, args: Value, ctx: &ToolContext) -> ToolResult {
        let rel = req_str(&args, "path")?;
        let patch = req_str(&args, "patch")?;
        let path = ctx.resolve(rel);
        ensure_inside(ctx, &path)?;
        ctx.ensure_read_unchanged(&path)?;
        let text = fs::read_to_string(&path)
            .map_err(|e| ToolError::msg(format!("cannot read `{rel}`: {e}")))?;
        let updated = apply_unified(&text, patch).map_err(ToolError::msg)?;
        ctx.checkpoint(std::slice::from_ref(&path))?;
        fs::write(&path, &updated)
            .map_err(|e| ToolError::msg(format!("cannot write `{rel}`: {e}")))?;
        ctx.record_read(&path);
        Ok(ToolOutput::ok(format!("Patched {rel}")))
    }
}

pub struct ListDirTool;

#[async_trait]
impl Tool for ListDirTool {
    fn name(&self) -> &'static str {
        "list_dir"
    }

    fn description(&self) -> &'static str {
        "List files and directories under a path, one per line (directories end with `/`). \
         Common build/VCS directories (`.git`, `target`, `node_modules`, `.taskcode`) are skipped. \
         Use `depth` to control recursion; prefer `glob` when you need a specific file pattern."
    }

    fn schema(&self) -> Value {
        let mut props = Map::new();
        props.insert(
            "path".into(),
            prop(
                "string",
                "Directory relative to the project root (default '.')",
            ),
        );
        props.insert("depth".into(), prop("integer", "Maximum depth (default 2)"));
        object_schema(props, &[])
    }

    fn permission(&self, _args: &Value) -> Permission {
        Permission::Allow
    }

    async fn run(&self, args: Value, ctx: &ToolContext) -> ToolResult {
        let rel = args.get("path").and_then(|v| v.as_str()).unwrap_or(".");
        let depth = args
            .get("depth")
            .and_then(|v| v.as_u64())
            .unwrap_or(2)
            .clamp(1, 8) as usize;
        let dir = ctx.resolve(rel);
        ensure_inside(ctx, &dir)?;
        if !dir.is_dir() {
            return Err(ToolError::msg(format!("`{rel}` is not a directory")));
        }
        let mut entries: Vec<String> = Vec::new();
        let walker = ignore::WalkBuilder::new(&dir)
            .max_depth(Some(depth))
            .hidden(false)
            .git_ignore(true)
            .git_global(false)
            .filter_entry(|e| {
                let name = e.file_name().to_string_lossy();
                name != ".git" && name != "target" && name != "node_modules" && name != ".taskcode"
            })
            .build();
        for entry in walker.filter_map(|e| e.ok()) {
            let path = entry.path();
            if path == dir {
                continue;
            }
            let mut rel_entry = rel_path(&dir, path);
            if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                rel_entry.push('/');
            }
            entries.push(rel_entry);
        }
        entries.sort();
        let total = entries.len();
        let cap = 500;
        let mut out = entries.into_iter().take(cap).collect::<Vec<_>>().join("\n");
        if total > cap {
            out.push_str(&format!("\n...[{} more entries cut]", total - cap));
        }
        if out.is_empty() {
            out.push_str("(empty directory)");
        }
        Ok(ToolOutput::ok(truncate_output(&out, ctx.output_limit)))
    }
}

/// Used by tests and the agent to know if a path exists with a stamp.
pub fn stamp_matches(path: &Path, stamp: crate::FileStamp) -> bool {
    file_stamp(path) == Some(stamp)
}
