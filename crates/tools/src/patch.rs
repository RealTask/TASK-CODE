//! Minimal unified-diff applier used by `apply_patch`.

/// Apply a unified diff to `original`. Context and removed lines must match exactly.
pub fn apply_unified(original: &str, patch: &str) -> Result<String, String> {
    let orig_lines: Vec<&str> = original.split('\n').collect();
    let mut out: Vec<String> = Vec::new();
    let mut cursor = 0usize; // next line of `orig_lines` to consume
    let mut hunks = 0usize;
    let mut in_hunk = false;

    for (idx, raw) in patch.lines().enumerate() {
        let line_no = idx + 1;
        if raw.starts_with("@@") {
            let header = raw.trim_start_matches('@').trim_end_matches('@').trim();
            let old_part = header.split_whitespace().next().unwrap_or("");
            let old_start: usize = old_part
                .trim_start_matches('-')
                .split(',')
                .next()
                .unwrap_or("")
                .parse()
                .map_err(|_| format!("line {line_no}: invalid hunk header `{raw}`"))?;
            let target = old_start.saturating_sub(1);
            if target < cursor || target > orig_lines.len() {
                return Err(format!(
                    "line {line_no}: hunk starts at {old_start}, outside the file or out of order"
                ));
            }
            while cursor < target {
                out.push(orig_lines[cursor].to_string());
                cursor += 1;
            }
            hunks += 1;
            in_hunk = true;
            continue;
        }
        if !in_hunk {
            continue; // file headers and diff metadata
        }
        if raw.starts_with("--- ")
            || raw.starts_with("+++ ")
            || raw.starts_with("diff ")
            || raw.starts_with("index ")
        {
            in_hunk = false;
            continue;
        }
        if raw.starts_with('\\') {
            continue; // "\ No newline at end of file"
        }
        let (tag, body) = match raw.chars().next() {
            Some(' ') => (' ', &raw[1..]),
            Some('-') => ('-', &raw[1..]),
            Some('+') => ('+', &raw[1..]),
            Some('\r') | None => (' ', ""),
            _ => continue,
        };
        match tag {
            ' ' | '-' => {
                let Some(current) = orig_lines.get(cursor) else {
                    return Err(format!(
                        "line {line_no}: patch expects more lines than the file has"
                    ));
                };
                if current.trim_end_matches('\r') != body.trim_end_matches('\r') {
                    return Err(format!(
                        "line {line_no}: context mismatch at source line {}: expected `{}`, found `{}`",
                        cursor + 1,
                        body,
                        current
                    ));
                }
                if tag == ' ' {
                    out.push(current.to_string());
                }
                cursor += 1;
            }
            '+' => out.push(body.to_string()),
            _ => {}
        }
    }

    if hunks == 0 {
        return Err("patch contains no hunks".into());
    }
    while cursor < orig_lines.len() {
        out.push(orig_lines[cursor].to_string());
        cursor += 1;
    }
    Ok(out.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn applies_single_hunk() {
        let orig = "a\nb\nc\nd\n";
        let patch = "--- a/x\n+++ b/x\n@@ -2,3 +2,3 @@\n b\n-c\n+C\n d\n";
        let out = apply_unified(orig, patch).unwrap();
        assert_eq!(out, "a\nb\nC\nd\n");
    }

    #[test]
    fn applies_two_hunks_and_additions() {
        let orig = "1\n2\n3\n4\n5\n";
        let patch = "@@ -1,2 +1,3 @@\n 1\n+1.5\n 2\n@@ -4,2 +5,2 @@\n-4\n+four\n 5\n";
        let out = apply_unified(orig, patch).unwrap();
        assert_eq!(out, "1\n1.5\n2\n3\nfour\n5\n");
    }

    #[test]
    fn rejects_context_mismatch() {
        let orig = "a\nb\n";
        let patch = "@@ -1,2 +1,2 @@\n a\n-x\n+y\n";
        let err = apply_unified(orig, patch).unwrap_err();
        assert!(err.contains("context mismatch"));
    }

    #[test]
    fn rejects_patch_without_hunks() {
        assert!(apply_unified("a\n", "--- a\n+++ b\n").is_err());
    }
}
