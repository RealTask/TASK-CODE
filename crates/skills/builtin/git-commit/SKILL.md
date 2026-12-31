---
name: git-commit
description: Inspect changes and create clean, well-described commits.
---

# Git Commit

Use when the user asks to commit, stage, or summarise pending work. Do not commit unprompted.

## Workflow

1. Run `git_status` and `git_diff` to see what changed; inspect the full diff of every file you are about to commit.
2. Check for secrets, credentials, build output, editor junk, large binaries and unrelated edits. Never stage them.
3. Stage only the intended files (or use the commit tool deliberately when the user asked for all changes).
4. Write the message:
   - subject: imperative mood, under 72 characters, scoped when useful (`fix(parser): reject empty input`),
   - body: explain why the change is needed, what behaviour changed, and any migration or breaking-change notes.
5. Commit and verify with `git_log` / `git_status` that the tree is clean or contains only intended leftovers.

## Rules

- Never force push, never amend pushed commits, never rewrite history unless explicitly asked.
- Do not commit unless the user asked; preparing a commit message is fine without committing.
- Mention breaking changes in the body.
- Keep one logical change per commit when splitting is easy.

## Output

Report the commit hash and subject, the files included, and any files intentionally left unstaged.
