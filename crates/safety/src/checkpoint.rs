use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_STACK: usize = 30;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Entry {
    /// Path relative to the project root.
    rel: String,
    /// File contents before the edit; `None` means the file did not exist.
    content: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Manifest {
    id: String,
    created_unix_ms: u128,
    entries: Vec<Entry>,
}

#[derive(Debug, Clone)]
pub struct UndoReport {
    pub id: String,
    pub files: Vec<String>,
}

/// Stores a snapshot of files before every edit so `/undo` can restore them.
pub struct CheckpointStore {
    dir: PathBuf,
    seq: AtomicU64,
}

impl CheckpointStore {
    pub fn new(root: &Path) -> Self {
        Self {
            dir: root.join(".taskcode").join("checkpoints"),
            seq: AtomicU64::new(0),
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn new_id(&self) -> (String, u128) {
        let ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let n = self.seq.fetch_add(1, Ordering::SeqCst);
        (format!("{ms:013}-{n:03}"), ms)
    }

    /// Snapshot `paths` (absolute or relative to `root`). Returns the checkpoint id.
    pub fn begin(&self, root: &Path, paths: &[PathBuf]) -> Result<String> {
        fs::create_dir_all(&self.dir).with_context(|| format!("create {}", self.dir.display()))?;
        let (id, ms) = self.new_id();
        let mut entries = Vec::new();
        for path in paths {
            let rel = path
                .strip_prefix(root)
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .unwrap_or_else(|_| path.to_string_lossy().to_string());
            let content = if path.exists() {
                Some(fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?)
            } else {
                None
            };
            entries.push(Entry { rel, content });
        }
        let manifest = Manifest {
            id: id.clone(),
            created_unix_ms: ms,
            entries,
        };
        let file = self.dir.join(format!("{id}.json"));
        fs::write(&file, serde_json::to_vec_pretty(&manifest)?)?;
        self.prune()?;
        Ok(id)
    }

    fn manifests(&self) -> Vec<(PathBuf, Manifest)> {
        let Ok(read) = fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut list: Vec<(PathBuf, Manifest)> = read
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.extension().map(|x| x == "json").unwrap_or(false))
            .filter_map(|p| {
                let data = fs::read(&p).ok()?;
                let m: Manifest = serde_json::from_slice(&data).ok()?;
                Some((p, m))
            })
            .collect();
        list.sort_by(|a, b| {
            b.1.created_unix_ms
                .cmp(&a.1.created_unix_ms)
                .then(b.1.id.cmp(&a.1.id))
        });
        list
    }

    pub fn stack_len(&self) -> usize {
        self.manifests().len()
    }

    fn prune(&self) -> Result<()> {
        let list = self.manifests();
        for (path, _) in list.into_iter().skip(MAX_STACK) {
            let _ = fs::remove_file(path);
        }
        Ok(())
    }

    /// Restore the most recent checkpoint. Returns `None` when there is nothing to undo.
    pub fn undo_last(&self, root: &Path) -> Result<Option<UndoReport>> {
        let Some((manifest_path, manifest)) = self.manifests().into_iter().next() else {
            return Ok(None);
        };
        let mut files = Vec::new();
        for entry in &manifest.entries {
            let target = root.join(&entry.rel);
            match &entry.content {
                Some(text) => {
                    if let Some(parent) = target.parent() {
                        fs::create_dir_all(parent)?;
                    }
                    fs::write(&target, text)
                        .with_context(|| format!("restore {}", target.display()))?;
                }
                None => {
                    if target.exists() {
                        let _ = fs::remove_file(&target);
                    }
                }
            }
            files.push(entry.rel.clone());
        }
        let _ = fs::remove_file(&manifest_path);
        Ok(Some(UndoReport {
            id: manifest.id,
            files,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("taskcode-ckpt-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn undo_restores_modified_and_removes_created_files() {
        let root = temp_root("undo");
        let existing = root.join("a.txt");
        fs::write(&existing, "original").unwrap();
        let created = root.join("b.txt");

        let store = CheckpointStore::new(&root);
        store
            .begin(&root, &[existing.clone(), created.clone()])
            .unwrap();
        fs::write(&existing, "changed").unwrap();
        fs::write(&created, "new").unwrap();

        let report = store.undo_last(&root).unwrap().expect("checkpoint");
        assert_eq!(report.files.len(), 2);
        assert_eq!(fs::read_to_string(&existing).unwrap(), "original");
        assert!(!created.exists());
        assert!(store.undo_last(&root).unwrap().is_none());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn stack_is_lifo_and_bounded() {
        let root = temp_root("lifo");
        let store = CheckpointStore::new(&root);
        let file = root.join("x.txt");
        fs::write(&file, "v0").unwrap();
        store.begin(&root, std::slice::from_ref(&file)).unwrap();
        fs::write(&file, "v1").unwrap();
        store.begin(&root, std::slice::from_ref(&file)).unwrap();
        fs::write(&file, "v2").unwrap();

        store.undo_last(&root).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "v1");
        store.undo_last(&root).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "v0");
        let _ = fs::remove_dir_all(&root);
    }
}
