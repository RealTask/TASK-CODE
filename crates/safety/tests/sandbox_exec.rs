#![cfg(unix)]

use std::process::Stdio;
use taskcode_safety::{Sandbox, SandboxConfig};

#[test]
fn spawned_command_runs_with_scrubbed_env_and_sandbox_marker() {
    let dir = std::env::temp_dir().join("taskcode-sandbox-exec-test");
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("TASKCODE_SANDBOX_TEST_SECRET", "s3cr3t-value");

    let sb = Sandbox::new(SandboxConfig::default(), &dir);
    let status = sb.status(&dir);
    let mut cmd = sb.build_command(
        &dir,
        "bash",
        &["-lc", "printf '%s|%s|%s' \"$PWD\" \"$TASKCODE_SANDBOX\" \"${TASKCODE_SANDBOX_TEST_SECRET:-}\""],
    );
    std::env::remove_var("TASKCODE_SANDBOX_TEST_SECRET");
    let output = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(
        text.contains(&format!("{}|{}|", dir.display(), status.kind)),
        "got: {text}"
    );
    assert!(
        !text.contains("s3cr3t-value"),
        "secret leaked into child env: {text}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
