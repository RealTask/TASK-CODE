# Changelog

All notable changes to TASK CODE are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.4.0] - 2026-12-31

### Added

- Claude Code-style file tool cards: `Write(path)` / `Update(path)` with an
  animated line-by-line diff reveal, progress bar while writing, `+N -M`
  stats, colored diff lines with line numbers, and a full diff in the tool
  inspector.
- Approval prompts for `write_file` / `edit_file` / `multi_edit` now show a
  colored diff preview instead of raw JSON.
- Animated thinking glyph (`· ✢ ✱ ✶ ✻ ✽`) with streamed character count and
  elapsed time in the busy line.
- `!command` composer mode to run a shell command directly through the
  sandbox without a model turn.
- `/export [path]` to export the conversation to a Markdown file.
- Four new built-in skills: `api-design`, `performance`, `migration` and
  `release`; all 14 built-in skills were rewritten as structured playbooks
  with when-to-use guidance, workflow steps, rules and expected output.
- `/skill new <name>` in the TUI creates a project skill skeleton.
- `grep` accepts `context` (0-5 lines around each match) and returns results
  in deterministic file order.
- Tool errors now suggest close tool names for typos, `edit_file` reports the
  closest matching line when `old_string` is not found and lists match lines
  when it is ambiguous, and `read_file` gives an actionable missing-file error.
- `run_tests` and `diagnostics` auto-detect pnpm/yarn/bun, uv/Poetry, Go and
  Ruby projects in addition to Cargo/npm/pytest/make.

### Changed

- Rewrote the system prompt with new Communication, Editing rules and
  Context & efficiency sections, a per-tool usage playbook, expanded stack
  detection and clearer profile directives; subagent prompt rewritten with a
  research method and report format.
- Every built-in tool description now documents when to use it, constraints
  and alternatives; `todo_write` rejects empty items and more than one
  `in_progress` task; skill registry tags user/project overrides in the prompt
  and renders source/path in loaded skill text.
- Replaced emoji-presentation glyphs (`⚠`, `✳`, `⏺`) with plain text symbols
  in the TUI and screenshots.
- Workspace version bumped to 0.4.0.

## [0.3.0] - 2026-12-30

### Added

- Full cross-platform release matrix: 8 build targets covering Linux
  x86_64/arm64 (glibc and static musl), macOS Intel/Apple Silicon and Windows
  x64/arm64, with `workflow_dispatch` support.
- Native installers: universal macOS `.pkg` (via `lipo`), per-user Windows
  `.msi` (WiX), and Linux `.deb` and `.rpm` packages.
- Generated package-manager manifests for Homebrew, Scoop and Winget, plus
  `SHA256SUMS`, Sigstore build provenance attestations and
  `scripts/verify-release.sh`.
- `--musl` / `TASKCODE_MUSL=1` option in `install.sh` for older Linux glibc.
- Built-in sandbox for shell commands (on by default): Landlock on Linux,
  Seatbelt on macOS, and policy enforcement elsewhere; credential-scrubbed
  child environments, destructive-command guard, and optional network denial
  (`[safety.sandbox]` / `--sandbox` / `--no-sandbox`).
- Layered, profile-driven system prompts (`standard`, `architect`, `fast`,
  `secure`) with stack detection, verification hints, sandbox awareness and
  prompt-injection boundary (`--prompt-profile` / `TASKCODE_PROMPT_PROFILE`).
- Provider Manager: `/provider` in the TUI opens a full-screen manager to
  list built-in presets and saved custom profiles, switch provider/model,
  add any OpenAI-compatible endpoint, test connectivity (model discovery) and
  save keys securely; also available as `taskcode provider list|use|add|test`.
- Saved `[providers.<name>]` profiles in `config.toml` with per-profile base
  URL, model, key env, context window and costs; the TUI now starts with a
  placeholder provider when nothing is configured so `/provider` can be used
  on first run.

### Changed

- Workspace version bumped to 0.3.0.

### Changed

- Production-grade TUI overhaul: semantic colour palettes with five themes
  (`dark`, `light`, `warm`, `neon`, `mono`), Markdown transcript rendering with
  syntax/diff tinting, structured tool cards with timing and expandable output,
  contextual status bar, scrollbar, dynamic multiline composer and key hints.
- Inline `/` command and `@` file completion, filterable command palette
  (`Ctrl+P`), keybindings overlay (`?`), todos sidebar (`Ctrl+B`), mouse wheel
  scrolling, and full word/line editing shortcuts.

## [0.2.0] - 2026-01-01

### Added

- Install scripts: `install.sh` (Linux/macOS), `install.ps1` and `install.cmd`
  (Windows), plus `uninstall.sh`. They verify SHA-256 checksums, install shell
  completions, update `PATH`, support version pinning, source builds,
  dry-run and uninstall.
- `taskcode completions <shell>` for bash, zsh, fish, PowerShell and Elvish.
- `taskcode update [--check] [--version <v>] [--force]` self-updater with
  SHA-256 verification and atomic binary replacement.
- `taskcode sessions list|show|delete` to inspect and manage saved sessions.
- `taskcode command new|list` and custom slash commands loaded from
  `.taskcode/commands/*.md` and `~/.taskcode/commands/*.md`, with `$ARGUMENTS`
  and `$1`..`$9` expansion.
- `taskcode init` to create a starter `TASKCODE.md`.
- Provider presets with default base URLs and API key variables for Anthropic,
  OpenAI, OpenRouter, DeepSeek, Groq, Gemini, Mistral, xAI, Together,
  Fireworks, Perplexity, Cerebras and Ollama.
- Keyless `web_search` through DuckDuckGo, with Brave and Tavily still
  available under `[web_search]`.
- `/sessions` and `/commands` slash commands.
- Release workflow producing Linux x86_64/arm64, macOS Intel/Apple Silicon and
  Windows x64 archives, `.deb`/`.rpm` packages, `SHA256SUMS` and a generated
  Homebrew formula.
- `Makefile`, `Dockerfile`, `.dockerignore`, `packaging/nfpm.yaml`,
  `packaging/homebrew/taskcode.rb.tmpl`, `scripts/gen-homebrew-formula.sh` and
  `docs/INSTALL.md`.
- Committed `Cargo.lock` and `--locked` builds in CI and release workflows.
- ShellCheck and installer smoke tests in CI.

### Fixed

- The TUI no longer stays in the busy state after slash commands that return a
  message without running a model turn.
- `openrouter`, `deepseek` and `groq` now use their real base URLs and API key
  environment variables instead of falling back to the OpenAI defaults.

### Changed

- Workspace version bumped to 0.2.0.
- README rewritten with install, provider, custom command, completion and
  self-update documentation.

## [0.1.0] - 2025-12-30

### Added

- Initial release: agent loop, streaming providers (Anthropic, OpenAI-compatible,
  Ollama, mock), permission modes, checkpoints, redaction, built-in tools, TUI
  with animations and themes, skills, subagents, MCP client, hooks, sessions,
  context compaction, loop commands and headless JSON mode.
