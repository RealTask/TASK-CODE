use serde_json::json;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use taskcode_core::agent::Agent;
use taskcode_core::config::Config;
use taskcode_llm::mock::MockProvider;
use taskcode_llm::{ContentBlock, Message};
use taskcode_safety::Mode;

fn temp_project(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "taskcode-perm-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn config(mode: Mode) -> Config {
    let mut cfg = Config::default();
    cfg.provider.kind = "mock".into();
    cfg.provider.model = "mock-model".into();
    cfg.safety.mode = mode;
    cfg.agent.verify_after_edits = false;
    cfg
}

fn results(messages: &[Message]) -> Vec<(String, bool)> {
    messages
        .iter()
        .flat_map(|m| m.content.iter())
        .filter_map(|b| match b {
            ContentBlock::ToolResult {
                content, is_error, ..
            } => Some((content.clone(), *is_error)),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn plan_mode_blocks_writes() {
    let root = temp_project("plan");
    let provider = Arc::new(MockProvider::new("mock-model"));
    provider.push_tool_call(
        "c1",
        "write_file",
        json!({"path": "blocked.txt", "content": "x"}),
    );
    provider.push_text("cannot write in plan mode");
    let mut agent = Agent::with_provider(config(Mode::Plan), &root, provider.clone()).unwrap();
    let _ = agent.run_prompt("write a file").await.unwrap();
    assert!(!root.join("blocked.txt").exists());
    let out = results(&provider.requests()[1].messages);
    assert!(out
        .iter()
        .any(|(c, err)| *err && c.contains("plan mode is read-only")));
    let _ = fs::remove_dir_all(&root);
}

#[tokio::test]
async fn destructive_commands_always_ask_even_in_full_auto() {
    let root = temp_project("destructive");
    fs::write(root.join("keep.txt"), "important").unwrap();
    let provider = Arc::new(MockProvider::new("mock-model"));
    provider.push_tool_call("c1", "bash", json!({"command": "rm -rf keep.txt"}));
    provider.push_text("stopped");
    // No interactive prompt and no approve_all: the destructive call must be denied.
    let mut agent = Agent::with_provider(config(Mode::FullAuto), &root, provider.clone()).unwrap();
    let _ = agent.run_prompt("clean up").await.unwrap();
    assert!(
        root.join("keep.txt").exists(),
        "destructive command must not run without approval"
    );
    let out = results(&provider.requests()[1].messages);
    assert!(out
        .iter()
        .any(|(c, err)| *err && c.contains("destructive command")));
    let _ = fs::remove_dir_all(&root);
}

#[tokio::test]
async fn writes_outside_project_require_approval() {
    let root = temp_project("outside");
    let provider = Arc::new(MockProvider::new("mock-model"));
    provider.push_tool_call(
        "c1",
        "write_file",
        json!({"path": "../escape.txt", "content": "nope"}),
    );
    provider.push_text("stopped");
    let mut agent = Agent::with_provider(config(Mode::FullAuto), &root, provider.clone()).unwrap();
    let _ = agent.run_prompt("escape").await.unwrap();
    let escaped = root.parent().unwrap().join("escape.txt");
    assert!(
        !escaped.exists(),
        "path outside the project must not be written without approval"
    );
    let out = results(&provider.requests()[1].messages);
    assert!(out
        .iter()
        .any(|(c, err)| *err && c.contains("outside the project")));
    let _ = fs::remove_dir_all(&root);
}

#[tokio::test]
async fn auto_edit_allows_file_edits_without_shell() {
    let root = temp_project("autoedit");
    fs::write(root.join("f.txt"), "old").unwrap();
    let provider = Arc::new(MockProvider::new("mock-model"));
    provider.push_tool_call("r", "read_file", json!({"path": "f.txt"}));
    provider.push_tool_call(
        "e",
        "edit_file",
        json!({"path": "f.txt", "old_string": "old", "new_string": "new"}),
    );
    provider.push_tool_call("b", "bash", json!({"command": "echo hi"}));
    provider.push_text("done");
    let mut agent = Agent::with_provider(config(Mode::AutoEdit), &root, provider.clone()).unwrap();
    let _ = agent.run_prompt("update f.txt").await.unwrap();
    assert_eq!(fs::read_to_string(root.join("f.txt")).unwrap(), "new");
    let out = results(&provider.requests()[3].messages);
    assert!(out
        .iter()
        .any(|(c, err)| *err && c.contains("Permission denied for `bash`")));
    let _ = fs::remove_dir_all(&root);
}
