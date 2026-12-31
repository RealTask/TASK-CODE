---
name: security-audit
description: Audit code for vulnerabilities, trust-boundary mistakes and secret leakage.
---

# Security Audit

Use when asked to review security, harden a feature, or assess a suspicious code path. This is a defensive review, not an exploitation guide.

## Workflow

1. **Map trust boundaries**: where untrusted input enters (HTTP, CLI, files, env, model output, web pages) and where privileged actions happen (filesystem, shell, network, credentials, deserialization).
2. **Trace data flow** from each entry point to sensitive sinks. Check every place validation, encoding, authorization or sandboxing is assumed to happen.
3. **Review the common classes**:
   - injection: shell, SQL, template, path traversal, header/log injection,
   - authentication and authorization: missing checks, confused deputy, IDOR,
   - secrets: hardcoded keys, logs, error messages, command arguments, git history,
   - unsafe parsing: deserialization, archive extraction, zip-slip, symlink following,
   - resource limits: unbounded allocation, regex DoS, missing timeouts,
   - sandbox and permission controls: bypasses, overly broad allow-lists, fail-open defaults,
   - dependencies: known-vulnerable versions, unnecessary privileges.
4. **Check error paths**: failures should deny by default, not fall back to insecure behaviour.
5. **Verify findings** with a concrete scenario: input, path through code, and impact. Avoid speculative "might be" issues without a plausible path.

## Rules

- Do not run destructive tests or attempt real-world exploitation; use local, minimal reproductions.
- Never print or commit real credentials found during the audit; report their location and advise rotation.
- Distinguish confirmed vulnerabilities from hardening suggestions.

## Output

List findings ordered by severity (critical, high, medium, low, hardening), each with file/line, entry point, impact, and a concrete remediation. Note areas reviewed with no findings.
