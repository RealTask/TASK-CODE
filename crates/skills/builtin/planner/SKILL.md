---
name: planner
description: Break a large or vague request into an ordered, verifiable plan before editing code.
---

# Planner

Use when a task touches more than one file, has unclear requirements, or needs a migration.

## Steps

1. Restate the goal in one sentence and list the acceptance criteria the user can check.
2. Map the codebase areas involved: entry points, data model, tests, config. Read before assuming.
3. Split the work into small steps that each leave the repository compiling.
4. For each step name the files to touch and the command that proves it works.
5. Record the steps with `todo_write`, then execute them in order, updating status as you go.

## Rules

- Prefer the smallest plan that satisfies the request; do not add speculative abstractions.
- Identify risky or irreversible steps (migrations, deletions, dependency upgrades) and call them out.
- If a requirement is ambiguous and cannot be resolved from the code, ask one focused question instead of guessing.
- Re-plan when a step reveals new facts; keep the todo list in sync with reality.
