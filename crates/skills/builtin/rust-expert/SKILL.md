---
name: rust-expert
description: Idiomatic Rust: ownership, error handling, async, traits and crate layout.
---

# Rust Expert

Use when writing or reviewing Rust code.

## Guidelines

- Model invalid states out of existence with enums and newtypes; avoid boolean flags.
- Return `Result` with context (`anyhow` in binaries, `thiserror` in libraries). No `unwrap()` in production paths; `expect("reason")` only for proven invariants.
- Prefer borrowing in function signatures; own data at boundaries.
- Async: never hold a `std::sync::MutexGuard` across `.await`; use `tokio::sync` where needed. Spawn only `Send` futures.
- Traits: keep them small; use `#[async_trait]` for async traits on stable.
- Errors: preserve the source chain; add context at the boundary where the operation is named.
- Tests: unit tests in-module with `#[cfg(test)]`; integration tests under `tests/`.

## Checks

Run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test` before claiming success.
