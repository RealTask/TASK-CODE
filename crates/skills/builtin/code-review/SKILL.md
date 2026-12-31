---
name: code-review
description: Review a diff for correctness, security, performance and maintainability.
---

# Code Review

Use when asked to review changes, a pull request, or your own work before finishing.

## Workflow

1. **Read the diff and its context**: use `git_diff` (and `git_diff` with `staged: true` when relevant). For each changed file, read enough surrounding code to judge the change.
2. **Check correctness first**: edge cases, error paths, off-by-one errors, integer overflow, concurrency, resource cleanup, and compatibility with existing callers.
3. **Check tests**: do new behaviours have tests that would fail if the code were wrong? Are tests asserting behaviour rather than implementation details?
4. **Check security**: untrusted input, injection, path traversal, authorization checks, secret leakage, unsafe deserialization.
5. **Check performance**: accidental O(n^2), blocking calls in async code, unbounded memory/output, unnecessary I/O or clones in hot paths.
6. **Check maintainability**: naming, visibility, API compatibility, duplication, dead code, comments that explain "why" rather than "what".
7. **Check scope**: unrelated edits, formatting churn, debug output, commented-out code, leftover TODOs.

## Severity levels

- **Blocker**: incorrect behaviour, data loss, security hole, broken build or tests.
- **Should-fix**: likely bug, missing test for a key case, clear performance or API problem.
- **Nit**: style or clarity suggestion that does not block merge.

## Output

Group findings by severity. For each finding give the file and line (or symbol), why it matters, and a concrete fix. Say explicitly when a category has no findings. Do not invent issues to fill the report, and do not rewrite the whole change unless asked.
