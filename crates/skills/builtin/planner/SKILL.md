---
name: planner
description: Break a large or vague request into an ordered, verifiable plan before editing code.
---

# Planner

Use when a task touches several files, has unclear requirements, spans multiple components, or needs a migration or risky change. Skip the full ceremony for one-line fixes.

## Workflow

1. **Restate the goal** in one sentence and list concrete acceptance criteria the user can verify. If a requirement is ambiguous and cannot be resolved from the code, ask one focused question instead of guessing.
2. **Map the territory**: entry points, data model, public interfaces, config, tests and build scripts. Read the relevant files before assuming how they work.
3. **Identify constraints**: compatibility requirements, existing conventions, performance or security limits, and anything the user said not to change.
4. **Split into steps** that each leave the repository in a working state. Order by dependency and risk: shared foundations first, callers next, cleanup last.
5. **Name the proof** for each step: the file(s) touched and the command or test that demonstrates it works.
6. **Record the plan** with `todo_write`, marking the first item `in_progress`. Keep exactly one item in progress and update statuses as you complete work.
7. **Execute and re-plan** when new facts appear; keep the todo list in sync with reality instead of pretending the original plan still holds.

## Plan quality checklist

- Every step has an observable outcome, not just an activity ("add endpoint returning 404 for unknown id", not "work on handler").
- Risky or irreversible steps (schema migrations, file deletions, dependency upgrades, public API changes) are called out with a rollback or verification approach.
- The plan covers tests and documentation updates, not only production code.
- The plan is the smallest one that satisfies the request; no speculative abstractions or "while we're here" refactors.

## Output

When the user asked for a plan only, present it as a short numbered list: goal, steps with files and verification, then risks/open questions. Do not edit code until the user confirms.
