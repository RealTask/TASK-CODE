---
name: test-writer
description: Write focused, meaningful tests that catch regressions and document behaviour.
---

# Test Writer

Use when adding tests for new behaviour, covering a bug fix, or improving an under-tested area.

## Workflow

1. **Understand the behaviour** from the implementation and the public contract. Identify inputs, outputs, side effects and error cases.
2. **Find the existing test style**: test location, framework, helpers, fixtures and naming conventions. Match them instead of introducing a new pattern.
3. **List the cases** before writing code:
   - happy path with realistic data,
   - boundary values (empty, zero, maximum, Unicode, long input),
   - error paths and invalid input,
   - state transitions and ordering where relevant,
   - regression case for the reported bug.
4. **Write one assertion focus per test** and name tests by behaviour, e.g. `returns_not_found_for_unknown_id`.
5. **Keep tests deterministic**: no real network, no clock dependence, no shared mutable state, no reliance on test execution order.
6. **Run the tests**: confirm they pass, then temporarily break the implementation (or reason precisely) to confirm the test fails for the right reason.
7. **Remove fluff**: no assertions on log text or internal details unless that is the contract.

## Rules

- Never weaken an existing test to accommodate a bug; fix the code or explain why the old expectation was wrong.
- Prefer testing public behaviour over private helpers.
- Avoid snapshot tests for large outputs unless the project already uses them.
- Keep test setup small and readable; extract a helper only when it removes real duplication.

## Output

Summarise the cases added and the exact command used to run them, including pass/fail counts.
