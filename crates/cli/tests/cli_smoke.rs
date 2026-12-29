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
}
