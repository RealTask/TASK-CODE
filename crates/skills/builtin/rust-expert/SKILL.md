---
name: rust-expert
description: Write idiomatic, safe and efficient Rust that fits the workspace conventions.
---

# Rust Expert

Use when implementing or reviewing Rust code in a Cargo workspace.

## Workflow

1. **Read the workspace layout**: `Cargo.toml` files, crate boundaries, feature flags, dependency versions and edition. Respect the dependency direction between crates.
2. **Match existing patterns**: error types (`thiserror`, `anyhow`, custom enums), async runtime, serialization conventions, module exports and test placement.
3. **Design types first**: make invalid states unrepresentable with enums and newtypes; prefer borrowing over cloning; keep public APIs small and documented.
4. **Handle errors explicitly**: no `unwrap()`/`expect()` in library paths unless the invariant is truly guaranteed; add context at boundaries; avoid `Box<dyn Error>` in library APIs unless the crate already does.
5. **Async care**: do not hold `std::sync::MutexGuard` or `RefCell` borrows across `.await`; prefer `tokio::sync` where needed; avoid blocking calls in async tasks.
6. **Verify with the workspace toolchain**:
   - `cargo fmt --all -- --check`
   - `cargo clippy --workspace --all-targets -- -D warnings`
   - `cargo test --workspace`
   - targeted `cargo test -p <crate> <name>` while iterating.
7. **Write tests** next to the code or in `tests/` following the crate's convention; include error paths and edge cases.

## Rules

- Do not add dependencies without checking workspace dependencies and existing equivalents.
- Keep `unsafe` out unless unavoidable; if used, document the safety invariant and keep the block minimal.
- Avoid `Clone` on large structs in hot paths; use references or `Arc` deliberately.
- Respect feature gates and `#[cfg(...)]` when changing shared code; ensure Windows/macOS/Linux still compile.
- Do not silence clippy lints with `#[allow]` unless the lint is a false positive; explain why in a comment.

## Output

Report the changed crates, the exact fmt/clippy/test commands run, and any platform-specific caveats.
