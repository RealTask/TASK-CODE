---
name: performance
description: Find and fix real performance problems with measurements instead of guesses.
---

# Performance

Use when something is slow, uses too much memory, or the user asks for optimisation.

## Workflow

1. **Define the metric**: latency, throughput, allocations, memory footprint or binary size. State the target or baseline.
2. **Measure first**: reproduce with a benchmark, profiler or timing harness. Record the baseline before changing code. Never optimise from intuition alone.
3. **Find the bottleneck** with data: flame graph, `perf`, `cargo bench`, `hyperfine`, browser profiler or targeted timing logs. Separate CPU, I/O, allocation and lock contention.
4. **Fix the dominant cost** with the smallest change: avoid repeated work, reduce allocations/clones, batch I/O, add caching only with a clear invalidation strategy, choose better algorithms/data structures.
5. **Measure again** with the same setup and report before/after numbers, including variance.
6. **Guard against regressions**: add a benchmark or a test that asserts the important invariant (for example bounded output or linear scaling).

## Rules

- Do not trade correctness, readability or safety for speculative speed.
- Optimise hot paths only; leave cold code clear.
- Watch for O(n^2) loops, repeated parsing, blocking calls in async code, unbounded buffers and unnecessary serialization.
- Document non-obvious optimisations with a comment explaining why.

## Output

Report the baseline, the bottleneck found, the change, and the after measurement with the exact benchmark commands.
