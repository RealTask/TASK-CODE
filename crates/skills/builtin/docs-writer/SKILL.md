---
name: docs-writer
description: Write and update README files, usage guides and code documentation.
---

# Docs Writer

Use when asked to document a feature, update a README, or explain how something works.

## Workflow

1. **Identify the reader and the task** they need to accomplish. Lead with install, configure, run, then reference details.
2. **Verify every command and code sample** by reading the source or running it. Check flags, defaults and output against the current code.
3. **Find the right home**: update existing docs instead of duplicating them; keep one source of truth.
4. **Structure**:
   - short description of what it does and why,
   - prerequisites and installation,
   - minimal working example,
   - configuration options with defaults and env vars,
   - common workflows,
   - troubleshooting and failure modes.
5. **Edit for clarity**: short sentences, active voice, consistent terminology, no marketing filler.
6. **Check formatting**: working relative links, valid code fences with language tags, consistent heading levels.

## Rules

- Every command must be copy-pasteable and accurate for the current version.
- Prefer concrete examples over abstract descriptions.
- Document defaults, required environment variables and failure modes.
- Do not document features that do not exist, and remove stale claims you notice in touched sections.
- Keep code comments focused on why, not what; document public APIs at their definition.

## Output

List the files changed and any claims you could not verify.
