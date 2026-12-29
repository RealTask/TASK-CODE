---
name: code-review
description: Review a diff for correctness, security, performance and maintainability.
---

# Code Review

Use when asked to review changes, a pull request, or your own work before finishing.

## Checklist

1. Correctness: edge cases, error paths, off-by-one, integer overflow, concurrency.
2. Tests: do new behaviours have tests that would fail if the code were wrong?
3. Security: untrusted input, command injection, path traversal, secret leakage.
4. API design: naming, visibility, backwards compatibility, unnecessary public surface.
5. Performance: accidental O(n^2), blocking calls in async code, unbounded memory or output.
6. Style: matches the surrounding code; no dead code or commented-out blocks.

## Output

Group findings by severity: blocker, should-fix, nit. For each finding give the file, the line or symbol, why it matters, and a concrete fix. Say explicitly when a category has no findings. Do not invent issues to fill the report.
