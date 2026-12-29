---
name: debug
description: Find the root cause of a bug or failing test with evidence instead of guesses.
---

# Debug

Use when a test fails, a build breaks, or behaviour contradicts expectations.

## Steps

1. Reproduce the failure with the smallest command that shows it. Save the exact error output.
2. Read the failing code and its callers before changing anything.
3. Form one hypothesis about the root cause and state the evidence for it.
4. Instrument or bisect to confirm the hypothesis. Do not apply speculative fixes.
5. Fix the cause, not the symptom, then rerun the reproduction and the surrounding test suite.
6. Add a regression test that fails without the fix and passes with it.

## Rules

- Never delete or weaken a test to make it pass.
- Check recent changes (`git diff`, `git log -n 5`) when the failure is new.
- If three attempts fail, stop and report what you ruled out instead of looping.
- Include the failing input and the error text in your final report.
