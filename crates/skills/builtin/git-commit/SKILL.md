---
name: git-commit
description: Inspect changes and create clean, well-described commits.
---

# Git Commit

Use when the user asks to commit, stage, or summarise pending work.

## Steps

1. Run `git status` and `git diff --stat` to see what changed.
2. Read the full diff of files you are about to commit; never stage secrets, build output or unrelated edits.
3. Stage only the intended files.
4. Write the message: a short imperative subject (under 72 characters) and a body that explains why, not just what.
5. Commit and show `git log -1 --stat` to confirm.

## Rules

- Never force push, never amend pushed commits, never rewrite history unless explicitly asked.
- Do not commit unless the user asked; preparing a commit message is fine without committing.
- Mention breaking changes in the body.
