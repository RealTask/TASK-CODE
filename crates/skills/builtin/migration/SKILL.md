---
name: migration
description: Plan and execute schema, API, dependency or framework migrations safely and incrementally.
---

# Migration

Use when upgrading a dependency, changing a data schema, moving an API, or replacing a subsystem.

## Workflow

1. **Inventory the surface**: find every usage of the thing being migrated (`grep`, `find_symbol`). List call sites, tests, configs, docs and scripts.
2. **Check the target version/format**: read changelogs and migration guides; note breaking changes and deprecations that affect this codebase.
3. **Choose a strategy**: expand-and-contract for data/API changes (add new, dual-write/dual-read, migrate, remove old), or a mechanical dependency upgrade in one change if small.
4. **Sequence the work** into reversible steps that keep the build and tests green. Add compatibility shims only where needed and mark them for removal.
5. **Handle data carefully**: back up or checkpoint, write a forward migration and a rollback path, and test on representative data. Never run destructive migrations without explicit confirmation.
6. **Update tests and docs** in the same change as the behaviour change.
7. **Verify** with the full build, test and lint suite, and search for leftover references to the old form.

## Rules

- Prefer incremental, reviewable steps over a big-bang rewrite.
- Keep old and new formats working during the transition when consumers cannot update atomically.
- Record follow-up cleanup items instead of leaving dead compatibility code indefinitely.
- Do not delete old data or columns until the new path is verified in production-equivalent conditions.

## Output

Report the migration steps taken, compatibility guarantees, rollback approach and verification results.
