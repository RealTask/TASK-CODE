---
name: security-audit
description: Audit code for security vulnerabilities and unsafe handling of untrusted data.
---

# Security Audit

Use when reviewing authentication, input handling, file access, shell execution or dependencies.

## Checklist

1. Injection: shell commands built from user input, SQL string concatenation, path traversal.
2. Secrets: hardcoded keys, tokens logged or committed, secrets in error messages.
3. Access control: missing permission checks, trusting client-supplied roles or IDs.
4. Data handling: unsafe deserialization, unbounded input sizes, SSRF in URL fetching.
5. Dependencies: known-vulnerable versions, unmaintained crates.
6. Sandboxing: destructive operations guarded, writes constrained to the project.

## Output

For each finding: severity, location, exploit scenario in one sentence, and the fix. Verify each finding by reading the code; do not report theoretical issues without a concrete path. If nothing is found, say so and list what was checked.
