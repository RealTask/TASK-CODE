use anyhow::{Context, Result};
use std::fs;
use std::path::{Path, PathBuf};

pub fn memory_path(root: &Path) -> PathBuf {
    root.join(".taskcode").join("memory.md")
}

pub fn load_memory(root: &Path) -> String {
    fs::read_to_string(memory_path(root))
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

pub fn append_memory(root: &Path, entry: &str) -> Result<()> {
    let path = memory_path(root);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
    }
    let mut current = fs::read_to_string(&path).unwrap_or_default();
    if !current.is_empty() && !current.ends_with('\n') {
        current.push('\n');
    }
    current.push_str(&format!("- {}\n", entry.trim().replace('\n', " ")));
    fs::write(&path, current)?;
    Ok(())
}

pub fn clear_memory(root: &Path) -> Result<()> {
    let path = memory_path(root);
    if path.exists() {
        fs::remove_file(&path)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appends_and_clears() {
        let root = std::env::temp_dir().join(format!("taskcode-memory-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        append_memory(&root, "build with cargo test").unwrap();
        append_memory(&root, "use rustfmt").unwrap();
        let mem = load_memory(&root);
        assert_eq!(mem, "- build with cargo test\n- use rustfmt");
        clear_memory(&root).unwrap();
        assert!(load_memory(&root).is_empty());
        let _ = fs::remove_dir_all(&root);
    }
}
