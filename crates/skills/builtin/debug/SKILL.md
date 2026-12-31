---
name: debug
description: Find the root cause of a bug or failing test with evidence instead of guesses.
---

# Debug

Use when a test fails, a build breaks, a command errors, or behaviour contradicts expectations. Do not use it to guess-patch symptoms.

## Workflow

1. **Reproduce** the failure with the smallest command that shows it. Capture the exact error text, exit code and failing input.
2. **Read before changing**: open the failing code, its callers and its tests. Check recent changes (`git log`, `git diff`) when the failure is new.
3. **Narrow the search**: use `grep`/`find_symbol` to locate the code path, and add temporary logging or assertions if needed. Remove instrumentation before finishing.
4. **Form one hypothesis** about the root cause and state the evidence for it. A hypothesis is specific enough to be wrong.
5. **Test the hypothesis** with the smallest experiment: a targeted test, a focused command, or a one-line change. Change one variable at a time.
6. **Fix the cause**, not the symptom. Prefer fixing the invariant or boundary check over special-casing the failing input.
7. **Verify**: rerun the reproduction, the surrounding test suite, and any lint/type checks. Confirm the failure is gone for the right reason.
8. **Add a regression test** that fails without the fix and passes with it.

## Rules

- Never delete, ignore, skip or weaken a test to make it pass.
- Do not apply speculative fixes in the hope that something sticks.
- If three attempts fail, stop, report what you ruled out and the exact errors, and propose the next experiment.
- If the bug is flaky, report the reproduction rate and gather at least two traces before concluding.

## Output

State the root cause, the evidence that confirmed it, the fix, and the verification commands with results. Include the failing input and error text when relevant.
