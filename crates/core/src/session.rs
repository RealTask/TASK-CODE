use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use taskcode_llm::Message;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SessionMeta {
    pub id: String,
    pub created_at: u64,
    pub updated_at: u64,
    pub model: String,
    pub mode: String,
    pub cwd: String,
}

#[derive(Clone, Debug)]
pub struct Session {
    pub meta: SessionMeta,
    pub messages: Vec<Message>,
}

#[derive(Clone, Debug)]
pub struct SessionSummary {
    pub id: String,
    pub updated_at: u64,
    pub model: String,
    pub messages: usize,
    pub path: PathBuf,
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn sessions_dir(root: &Path) -> PathBuf {
    root.join(".taskcode").join("sessions")
}

impl Session {
    pub fn new(model: &str, mode: &str, cwd: &str) -> Self {
        let now = now_secs();
        let id = format!("{now}-{}", std::process::id());
        Self {
            meta: SessionMeta {
                id,
                created_at: now,
                updated_at: now,
                model: model.to_string(),
                mode: mode.to_string(),
                cwd: cwd.to_string(),
            },
            messages: Vec::new(),
        }
    }

    pub fn path_for(root: &Path, id: &str) -> PathBuf {
        sessions_dir(root).join(format!("{id}.jsonl"))
    }

    /// Persist as JSONL: a meta line followed by one line per message.
    pub fn save(&mut self, root: &Path) -> Result<PathBuf> {
        let dir = sessions_dir(root);
        fs::create_dir_all(&dir).with_context(|| format!("create {}", dir.display()))?;
        self.meta.updated_at = now_secs();
        let path = Self::path_for(root, &self.meta.id);
        let mut file =
            fs::File::create(&path).with_context(|| format!("write {}", path.display()))?;
        let meta_line = serde_json::json!({"type": "meta", "meta": self.meta});
        writeln!(file, "{}", serde_json::to_string(&meta_line)?)?;
        for msg in &self.messages {
            let line = serde_json::json!({"type": "message", "message": msg});
            writeln!(file, "{}", serde_json::to_string(&line)?)?;
        }
        file.flush()?;
        Ok(path)
    }

    pub fn load(path: &Path) -> Result<Session> {
        let text = fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
        let mut meta: Option<SessionMeta> = None;
        let mut messages = Vec::new();
        for (i, line) in text.lines().enumerate() {
            if line.trim().is_empty() {
                continue;
            }
            let value: serde_json::Value = serde_json::from_str(line)
                .with_context(|| format!("{} line {}", path.display(), i + 1))?;
            match value.get("type").and_then(|v| v.as_str()) {
                Some("meta") => {
                    meta = Some(serde_json::from_value(
                        value.get("meta").cloned().unwrap_or_default(),
                    )?);
                }
                Some("message") => {
                    if let Some(m) = value.get("message") {
                        messages.push(serde_json::from_value(m.clone())?);
                    }
                }
                _ => {}
            }
        }
        let meta = meta.with_context(|| format!("{} has no meta line", path.display()))?;
        Ok(Session { meta, messages })
    }

    pub fn list(root: &Path) -> Vec<SessionSummary> {
        let Ok(read) = fs::read_dir(sessions_dir(root)) else {
            return Vec::new();
        };
        let mut out: Vec<SessionSummary> = read
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.extension().map(|x| x == "jsonl").unwrap_or(false))
            .filter_map(|path| {
                let session = Session::load(&path).ok()?;
                Some(SessionSummary {
                    id: session.meta.id.clone(),
                    updated_at: session.meta.updated_at,
                    model: session.meta.model.clone(),
                    messages: session.messages.len(),
                    path,
                })
            })
            .collect();
        out.sort_by_key(|s| std::cmp::Reverse(s.updated_at));
        out
    }

    pub fn latest_path(root: &Path) -> Option<PathBuf> {
        Session::list(root).into_iter().next().map(|s| s.path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use taskcode_llm::ContentBlock;

    #[test]
    fn saves_and_resumes_round_trip() {
        let root = std::env::temp_dir().join(format!("taskcode-session-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let mut s = Session::new("test-model", "ask", root.to_str().unwrap());
        s.messages.push(Message::user_text("hello"));
        s.messages.push(Message::assistant_blocks(vec![
            ContentBlock::text("hi"),
            ContentBlock::ToolUse {
                id: "1".into(),
                name: "read_file".into(),
                input: serde_json::json!({"path":"a"}),
            },
        ]));
        let path = s.save(&root).unwrap();
        let loaded = Session::load(&path).unwrap();
        assert_eq!(loaded.meta.id, s.meta.id);
        assert_eq!(loaded.messages, s.messages);

        let list = Session::list(&root);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].messages, 2);
        assert_eq!(Session::latest_path(&root), Some(path));
        let _ = fs::remove_dir_all(&root);
    }
}
