//! Built-in sandbox for shell commands and process execution.
//!
//! TASK CODE enforces a built-in sandbox by default:
//! - **Linux**: Landlock applied to every spawned command via `pre_exec`,
//!   confining writes to the project root, temporary directory, `~/.taskcode`
//!   and tool build caches.
//! - **macOS**: a generated Seatbelt (`.sb`) profile executed through
//!   `/usr/bin/sandbox-exec` with the same write boundaries.
//! - **Other platforms**: policy enforcement (project-scoped working directory,
//!   credential-scrubbed environment, destructive-command guard, timeouts).
//!
//! `detect()` also recognises an external Landlock/Seatbelt wrapper via
//! `TASKCODE_SANDBOX` so existing launchers keep working.

use regex::Regex;
use std::env;
#[cfg(target_os = "linux")]
use std::ffi::CString;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SandboxConfig {
    /// Enable the built-in sandbox for shell commands.
    pub enabled: bool,
    /// Deny TCP bind/connect at the OS level where supported (Linux ABI >= 4).
    pub restrict_network: bool,
    /// Remove credential-like environment variables from child processes.
    pub scrub_env: bool,
}

impl Default for SandboxConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            restrict_network: false,
            scrub_env: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SandboxStatus {
    /// `landlock`, `seatbelt`, `policy`, `external` or `none`.
    pub kind: &'static str,
    pub active: bool,
    /// True when OS-level kernel confinement is enforced (false for policy-only).
    pub enforced: bool,
    pub detail: String,
}

impl SandboxStatus {
    /// Effective status for the built-in sandbox, including external wrappers.
    pub fn from_config(config: &SandboxConfig, root: &Path) -> Self {
        if !config.enabled {
            return Self {
                kind: "none",
                active: false,
                enforced: false,
                detail: "built-in sandbox disabled (--no-sandbox)".into(),
            };
        }
        let external = detect();
        if external.active && external.kind != "none" {
            return Self {
                kind: "external",
                active: true,
                enforced: true,
                detail: format!("external wrapper ({}) + built-in policy", external.kind),
            };
        }
        #[cfg(target_os = "linux")]
        if linux::landlock_abi() >= 1 {
            return Self {
                kind: "landlock",
                active: true,
                enforced: true,
                detail: format!(
                    "built-in Landlock confinement (ABI {}) on {}",
                    linux::landlock_abi(),
                    root.display()
                ),
            };
        }
        #[cfg(target_os = "macos")]
        {
            Self {
                kind: "seatbelt",
                active: true,
                enforced: true,
                detail: format!("built-in macOS Seatbelt profile on {}", root.display()),
            }
        }
        #[cfg(not(target_os = "macos"))]
        Self {
            kind: "policy",
            active: true,
            enforced: false,
            detail: format!(
                "built-in policy sandbox on {} (cwd, env, command guard; no OS kernel confinement available)",
                root.display()
            ),
        }
    }
}

/// Detect whether the process is running inside an externally configured OS sandbox.
pub fn detect() -> SandboxStatus {
    match env::var("TASKCODE_SANDBOX")
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "landlock" => SandboxStatus {
            kind: "landlock",
            active: true,
            enforced: true,
            detail: "running inside a Landlock sandbox".into(),
        },
        "seatbelt" => SandboxStatus {
            kind: "seatbelt",
            active: true,
            enforced: true,
            detail: "running inside a macOS Seatbelt sandbox".into(),
        },
        "" | "0" | "off" | "none" => SandboxStatus {
            kind: "none",
            active: false,
            enforced: false,
            detail: "no OS sandbox active; command filters are not a sandbox".into(),
        },
        other => SandboxStatus {
            kind: "external",
            active: true,
            enforced: true,
            detail: format!("running inside an external sandbox ({other})"),
        },
    }
}

/// A configured built-in sandbox bound to a project root.
#[derive(Clone, Debug)]
pub struct Sandbox {
    config: SandboxConfig,
    /// Directories where sandboxed commands may create or modify files.
    pub writable_roots: Vec<PathBuf>,
}

impl Sandbox {
    pub fn new(config: SandboxConfig, root: &Path) -> Self {
        let mut writable = vec![root.to_path_buf(), env::temp_dir()];
        let home = env::var_os("HOME").or_else(|| env::var_os("USERPROFILE"));
        if let Some(home) = home {
            let home = PathBuf::from(home);
            writable.push(home.join(".taskcode"));
            for name in [
                ".cargo",
                ".rustup",
                ".npm",
                ".cache",
                ".local/share",
                ".pnpm-store",
                ".dotnet",
                ".m2",
                ".gradle",
                ".venv",
            ] {
                writable.push(home.join(name));
            }
        }
        if let Some(cargo) = env::var_os("CARGO_HOME") {
            writable.push(PathBuf::from(cargo));
        }
        if let Some(rustup) = env::var_os("RUSTUP_HOME") {
            writable.push(PathBuf::from(rustup));
        }
        if let Some(cache) = env::var_os("XDG_CACHE_HOME") {
            writable.push(PathBuf::from(cache));
        }
        // Resolve symlinked paths (for example /var -> /private/var on macOS)
        // so OS sandbox rules match the real path of every writable root.
        let writable = writable
            .into_iter()
            .map(|p| std::fs::canonicalize(&p).unwrap_or(p))
            .collect::<Vec<_>>();
        let mut seen = std::collections::BTreeSet::new();
        let mut writable = writable;
        writable.retain(|p| seen.insert(p.clone()));
        Self {
            config,
            writable_roots: writable,
        }
    }

    pub fn config(&self) -> &SandboxConfig {
        &self.config
    }

    pub fn status(&self, root: &Path) -> SandboxStatus {
        SandboxStatus::from_config(&self.config, root)
    }

    /// Reject indisputably destructive commands before spawning a shell.
    pub fn check_command(&self, command: &str) -> Result<(), String> {
        if !self.config.enabled {
            return Ok(());
        }
        if let Some(reason) = forbidden_command_reason(command) {
            return Err(format!(
                "sandbox blocked a destructive command ({reason}); use --no-sandbox only if you intentionally need it"
            ));
        }
        Ok(())
    }

    /// Build a configured `std::process::Command` with sandbox enforcement applied.
    /// Callers set stdio on the returned command.
    pub fn build_command(
        &self,
        root: &Path,
        program: &str,
        args: &[&str],
    ) -> std::process::Command {
        let mut cmd = std::process::Command::new(program);
        cmd.args(args);
        cmd.current_dir(root);
        if self.config.enabled {
            let status = self.status(root);
            cmd.env("TASKCODE", "1");
            cmd.env("TASKCODE_SANDBOX", status.kind);
            if self.config.scrub_env {
                scrub_env(&mut cmd);
            }
            #[cfg(target_os = "linux")]
            if status.enforced && status.kind == "landlock" {
                self.apply_landlock(&mut cmd);
            }
            #[cfg(target_os = "macos")]
            if status.enforced && status.kind == "seatbelt" {
                return wrap_seatbelt(cmd, root, program, args, &self.config);
            }
        }
        cmd
    }
}

fn scrub_env(cmd: &mut std::process::Command) {
    for (key, _) in env::vars_os() {
        let name = key.to_string_lossy().to_ascii_uppercase();
        if name.contains("API_KEY")
            || name.contains("SECRET")
            || name.contains("TOKEN")
            || name.contains("PASSWORD")
            || name.contains("PASSWD")
            || name.contains("CREDENTIAL")
            || name.contains("PRIVATE_KEY")
        {
            cmd.env_remove(&key);
        }
    }
}

fn forbidden_patterns() -> &'static Vec<(Regex, &'static str)> {
    static PATTERNS: OnceLock<Vec<(Regex, &'static str)>> = OnceLock::new();
    PATTERNS.get_or_init(|| {
        let specs: &[(&str, &str)] = &[
            (
                r"(?i)\brm\s+-[a-z]*r[a-z]*f[a-z]*\s+/(?:\s|[;&|]|$)",
                "recursive deletion of /",
            ),
            (
                r"(?i)\brm\s+-[a-z]*r[a-z]*f[a-z]*\s+~(?:\s|[;&|]|$)",
                "recursive deletion of home",
            ),
            (r"(?i)\bsudo\b", "privilege escalation"),
            (r"(?i)\bmkfs(\.[a-z0-9]+)?\b", "filesystem formatting"),
            (r"(?i)\bdd\b[^;|]*\bof=/dev/", "raw device write"),
            (
                r"(?i)\bchmod\s+-[a-z]*R[a-z]*\s+777\s+/",
                "world-writable root",
            ),
            (r"(?i)\bformat\s+[a-z]:", "Windows disk formatting"),
            (r"(?i)\bdel\s+/s\s+/q\b", "Windows recursive deletion"),
            (
                r"(?i)\b(shutdown|reboot|halt|poweroff)\b",
                "system power control",
            ),
            (r"(?i)>\s*/dev/(sd|nvme|hd)[a-z0-9]", "raw disk write"),
            (r"(?i):\(\)\s*\{\s*:\s*\|\s*:\s*&\s*\}\s*;", "fork bomb"),
        ];
        specs
            .iter()
            .map(|(pat, reason)| (Regex::new(pat).expect("valid sandbox pattern"), *reason))
            .collect()
    })
}

fn forbidden_command_reason(command: &str) -> Option<&'static str> {
    for (re, reason) in forbidden_patterns() {
        if re.is_match(command) {
            return Some(reason);
        }
    }
    None
}

#[cfg(target_os = "macos")]
fn wrap_seatbelt(
    cmd: std::process::Command,
    root: &Path,
    program: &str,
    args: &[&str],
    config: &SandboxConfig,
) -> std::process::Command {
    let profile = seatbelt_profile(root, config);
    let dir = env::temp_dir().join("taskcode-sandbox");
    let _ = std::fs::create_dir_all(&dir);
    static NEXT_PROFILE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = NEXT_PROFILE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let path = dir.join(format!("taskcode-{}-{seq}.sb", std::process::id()));
    if std::fs::write(&path, profile).is_err() {
        return cmd;
    }
    let mut wrapped = std::process::Command::new("/usr/bin/sandbox-exec");
    wrapped.arg("-f").arg(&path).arg(program).args(args);
    wrapped.current_dir(root);
    for (key, value) in cmd.get_envs() {
        if let Some(value) = value {
            wrapped.env(key, value);
        } else {
            wrapped.env_remove(key);
        }
    }
    wrapped
}

#[cfg(target_os = "macos")]
fn seatbelt_profile(root: &Path, config: &SandboxConfig) -> String {
    fn sb_quote(path: &Path) -> String {
        path.to_string_lossy()
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
    }
    let mut out = String::from(
        "(version 1)\n\
         (deny default)\n\
         (allow process-exec)\n\
         (allow process-fork)\n\
         (allow signal)\n\
         (allow file-read*)\n\
         (allow file-read-metadata)\n\
         (allow sysctl-read)\n\
         (allow mach-lookup)\n\
         (allow user-preference-read)\n",
    );
    for dir in &Sandbox::new(config.clone(), root).writable_roots {
        out.push_str(&format!(
            "(allow file-write* (subpath \"{}\"))\n",
            sb_quote(dir)
        ));
    }
    out.push_str("(allow file-write* (literal \"/dev/null\"))\n");
    if config.restrict_network {
        out.push_str("(deny network*)\n");
    } else {
        out.push_str("(allow network*)\n");
    }
    out
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use std::io;
    use std::mem::size_of;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::process::CommandExt;

    pub const LANDLOCK_CREATE_RULESET_VERSION: libc::c_uint = 1 << 30;
    const LANDLOCK_RULE_PATH_BENEATH: libc::c_uint = 1;
    const LANDLOCK_ACCESS_NET_BIND_TCP: u64 = 1 << 0;
    const LANDLOCK_ACCESS_NET_CONNECT_TCP: u64 = 1 << 1;

    const FS_EXECUTE: u64 = 1 << 0;
    const FS_WRITE_FILE: u64 = 1 << 1;
    const FS_READ_FILE: u64 = 1 << 2;
    const FS_READ_DIR: u64 = 1 << 3;
    const FS_REMOVE_DIR: u64 = 1 << 4;
    const FS_REMOVE_FILE: u64 = 1 << 5;
    const FS_MAKE_CHAR: u64 = 1 << 6;
    const FS_MAKE_DIR: u64 = 1 << 7;
    const FS_MAKE_REG: u64 = 1 << 8;
    const FS_MAKE_SOCK: u64 = 1 << 9;
    const FS_MAKE_FIFO: u64 = 1 << 10;
    const FS_MAKE_BLOCK: u64 = 1 << 11;
    const FS_MAKE_SYM: u64 = 1 << 12;
    const FS_REFER: u64 = 1 << 13;
    const FS_TRUNCATE: u64 = 1 << 14;

    const FS_BASE_READ: u64 = FS_EXECUTE | FS_READ_FILE | FS_READ_DIR;
    const FS_BASE_WRITE: u64 = FS_WRITE_FILE
        | FS_REMOVE_DIR
        | FS_REMOVE_FILE
        | FS_MAKE_CHAR
        | FS_MAKE_DIR
        | FS_MAKE_REG
        | FS_MAKE_SOCK
        | FS_MAKE_FIFO
        | FS_MAKE_BLOCK
        | FS_MAKE_SYM;

    #[repr(C)]
    struct RulesetAttr {
        handled_access_fs: u64,
        handled_access_net: u64,
    }

    #[repr(C)]
    struct PathBeneathAttr {
        allowed_access: u64,
        parent_fd: i32,
    }

    pub fn landlock_abi() -> i64 {
        unsafe {
            libc::syscall(
                libc::SYS_landlock_create_ruleset,
                std::ptr::null::<RulesetAttr>(),
                0,
                LANDLOCK_CREATE_RULESET_VERSION,
            ) as i64
        }
    }

    impl Sandbox {
        pub(crate) fn apply_landlock(&self, cmd: &mut std::process::Command) {
            let abi = landlock_abi();
            if abi < 1 {
                return;
            }
            let mut handled = FS_BASE_READ | FS_BASE_WRITE;
            if abi >= 2 {
                handled |= FS_REFER;
            }
            if abi >= 3 {
                handled |= FS_TRUNCATE;
            }
            let read_access = FS_BASE_READ;
            let mut write_access = FS_BASE_READ | FS_BASE_WRITE;
            if abi >= 2 {
                write_access |= FS_REFER;
            }
            if abi >= 3 {
                write_access |= FS_TRUNCATE;
            }
            let restrict_net = self.config.restrict_network && abi >= 4;
            let handled_net = if restrict_net {
                LANDLOCK_ACCESS_NET_BIND_TCP | LANDLOCK_ACCESS_NET_CONNECT_TCP
            } else {
                0
            };
            let attr_size = if abi >= 4 {
                size_of::<RulesetAttr>()
            } else {
                size_of::<u64>()
            };

            // Precompute all C strings outside pre_exec (async-signal-safe closure).
            let mut rules: Vec<(CString, u64)> = Vec::new();
            if let Ok(root) = CString::new("/") {
                rules.push((root, read_access));
            }
            for dir in &self.writable_roots {
                if dir.exists() {
                    if let Ok(path) = CString::new(dir.as_os_str().as_bytes()) {
                        rules.push((path, write_access));
                    }
                }
            }
            if rules.len() < 2 {
                return;
            }

            unsafe {
                cmd.pre_exec(move || {
                    // landlock_restrict_self requires CAP_SYS_ADMIN or no_new_privs.
                    // CI runners and unprivileged users lack CAP_SYS_ADMIN, so opt into
                    // no_new_privs before installing the ruleset (async-signal-safe).
                    libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0);
                    let attr = RulesetAttr {
                        handled_access_fs: handled,
                        handled_access_net: handled_net,
                    };
                    let fd = libc::syscall(
                        libc::SYS_landlock_create_ruleset,
                        &attr as *const RulesetAttr,
                        attr_size,
                        0,
                    );
                    if fd < 0 {
                        return handle_landlock_error(io::Error::last_os_error());
                    }
                    let ruleset_fd = fd as libc::c_int;
                    for (path, access) in &rules {
                        let dirfd = libc::open(path.as_ptr(), libc::O_PATH | libc::O_CLOEXEC);
                        if dirfd < 0 {
                            let err = io::Error::last_os_error();
                            libc::close(ruleset_fd);
                            return handle_landlock_error(err);
                        }
                        let rule = PathBeneathAttr {
                            allowed_access: *access,
                            parent_fd: dirfd,
                        };
                        let res = libc::syscall(
                            libc::SYS_landlock_add_rule,
                            ruleset_fd,
                            LANDLOCK_RULE_PATH_BENEATH,
                            &rule as *const PathBeneathAttr,
                            0,
                        );
                        libc::close(dirfd);
                        if res < 0 {
                            let err = io::Error::last_os_error();
                            libc::close(ruleset_fd);
                            return handle_landlock_error(err);
                        }
                    }
                    let res = libc::syscall(libc::SYS_landlock_restrict_self, ruleset_fd, 0);
                    libc::close(ruleset_fd);
                    if res < 0 {
                        return handle_landlock_error(io::Error::last_os_error());
                    }
                    Ok(())
                });
            }
        }
    }

    /// Kernel confinement is best effort. On kernels/container runtimes where
    /// Landlock setup fails, fall back to the policy sandbox instead of failing
    /// to spawn the command altogether.
    fn handle_landlock_error(_err: io::Error) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_respects_disabled_config() {
        let cfg = SandboxConfig {
            enabled: false,
            ..SandboxConfig::default()
        };
        let status = SandboxStatus::from_config(&cfg, Path::new("/tmp"));
        assert!(!status.active);
        assert_eq!(status.kind, "none");
    }

    #[test]
    fn status_is_active_with_defaults() {
        let status = SandboxStatus::from_config(&SandboxConfig::default(), Path::new("/tmp"));
        assert!(status.active);
        assert_ne!(status.kind, "none");
    }

    #[test]
    fn reports_inactive_without_wrapper() {
        if env::var("TASKCODE_SANDBOX").is_err() {
            let s = detect();
            assert!(!s.active);
            assert_eq!(s.kind, "none");
        }
    }

    #[test]
    fn writable_roots_include_project_and_temp() {
        let root = Path::new("/tmp/taskcode-proj");
        let sb = Sandbox::new(SandboxConfig::default(), root);
        let canon = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        assert!(sb.writable_roots.iter().any(|p| *p == canon(root)));
        assert!(sb
            .writable_roots
            .iter()
            .any(|p| *p == canon(&env::temp_dir())));
    }

    #[test]
    fn blocks_destructive_commands() {
        let sb = Sandbox::new(SandboxConfig::default(), Path::new("/tmp"));
        for cmd in [
            "rm -rf /",
            "rm -rf / --no-preserve-root",
            "sudo rm -rf /tmp/x",
            "mkfs.ext4 /dev/sda1",
            "dd if=/dev/zero of=/dev/sda",
            "chmod -R 777 /",
            "format c:",
            "del /s /q C:\\",
            "shutdown /s",
        ] {
            assert!(sb.check_command(cmd).is_err(), "should block: {cmd}");
        }
    }

    #[test]
    fn allows_normal_commands() {
        let sb = Sandbox::new(SandboxConfig::default(), Path::new("/tmp"));
        for cmd in [
            "cargo test --workspace",
            "rm -rf target/debug",
            "git status --short",
            "npm run build",
        ] {
            assert!(sb.check_command(cmd).is_ok(), "should allow: {cmd}");
        }
    }

    #[test]
    fn disabled_sandbox_allows_any_command() {
        let sb = Sandbox::new(
            SandboxConfig {
                enabled: false,
                ..SandboxConfig::default()
            },
            Path::new("/tmp"),
        );
        assert!(sb.check_command("rm -rf /").is_ok());
    }

    #[cfg(unix)]
    #[test]
    fn build_command_sets_sandbox_env_and_cwd() {
        let sb = Sandbox::new(SandboxConfig::default(), Path::new("/tmp"));
        let cmd = sb.build_command(Path::new("/tmp"), "bash", &["-lc", "true"]);
        assert_eq!(cmd.get_current_dir(), Some(Path::new("/tmp")));
        assert!(cmd
            .get_envs()
            .any(|(k, v)| k == "TASKCODE_SANDBOX" && v.is_some()));
    }
}
