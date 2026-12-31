//! Line-level diffing used by file tool cards and approval prompts.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiffKind {
    Add,
    Remove,
    Context,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffLine {
    pub kind: DiffKind,
    pub old_no: Option<usize>,
    pub new_no: Option<usize>,
    pub text: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DiffStats {
    pub additions: usize,
    pub deletions: usize,
}

impl DiffLine {
    /// Line number to show in the gutter (new side for adds/context, old side for removals).
    pub fn number(&self) -> Option<usize> {
        match self.kind {
            DiffKind::Remove => self.old_no,
            _ => self.new_no.or(self.old_no),
        }
    }

    pub fn marker(&self) -> char {
        match self.kind {
            DiffKind::Add => '+',
            DiffKind::Remove => '-',
            DiffKind::Context => ' ',
        }
    }
}

/// Compute a line diff between `old` and `new`.
///
/// Uses an LCS table for small inputs and falls back to a simple
/// removals-then-additions diff when the table would be too large.
pub fn diff_lines(old: &str, new: &str) -> Vec<DiffLine> {
    let a: Vec<&str> = old.lines().collect();
    let b: Vec<&str> = new.lines().collect();
    let n = a.len();
    let m = b.len();
    if n == 0 {
        return b
            .iter()
            .enumerate()
            .map(|(j, text)| DiffLine {
                kind: DiffKind::Add,
                old_no: None,
                new_no: Some(j + 1),
                text: (*text).to_string(),
            })
            .collect();
    }
    if m == 0 {
        return a
            .iter()
            .enumerate()
            .map(|(i, text)| DiffLine {
                kind: DiffKind::Remove,
                old_no: Some(i + 1),
                new_no: None,
                text: (*text).to_string(),
            })
            .collect();
    }
    if n.saturating_mul(m) > 4_000_000 {
        let mut out = Vec::with_capacity(n + m);
        for (i, text) in a.iter().enumerate() {
            out.push(DiffLine {
                kind: DiffKind::Remove,
                old_no: Some(i + 1),
                new_no: None,
                text: (*text).to_string(),
            });
        }
        for (j, text) in b.iter().enumerate() {
            out.push(DiffLine {
                kind: DiffKind::Add,
                old_no: None,
                new_no: Some(j + 1),
                text: (*text).to_string(),
            });
        }
        return out;
    }

    let mut lcs = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            lcs[i][j] = if a[i] == b[j] {
                lcs[i + 1][j + 1] + 1
            } else {
                lcs[i + 1][j].max(lcs[i][j + 1])
            };
        }
    }

    let mut out = Vec::with_capacity(n + m);
    let (mut i, mut j) = (0usize, 0usize);
    while i < n && j < m {
        if a[i] == b[j] {
            out.push(DiffLine {
                kind: DiffKind::Context,
                old_no: Some(i + 1),
                new_no: Some(j + 1),
                text: a[i].to_string(),
            });
            i += 1;
            j += 1;
        } else if lcs[i + 1][j] >= lcs[i][j + 1] {
            out.push(DiffLine {
                kind: DiffKind::Remove,
                old_no: Some(i + 1),
                new_no: None,
                text: a[i].to_string(),
            });
            i += 1;
        } else {
            out.push(DiffLine {
                kind: DiffKind::Add,
                old_no: None,
                new_no: Some(j + 1),
                text: b[j].to_string(),
            });
            j += 1;
        }
    }
    while i < n {
        out.push(DiffLine {
            kind: DiffKind::Remove,
            old_no: Some(i + 1),
            new_no: None,
            text: a[i].to_string(),
        });
        i += 1;
    }
    while j < m {
        out.push(DiffLine {
            kind: DiffKind::Add,
            old_no: None,
            new_no: Some(j + 1),
            text: b[j].to_string(),
        });
        j += 1;
    }
    out
}

pub fn diff_stats(lines: &[DiffLine]) -> DiffStats {
    let mut stats = DiffStats::default();
    for line in lines {
        match line.kind {
            DiffKind::Add => stats.additions += 1,
            DiffKind::Remove => stats.deletions += 1,
            DiffKind::Context => {}
        }
    }
    stats
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_file_is_all_additions() {
        let diff = diff_lines("", "fn main() {\n    println!(\"hi\");\n}\n");
        assert_eq!(diff.len(), 3);
        assert!(diff.iter().all(|l| l.kind == DiffKind::Add));
        assert_eq!(diff[0].new_no, Some(1));
        assert_eq!(diff[2].new_no, Some(3));
        assert_eq!(diff_stats(&diff).additions, 3);
        assert_eq!(diff_stats(&diff).deletions, 0);
    }

    #[test]
    fn edit_reports_removed_and_added_lines() {
        let diff = diff_lines(
            "let a = 1;\nlet b = 2;\n",
            "let a = 1;\nlet b = 3;\nlet c = 4;\n",
        );
        assert_eq!(
            diff_stats(&diff),
            DiffStats {
                additions: 2,
                deletions: 1
            }
        );
        assert_eq!(diff[0].kind, DiffKind::Context);
        assert_eq!(diff[1].kind, DiffKind::Remove);
        assert_eq!(diff[1].text, "let b = 2;");
        assert_eq!(diff[2].kind, DiffKind::Add);
        assert_eq!(diff[2].text, "let b = 3;");
        assert_eq!(diff[3].text, "let c = 4;");
    }

    #[test]
    fn identical_text_has_no_changes() {
        let diff = diff_lines("a\nb\n", "a\nb\n");
        assert_eq!(diff_stats(&diff), DiffStats::default());
        assert!(diff.iter().all(|l| l.kind == DiffKind::Context));
    }
}
