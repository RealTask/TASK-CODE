---
name: refactor
description: Restructure code safely while keeping behaviour and tests unchanged.
---

# Refactor

Use when code is hard to read, duplicated, or needs to change shape before a feature. Do not use it as cover for behaviour changes.

## Workflow

1. **Establish a safety net**: confirm existing tests pass and note the commands covering the area. If coverage is missing for the part you will move, add a characterization test first.
2. **Define the target** in a sentence or two: what structure you want and why it is better.
3. **Choose the smallest sequence of mechanical moves**: rename, extract function, inline, move module, introduce a parameter object.
4. **Move in small steps**, running the relevant tests after each step so a regression is easy to locate.
5. **Update all callers and re-exports** in the same change; keep the build green at every commit-sized step.
6. **Remove dead code** only after confirming nothing references it (search the whole workspace, including tests, docs and feature flags).
7. **Review the diff**: confirm no behaviour changed, no unrelated formatting churn, and no public API break without a deliberate decision.

## Rules

- Behaviour must not change. If behaviour should change, do that in a separate step or task.
- Do not mix refactoring with feature work in the same change set.
- Preserve error messages and log semantics unless the task explicitly changes them.
- Prefer deleting duplication over adding abstraction layers; avoid speculative generic frameworks.

## Output

Describe the structural change, the behaviour-preservation evidence (tests/commands), and any follow-up work intentionally left out.
