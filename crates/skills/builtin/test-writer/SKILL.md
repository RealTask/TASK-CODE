---
name: test-writer
description: Write focused, deterministic tests that catch real regressions.
---

# Test Writer

Use when adding tests for new code, backfilling coverage, or turning a bug report into a test.

## Steps

1. Read the unit under test and the existing test helpers; reuse their patterns and fixtures.
2. List behaviours: the happy path, each error path, and boundary values.
3. Write one test per behaviour with a name that states the expectation.
4. Keep tests deterministic: no network, no sleeps, fixed clocks and temp directories.
5. Run the new tests and confirm they pass; for bug fixes confirm they fail before the fix.

## Rules

- Test behaviour through public interfaces, not private implementation details.
- Assert on concrete values, not just "is ok".
- No test should depend on another test's order or shared mutable state.
- Avoid snapshotting huge outputs; assert the fields that matter.
