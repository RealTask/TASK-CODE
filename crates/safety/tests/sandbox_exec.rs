#![cfg(unix)]

use std::process::Stdio;
use taskcode_safety::{Sandbox, SandboxConfig};

#[test]
fn spawned_command_runs_with_scrubbed_env_and_sandbox_marker() {
    let dir = std::env::temp_dir().join("taskcode-sandbox-exec-test");
    std::fs::create_dir_all(&dir).unwrap();
    // macOS reports /private/var/... from getcwd() even when temp_dir() uses
    // the /var symlink, so compare canonical paths.
    let dir = std::fs::canonicalize(&dir).unwrap();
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
    let mut fields = text.split('|');
    let pwd = fields.next().unwrap_or_default();
    let sandbox = fields.next().unwrap_or_default();
    let pwd_real = std::fs::canonicalize(pwd).unwrap_or_else(|_| pwd.into());
    assert_eq!(pwd_real, dir, "unexpected PWD in sandboxed child: {text}");
    assert_eq!(sandbox, status.kind, "unexpected sandbox marker: {text}");
    assert!(
        !text.contains("s3cr3t-value"),
        "secret leaked into child env: {text}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
