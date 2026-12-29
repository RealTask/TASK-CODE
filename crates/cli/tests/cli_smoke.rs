use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_taskcode")
}

#[test]
fn help_lists_usage_and_flags() {
    let out = Command::new(bin())
        .arg("--help")
        .output()
        .expect("run taskcode --help");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("TASK CODE"));
    assert!(stdout.contains("--print"));
    assert!(stdout.contains("doctor"));
    assert!(stdout.contains("--resume"));
}

#[test]
fn skill_new_creates_project_skill() {
    let root = std::env::temp_dir().join(format!("taskcode-cli-skill-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let out = Command::new(bin())
        .current_dir(&root)
        .args(["skill", "new", "my-flow"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let path = root
        .join(".taskcode")
        .join("skills")
        .join("my-flow")
        .join("SKILL.md");
    assert!(path.exists());
    let content = std::fs::read_to_string(&path).unwrap();
    assert!(content.contains("name: my-flow"));
    assert!(content.contains("description:"));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn config_command_prints_paths_and_provider() {
    let out = Command::new(bin()).args(["config"]).output().unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("provider:"));
    assert!(stdout.contains("api key env:"));
    assert!(stdout.contains("base url:"));
}

#[test]
fn completions_prints_shell_script() {
    for shell in ["bash", "zsh", "fish", "powershell"] {
        let out = Command::new(bin())
            .args(["completions", shell])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "completions {shell} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            stdout.contains("taskcode"),
            "completion output for {shell} should mention taskcode"
        );
        assert!(
            stdout.len() > 100,
            "completion output for {shell} too short"
        );
    }
}

#[test]
fn sessions_list_show_and_delete() {
    let root = std::env::temp_dir().join(format!("taskcode-cli-sessions-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let mut session =
        taskcode_core::session::Session::new("mock-model", "ask", root.to_str().unwrap());
    session
        .messages
        .push(taskcode_llm::Message::user_text("hello session"));
    session
        .messages
        .push(taskcode_llm::Message::assistant_text("hi there"));
    let path = session.save(&root).unwrap();
    let id = session.meta.id.clone();

    let list = Command::new(bin())
        .current_dir(&root)
        .args(["sessions", "list", "--json"])
        .output()
        .unwrap();
    assert!(
        list.status.success(),
        "{}",
        String::from_utf8_lossy(&list.stderr)
    );
    let list_stdout = String::from_utf8_lossy(&list.stdout);
    assert!(list_stdout.contains(&id));
    assert!(list_stdout.contains("mock-model"));

    let show = Command::new(bin())
        .current_dir(&root)
        .args(["sessions", "show", &id])
        .output()
        .unwrap();
    assert!(
        show.status.success(),
        "{}",
        String::from_utf8_lossy(&show.stderr)
    );
    let show_stdout = String::from_utf8_lossy(&show.stdout);
    assert!(show_stdout.contains("hello session"));
    assert!(show_stdout.contains("hi there"));

    let bad = Command::new(bin())
        .current_dir(&root)
        .args(["sessions", "delete", "../escape"])
        .output()
        .unwrap();
    assert!(!bad.status.success(), "path traversal id must be rejected");

    let delete = Command::new(bin())
        .current_dir(&root)
        .args(["sessions", "delete", &id])
        .output()
        .unwrap();
    assert!(
        delete.status.success(),
        "{}",
        String::from_utf8_lossy(&delete.stderr)
    );
    assert!(!path.exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn command_new_and_list_manage_custom_commands() {
    let root = std::env::temp_dir().join(format!("taskcode-cli-command-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let new = Command::new(bin())
        .current_dir(&root)
        .args(["command", "new", "ship"])
        .output()
        .unwrap();
    assert!(
        new.status.success(),
        "{}",
        String::from_utf8_lossy(&new.stderr)
    );
    let path = root.join(".taskcode").join("commands").join("ship.md");
    assert!(path.exists());
    let list = Command::new(bin())
        .current_dir(&root)
        .args(["command", "list"])
        .output()
        .unwrap();
    assert!(list.status.success());
    let stdout = String::from_utf8_lossy(&list.stdout);
    assert!(stdout.contains("/ship"));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn init_creates_taskcode_md_once() {
    let root = std::env::temp_dir().join(format!("taskcode-cli-init-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let first = Command::new(bin())
        .current_dir(&root)
        .arg("init")
        .output()
        .unwrap();
    assert!(first.status.success());
    let path = root.join("TASKCODE.md");
    assert!(path.exists());
    let content = std::fs::read_to_string(&path).unwrap();
    assert!(content.contains("TASKCODE.md"));
    let second = Command::new(bin())
        .current_dir(&root)
        .arg("init")
        .output()
        .unwrap();
    assert!(second.status.success());
    let stdout = String::from_utf8_lossy(&second.stdout);
    assert!(stdout.contains("already exists"));
    let _ = std::fs::remove_dir_all(&root);
}
