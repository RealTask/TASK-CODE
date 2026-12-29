use std::env;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SandboxStatus {
    /// `landlock`, `seatbelt`, `external` or `none`.
    pub kind: &'static str,
    pub active: bool,
    pub detail: String,
}

/// Detect whether the process is running inside an OS sandbox.
///
/// TASK CODE does not implement kernel sandboxing itself. It detects the
/// sandbox of the host process: on Linux, a Landlock launcher sets
/// `TASKCODE_SANDBOX=landlock`; on macOS, a Seatbelt profile wrapper sets
/// `TASKCODE_SANDBOX=seatbelt`. Without such a wrapper the status is reported
/// as inactive and the UI shows that command filters are not a sandbox.
pub fn detect() -> SandboxStatus {
    match env::var("TASKCODE_SANDBOX")
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "landlock" => SandboxStatus {
            kind: "landlock",
            active: true,
            detail: "running inside a Landlock sandbox".into(),
        },
        "seatbelt" => SandboxStatus {
            kind: "seatbelt",
            active: true,
            detail: "running inside a macOS Seatbelt sandbox".into(),
        },
        "" | "0" | "off" | "none" => SandboxStatus {
            kind: "none",
            active: false,
            detail: "no OS sandbox active; command filters are not a sandbox".into(),
        },
        other => SandboxStatus {
            kind: "external",
            active: true,
            detail: format!("running inside an external sandbox ({other})"),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_inactive_without_wrapper() {
        // The test process does not set TASKCODE_SANDBOX unless the runner does.
        if env::var("TASKCODE_SANDBOX").is_err() {
            let s = detect();
            assert!(!s.active);
            assert_eq!(s.kind, "none");
        }
    }
}
