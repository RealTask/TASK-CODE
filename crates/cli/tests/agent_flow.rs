use serde_json::json;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use taskcode_core::agent::{Agent, AgentEvent, ApprovalDecision};
use taskcode_core::config::Config;
use taskcode_core::session::Session;
use taskcode_llm::mock::MockProvider;
use taskcode_llm::{ContentBlock, Message};
use taskcode_safety::Mode;
use tokio::sync::mpsc;

fn temp_project(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "taskcode-it-{tag}-{}-{}",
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

fn test_config(mode: Mode) -> Config {
    let mut cfg = Config::default();
    cfg.provider.kind = "mock".into();
    cfg.provider.model = "mock-model".into();
    cfg.safety.mode = mode;
    cfg.agent.verify_after_edits = false;
    cfg
}

fn tool_result_texts(messages: &[Message]) -> Vec<String> {
    messages
        .iter()
        .flat_map(|m| m.content.iter())
        .filter_map(|b| match b {
            ContentBlock::ToolResult { content, .. } => Some(content.clone()),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn agent_loop_runs_tools_and_returns_final_answer() {
    let root = temp_project("flow");
    fs::write(root.join("input.txt"), "hello world").unwrap();
    let provider = Arc::new(MockProvider::new("mock-model"));
    provider.push_tool_call("call_1", "read_file", json!({"path": "input.txt"}));
    provider.push_tool_call(
        "call_2",
        "write_file",
        json!({"path": "out.txt", "content": "HELLO"}),
    );
    provider.push_text("Created out.txt.");

    let mut agent =
        Agent::with_provider(test_config(Mode::FullAuto), &root, provider.clone()).unwrap();
    agent.set_approve_all(true);
    let text = agent.run_prompt("copy the file").await.unwrap();

    assert_eq!(text, "Created out.txt.");
    assert_eq!(fs::read_to_string(root.join("out.txt")).unwrap(), "HELLO");
    let requests = provider.requests();
    assert_eq!(requests.len(), 3, "read turn, write turn, final answer");
    assert!(requests[0].tools.iter().any(|t| t.name == "write_file"));
    assert!(requests[0].system.contains("TASK CODE"));
    let results = tool_result_texts(&requests[1].messages);
    assert!(
        results.iter().any(|r| r.contains("hello world")),
        "read_file output is fed back to the model"
    );
    assert!(requests[2].messages.iter().any(|m| m
        .content
        .iter()
        .any(|b| matches!(b, ContentBlock::ToolUse { name, .. } if name == "write_file"))));
    assert!(
        !Session::list(&root).is_empty(),
        "session is saved to .taskcode/sessions"
    );
    let _ = fs::remove_dir_all(&root);
}

#[tokio::test]
async fn edit_requires_read_and_detects_disk_changes() {
    let root = temp_project("edit");
    fs::write(root.join("a.txt"), "one\ntwo\n").unwrap();
    let provider = Arc::new(MockProvider::new("mock-model"));
    // 1) edit without reading -> error
    provider.push_tool_call(
        "e1",
        "edit_file",
        json!({"path": "a.txt", "old_string": "two", "new_string": "TWO"}),
    );
    // 2) read, then edit succeeds
    provider.push_tool_call("r1", "read_file", json!({"path": "a.txt"}));
    provider.push_tool_call(
        "e2",
        "edit_file",
        json!({"path": "a.txt", "old_string": "two", "new_string": "TWO"}),
    );
    provider.push_text("edited");

    let mut agent =
        Agent::with_provider(test_config(Mode::FullAuto), &root, provider.clone()).unwrap();
    agent.set_approve_all(true);
    let text = agent.run_prompt("edit a.txt").await.unwrap();
    assert_eq!(text, "edited");
    assert_eq!(
        fs::read_to_string(root.join("a.txt")).unwrap(),
        "one\nTWO\n"
    );

    let requests = provider.requests();
    let first_results = tool_result_texts(&requests[1].messages);
    assert!(first_results
        .iter()
        .any(|r| r.contains("must be read before it is edited")));
    let _ = fs::remove_dir_all(&root);
}

#[tokio::test]
async fn interactive_approval_allows_or_denies() {
    let root = temp_project("approval");
    let provider = Arc::new(MockProvider::new("mock-model"));
    provider.push_tool_call(
        "c1",
        "write_file",
        json!({"path": "approved.txt", "content": "yes"}),
    );
    provider.push_tool_call(
        "c2",
        "write_file",
        json!({"path": "denied.txt", "content": "no"}),
    );
    provider.push_text("finished");

    let mut agent = Agent::with_provider(test_config(Mode::Ask), &root, provider).unwrap();
    let (tx, mut rx) = mpsc::unbounded_channel();
    agent.attach_events(tx, true);
    let handle = tokio::spawn(async move { agent.run_prompt("write files").await });

    let mut approvals = 0;
    let mut finished = None;
    while finished.is_none() {
        match rx.recv().await.expect("event") {
            AgentEvent::ApprovalRequest { tool, respond, .. } => {
                assert_eq!(tool, "write_file");
                approvals += 1;
                let decision = if approvals == 1 {
                    ApprovalDecision::Yes
                } else {
                    ApprovalDecision::No
                };
                let _ = respond.send(decision);
            }
            AgentEvent::TurnFinished { text } => finished = Some(text),
            _ => {}
        }
    }
    assert_eq!(approvals, 2);
    assert_eq!(finished.as_deref(), Some("finished"));
    let text = handle.await.unwrap().unwrap();
    assert_eq!(text, "finished");
    assert_eq!(
        fs::read_to_string(root.join("approved.txt")).unwrap(),
        "yes"
    );
    assert!(
        !root.join("denied.txt").exists(),
        "denied write must not happen"
    );
    let _ = fs::remove_dir_all(&root);
}

#[tokio::test]
async fn subagent_uses_read_only_tools_and_returns_findings() {
    let root = temp_project("subagent");
    fs::write(root.join("notes.txt"), "the secret word is pineapple").unwrap();
    let provider = Arc::new(MockProvider::new("mock-model"));
    provider.push_tool_call(
        "outer1",
        "spawn_subagent",
        json!({"prompt": "find the secret word"}),
    );
    provider.push_tool_call("sub1", "read_file", json!({"path": "notes.txt"}));
    provider.push_text("The secret word is pineapple.");
    provider.push_text("Found it via subagent.");

    let mut agent =
        Agent::with_provider(test_config(Mode::FullAuto), &root, provider.clone()).unwrap();
    agent.set_approve_all(true);
    let text = agent.run_prompt("investigate").await.unwrap();
    assert_eq!(text, "Found it via subagent.");
    let requests = provider.requests();
    assert!(
        requests[1]
            .tools
            .iter()
            .all(|t| !matches!(t.name.as_str(), "write_file" | "bash" | "edit_file")),
        "subagent only gets read-only tools"
    );
    let results = tool_result_texts(&requests[3].messages);
    assert!(results.iter().any(|r| r.contains("pineapple")));
    let _ = fs::remove_dir_all(&root);
}

#[tokio::test]
async fn goal_loop_repeats_until_check_passes() {
    let root = temp_project("goal");
    let provider = Arc::new(MockProvider::new("mock-model"));
    provider.push_text("not yet");
    provider.push_tool_call(
        "w1",
        "write_file",
        json!({"path": "done.txt", "content": "ok"}),
    );
    provider.push_text("now it should pass");

    let mut agent =
        Agent::with_provider(test_config(Mode::FullAuto), &root, provider.clone()).unwrap();
    agent.set_approve_all(true);
    let result = agent
        .run_goal("create done.txt", "test -f done.txt", 3)
        .await
        .unwrap();
    assert_eq!(result, "now it should pass");
    assert!(root.join("done.txt").exists());
    assert_eq!(provider.requests().len(), 3);
    let _ = fs::remove_dir_all(&root);
}

#[tokio::test]
async fn compaction_replaces_old_messages_with_summary() {
    let root = temp_project("compact");
    let provider = Arc::new(MockProvider::new("mock-model"));
    provider.push_text("SUMMARY: user asked for help; nothing changed.");
    let mut agent = Agent::with_provider(test_config(Mode::Ask), &root, provider.clone()).unwrap();
    agent.messages.push(Message::user_text("first"));
    agent.messages.push(Message::assistant_text("reply one"));
    agent.messages.push(Message::user_text("second"));
    agent.messages.push(Message::assistant_text("reply two"));
    agent.compact_context().await.unwrap();
    assert_eq!(agent.messages.len(), 3);
    assert!(agent.messages[0].text().contains("SUMMARY:"));
    assert_eq!(agent.messages[1].text(), "second");
    assert_eq!(agent.messages[2].text(), "reply two");
    let _ = fs::remove_dir_all(&root);
}
