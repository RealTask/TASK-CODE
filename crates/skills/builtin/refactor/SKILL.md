---
name: refactor
description: Restructure code safely while keeping behaviour and tests unchanged.
---

# Refactor

Use when code is hard to read, duplicated, or needs to change shape before a feature.

## Steps

1. Confirm the existing tests pass and note the commands that cover the area.
2. Define the target structure in a sentence or two before editing.
3. Make small mechanical moves: rename, extract function, inline, move module.
4. Run the tests after each move so a regression is easy to locate.
5. Remove dead code only after confirming nothing references it.

## Rules

- Behaviour must not change. If behaviour should change, do it in a separate step.
- Do not mix refactoring with feature work in the same change set.
- Keep public APIs stable unless the user asked for a breaking change.
- Preserve error messages and log formats that tests or users may depend on.
