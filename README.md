# TASK CODE

[![CI](https://github.com/RealTask/Task-Code/actions/workflows/ci.yml/badge.svg)](https://github.com/RealTask/Task-Code/actions/workflows/ci.yml)
[![Release](https://github.com/RealTask/Task-Code/actions/workflows/release.yml/badge.svg)](https://github.com/RealTask/Task-Code/actions/workflows/release.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Rust 1.80+](https://img.shields.io/badge/rust-1.80%2B-orange.svg)](https://www.rust-lang.org)

**TASK CODE** is a fast, single-binary coding agent for the terminal, written in Rust. It reads a codebase, plans, edits files, runs commands, verifies its own work and repeats until the task is done.

- Binary: `taskcode` · Linux, macOS and Windows
- One binary, no runtime dependencies · cold start well under 100 ms
- Streaming Markdown chat, animated boot logo and mascot, diff/approval prompts
- Claude Code-style tool cards: animated file creation/update diffs, thinking glyph, diff preview in approval prompts
- Permission modes, checkpoints with `/undo`, secret redaction, destructive-command guard
- Skills, custom slash commands, subagents, MCP client, hooks, sessions, context compaction, loop commands
- Any OpenAI-compatible provider, plus Anthropic and Ollama, with built-in presets
- Headless mode with JSON events for scripting and CI
- Installer scripts with checksum verification, shell completions and self-update

## Preview

![TASK CODE interactive terminal UI](docs/screenshots/conversation.svg)

| Welcome | Approval |
| --- | --- |
| ![Welcome screen](docs/screenshots/welcome.svg) | ![Approval prompt](docs/screenshots/approval.svg) |

| Help | Neon theme |
| --- | --- |
| ![Help overlay](docs/screenshots/help.svg) | ![Neon theme](docs/screenshots/neon.svg) |

| Provider Manager | Add OpenAI-compatible provider |
| --- | --- |
| ![Provider Manager](docs/screenshots/provider.svg) | ![Add provider form](docs/screenshots/provider-form.svg) |

| File creation animation | |
| --- | --- |
| ![Animated file write card](docs/screenshots/file-animation.svg) | |

---

## Install

### One-line install (Linux and macOS)

```bash
curl -fsSL https://raw.githubusercontent.com/RealTask/Task-Code/main/install.sh | sh
```

### Windows (PowerShell)

```powershell
irm https://raw.githubusercontent.com/RealTask/Task-Code/main/install.ps1 | iex
```

### From source

```bash
git clone https://github.com/RealTask/Task-Code.git
cd Task-Code
cargo build --release --locked
# binary at target/release/taskcode (taskcode.exe on Windows)
```

Copy `target/release/taskcode` somewhere on your `PATH`, or:

```bash
cargo install --path crates/cli --locked
```

Requirements: Rust 1.80+ (stable), a C linker, and `git` for the git tools.

### Docker

```bash
docker build -t taskcode .
docker run --rm -it -e ANTHROPIC_API_KEY -v "$PWD:/workspace" taskcode doctor
```

Install scripts verify SHA-256 checksums, add `~/.local/bin` to your `PATH`, and
install shell completions. On older Linux distributions, pass `--musl` to
`install.sh` to use the static musl build. Native installers (`.pkg` for macOS,
`.msi` for Windows) and `.deb`/`.rpm` packages are attached to each
release. See [`docs/INSTALL.md`](docs/INSTALL.md) for all options, package
managers, manual installs, uninstall and troubleshooting.

### Quick start

```bash
export ANTHROPIC_API_KEY=sk-ant-...        # or OPENAI_API_KEY, GEMINI_API_KEY, or Ollama
taskcode                                    # interactive UI
taskcode "add a login page"                 # open the UI with an initial prompt
taskcode -p "run tests and fix" --mode auto-edit
taskcode --resume
taskcode --no-anim
taskcode doctor                             # check the setup
taskcode update --check                     # check for a newer release
```

---

## Configuration

Config is merged in this order (later wins):

1. Built-in defaults
2. `~/.taskcode/config.toml` (user)
3. `.taskcode/config.toml` in the project
4. Environment overrides: `TASKCODE_PROVIDER`, `TASKCODE_MODEL`, `TASKCODE_BASE_URL`, `TASKCODE_MODE`, `TASKCODE_THEME`, `TASKCODE_MAX_TURNS`, `TASKCODE_NO_ANIM`, `NO_COLOR`

See [`config.example.toml`](config.example.toml) for every option.

```toml
[provider]
kind = "anthropic"            # see the provider table below
model = "taskcode-default"   # neutral alias; resolves to the provider's default model
# base_url = "https://api.openai.com/v1"
# api_key_env = "ANTHROPIC_API_KEY"
max_tokens = 8192
context_tokens = 200000
input_cost_per_mtok = 3.0
output_cost_per_mtok = 15.0

[safety]
mode = "ask"                  # plan | ask | auto-edit | full-auto

[ui]
theme = "dark"                # dark | light | warm | neon | mono
anim = true
mouse = true                  # mouse wheel scroll in the TUI
hints = true                  # show the keybinding hint bar
```

### Providers

`kind` selects a preset with a default base URL and API key environment
variable. Set `base_url` or `api_key_env` to override either one. Any
OpenAI-compatible endpoint also works with `kind = "openai-compatible"` and a
custom `base_url`.

| `kind` | Default base URL | API key env |
| --- | --- | --- |
| `anthropic` | `https://api.anthropic.com` | `ANTHROPIC_API_KEY` |
| `openai` | `https://api.openai.com/v1` | `OPENAI_API_KEY` |
| `openrouter` | `https://openrouter.ai/api/v1` | `OPENROUTER_API_KEY` |
| `deepseek` | `https://api.deepseek.com/v1` | `DEEPSEEK_API_KEY` |
| `groq` | `https://api.groq.com/openai/v1` | `GROQ_API_KEY` |
| `gemini` | `https://generativelanguage.googleapis.com/v1beta/openai` | `GEMINI_API_KEY` |
| `mistral` | `https://api.mistral.ai/v1` | `MISTRAL_API_KEY` |
| `xai` | `https://api.x.ai/v1` | `XAI_API_KEY` |
| `together` | `https://api.together.xyz/v1` | `TOGETHER_API_KEY` |
| `fireworks` | `https://api.fireworks.ai/inference/v1` | `FIREWORKS_API_KEY` |
| `perplexity` | `https://api.perplexity.ai` | `PERPLEXITY_API_KEY` |
| `cerebras` | `https://api.cerebras.ai/v1` | `CEREBRAS_API_KEY` |
| `ollama` | `http://localhost:11434/v1` | not required |
| `mock` | — (scripted, for tests) | not required |

Anthropic uses SSE streaming and prompt caching on the system prompt. OpenAI
and OpenAI-compatible providers stream chat completions with tool calls.
Ollama uses its OpenAI-compatible endpoint.

#### Provider Manager (in-TUI)

Run `/provider` in the TUI to open the provider manager. It lists every
built-in preset and saved custom profile with key status, and lets you:

- switch the active provider or model (`Enter` on a row),
- add any OpenAI-compatible endpoint (`a`): name, base URL, model, API key,
  API key env var, context window and optional costs,
- test connectivity (`t` in the list, `Ctrl+T` in the form) — the probe lists
  models from `GET /v1/models` and reports the result inline,
- save and activate immediately (`Ctrl+S`); the profile is written to
  `~/.taskcode/config.toml` under `[providers.<name>]` and the key (if typed)
  to `~/.taskcode/credentials.toml`.

If no provider is configured yet, the TUI still opens with a placeholder
provider and tells you to run `/provider`, so you can configure everything
without editing files.

The same manager is available from the shell:

```bash
taskcode provider list
taskcode provider add local-vllm --base-url http://localhost:8000/v1 \
  --model qwen2.5-coder --api-key sk-local
taskcode provider use openai --model gpt-4o-mini
taskcode provider test --kind local-vllm
```

In-TUI slash forms: `/provider`, `/provider use <name> [model]`,
`/provider add <name> <base-url> <model> [api-key]`, `/provider test [name]`.

Saved profiles live in the same `config.toml`:

```toml
[provider]
kind = "local-vllm"
model = "qwen2.5-coder"

[providers.local-vllm]
kind = "local-vllm"                     # also sets the profile name
base_url = "http://localhost:8000/v1"
model = "qwen2.5-coder"
api_key_env = "LOCAL_VLLM_KEY"
context_tokens = 32768
input_cost_per_mtok = 0.0
output_cost_per_mtok = 0.0
```

API keys are read from the environment variable named by `api_key_env` first,
then from `~/.taskcode/credentials.toml` (mode `0600`). Save a key there with
your own editor, or let `/provider` / `taskcode provider add --api-key` write
it for you:

```toml
# ~/.taskcode/credentials.toml
[api_keys]
anthropic = "sk-ant-..."
openai = "sk-..."
deepseek = "sk-..."
```

Secrets are redacted from tool output, logs and error messages (`sk-...`,
`ghp_...`, `AKIA...`, Bearer tokens, `password = ...`).

---

## Using TASK CODE

### Agent loop

1. Builds the context: system prompt, `TASKCODE.md` project rules, skill list, memory, history.
2. Streams the model response.
3. Validates tool arguments, checks permission, runs read-only tools in parallel and writes one at a time.
4. Feeds results (including errors) back to the model.
5. After edits, runs diagnostics and the test suite automatically; failures are fed back to be fixed.
6. Repeats until the model gives a final answer or a limit is hit.

Limits from `[agent]`: `max_turns`, `max_tokens`, `max_cost_usd`, `max_time_secs`.
Network errors are retried twice with exponential backoff. `Esc` cancels
cleanly at any point. Context is compacted automatically above 80% of
`context_tokens` by summarizing older turns.

### Interactive UI

The terminal UI is built around a fast, low-noise workflow:

- **Markdown transcript** — headings, lists, inline code, links, emphasis and
  fenced code blocks with basic syntax and diff tinting.
- **Structured tool cards** — each tool call shows its summary, status, elapsed
  time and an inline preview; press `Enter` on an empty input or `Ctrl+O` to
  inspect the full output in a scrollable modal.
- **Inline completion** — `/` suggests built-in and custom commands, `@`
  suggests project files for reference. Use `Tab` or `↑↓` to browse.
- **Command palette** (`Ctrl+P`) — filter and launch any command.
- **Context header** — model, permission mode, context usage bar, session cost,
  branch and turn progress, with a toggleable todos sidebar (`Ctrl+B`).
- **Five themes** — `dark`, `light`, `warm`, `neon`, `mono`.
- **Mouse wheel scrolling** and a scrollbar with a "lines below" indicator.

### Keyboard

| Key | Action |
| --- | --- |
| `Enter` | send, or inspect last tool output when input is empty |
| `Shift+Enter` / `Alt+Enter` / `Ctrl+J` | newline |
| `Tab` / `↑↓` | accept or browse inline completion |
| `Esc` | cancel the running turn, dismiss overlay, or clear input |
| `PgUp` / `PgDn` / mouse wheel | scroll the chat |
| `Up` / `Down` | input history (empty input) or multiline cursor movement |
| `Ctrl+W` / `Ctrl+U` / `Ctrl+K` | delete word / to line start / to line end |
| `Alt+←` / `Alt+→` | move by word |
| `Ctrl+P` | command palette |
| `Ctrl+B` | toggle todos sidebar |
| `Ctrl+G` | toggle header metrics |
| `Ctrl+O` | inspect last tool output |
| `Ctrl+L` | clear conversation |
| `Ctrl+S` | list saved sessions |
| `Ctrl+T` | cycle theme |
| `?` | keybindings help |
| `Ctrl+C` / `Ctrl+D` (empty input) | quit |

### Slash commands

| Command | Description |
| --- | --- |
| `/help` | command list |
| `/model [name]` | show or switch model |
| `/provider` | provider manager: list, switch, add OpenAI-compatible, test |
| `/mode [plan\|ask\|auto-edit\|full-auto]` | show or set mode |
| `/plan` | read-only plan mode |
| `/clear` | clear the conversation |
| `/compact` | summarize older context now |
| `/resume [id]` | resume the latest or a given session |
| `/sessions` | list saved sessions in this project |
| `/undo` | restore files from the last edit checkpoint |
| `/diff` | git diff of the working tree |
| `/cost` | turns, tokens, cost, context usage |
| `/export [path]` | export the conversation to a Markdown file |
| `/init` | create `TASKCODE.md` |
| `/skills`, `/skill <name>` | list skills / load one |
| `/commands` | list custom commands from `.taskcode/commands` |
| `/<command> [args]` | run a custom command |
| `/mcp` | MCP servers and tools |
| `/theme [dark\|light\|warm\|neon\|mono]` | show or switch theme |
| `/todos` | toggle the todos sidebar |
| `/loop <interval> <prompt>` | repeat a prompt on a timer (`30s`, `5m`, `1h`) |
| `/goal <prompt> --check "<cmd>"` | work until the check exits 0 |
| `/fix` | run tests, fix failures, repeat until green |
| `/review-loop` | subagent reviews changes, main agent fixes, max 3 rounds |
| `/exit` | quit |

Every loop shows round number and cost, has a hard round cap (`[agent] loop_max_rounds`), stops on `Esc`, and is instructed never to delete or weaken tests to pass.

Composer shortcuts: start a line with `!` to run a shell command directly
(through the sandbox, without a model turn), type `@` to reference project
files, and `/` for commands. File tools render as Claude Code-style cards:
`Write(path)` / `Update(path)` with an animated line-by-line diff preview,
`+N -M` stats, and a full diff in the `Enter` / `Ctrl+O` inspector.

### CLI

```text
taskcode [OPTIONS] [PROMPT] [COMMAND]

Options:
  -p, --print              headless: stream answer to stdout and exit
      --json               newline-delimited JSON events (implies headless)
      --resume [<ID>]      resume the latest or a specific session
      --mode <MODE>        plan | ask | auto-edit | full-auto
      --sandbox            enable the built-in sandbox (default on)
      --no-sandbox         disable the built-in sandbox
      --prompt-profile <P> standard | architect | fast | secure
      --model <NAME>       override model
      --provider <KIND>    anthropic | openai | openrouter | deepseek | gemini | ...
      --theme <NAME>       dark | light | warm | neon | mono
      --no-anim            disable boot animation and animated widgets
  -y, --yes                approve tool calls without prompting (headless)
      --max-turns <N>      override [agent] max_turns

Commands:
  doctor                   check config, API key, skills, MCP, sandbox, tests
  config                   show config paths and effective provider
  init                     create a starter TASKCODE.md
  skill new <name>         create .taskcode/skills/<name>/SKILL.md
  skill list               list built-in, user and project skills
  command new <name>       create .taskcode/commands/<name>.md
  command list             list custom commands
  sessions list [--json]   list saved sessions
  sessions show <id>       show a session transcript
  sessions delete <id>     delete a saved session
  completions <shell>      print bash/zsh/fish/powershell/elvish completions
  provider list            list built-in presets and saved custom providers
  provider use <name>      activate a provider (--model, --base-url, --api-key)
  provider add <name>      add an OpenAI-compatible provider (--base-url ...)
  provider test [--kind]   probe connectivity and list available models
  update [--check]         check for or install a newer release
```

Headless mode is used automatically when `-p`/`--json` is given or stdout is not a terminal:

```bash
taskcode -p "fix the failing test" --json | jq .
echo "explain src/main.rs" | taskcode -p --yes
```

In headless mode tool calls that need approval are denied unless `--yes` is passed. Destructive commands are still flagged in the approval reason.

### Custom commands

Put Markdown files in `.taskcode/commands/` (project) or
`~/.taskcode/commands/` (user). Front matter sets the description and argument
hint; the body is the prompt. `$ARGUMENTS` expands to all arguments and
`$1`..`$9` expand to individual arguments.

```markdown
---
description: Review the current diff for real bugs
argument-hint: [focus]
---

Review my current changes, focusing on $ARGUMENTS. Report concrete bugs with
file and line. Do not rewrite unrelated code.
```

Then run `/review security` in the TUI. Create a starter file with
`taskcode command new review` and list them with `taskcode command list`.

### Shell completions

```bash
taskcode completions bash > ~/.local/share/bash-completion/completions/taskcode
taskcode completions zsh > ~/.zsh/completions/_taskcode
taskcode completions fish > ~/.config/fish/completions/taskcode.fish
```

The install scripts set these up automatically.

### Self-update

```bash
taskcode update --check
taskcode update
taskcode update --version 0.2.0
```

The updater downloads the release archive for your platform, verifies it
against the release `SHA256SUMS`, and replaces the running binary.

---

## Built-in tools

| Group | Tools |
| --- | --- |
| Files | `read_file`, `write_file`, `edit_file`, `multi_edit`, `apply_patch`, `list_dir` |
| Search | `glob`, `grep`, `find_symbol` |
| Shell | `bash`, `bg_start`, `bg_output`, `bg_kill` |
| Git | `git_status`, `git_diff`, `git_log`, `git_commit` |
| Web | `web_fetch`, `web_search` (Brave, Tavily or keyless DuckDuckGo) |
| Agent | `todo_write`, `ask_user`, `spawn_subagent`, `load_skill`, `memory` |
| Quality | `run_tests`, `diagnostics`, `undo` |

Rules enforced by the tools:

- A file must be read before it is edited, and fails if it changed on disk since the read.
- `edit_file` requires a unique match unless `replace_all` is set; `multi_edit` is atomic.
- Long output is capped and says how much was cut; every command has a timeout.
- On Windows shell tools run through PowerShell; elsewhere `bash -lc`.
- A checkpoint is taken before every write/edit/patch so `/undo` restores the previous files.
- `web_search` works without an API key through DuckDuckGo; configure Brave or
  Tavily under `[web_search]` for higher rate limits and better snippets.

---

## Safety

Permission modes:

| Mode | Reads | File edits | Shell / network | Destructive commands |
| --- | --- | --- | --- | --- |
| `plan` | yes | denied | denied | denied |
| `ask` (default) | yes | ask | ask | ask |
| `auto-edit` | yes | allowed in project | ask | ask |
| `full-auto` | yes | allowed | allowed | **always ask** |

- Writes outside the project directory always require approval, in every mode.
- Destructive commands (`rm -rf`, `git push --force`, `git reset --hard`, `mkfs`, `dd`, ...) always require approval, even in `full-auto`.
- Approval prompts show the tool, a summary, the reason and the arguments: `[y] approve`, `[a] always`, `[n] deny`.
- File, web and tool content is treated as data, never as instructions (stated in the system prompt and enforced by the approval gate).
- Secrets are redacted from output.
- **Built-in sandbox (on by default):** every spawned shell command is confined by TASK CODE itself.
  - Linux: **Landlock** restricts writes to the project root, temporary directory, `~/.taskcode` and package-manager build caches; optional TCP network denial (`restrict_network = true`) on kernels supporting Landlock ABI 4+.
  - macOS: a generated **Seatbelt** profile applied via `sandbox-exec` with the same write boundaries.
  - Other platforms: policy sandbox (project-scoped cwd, credential-scrubbed environment, destructive-command guard, timeouts).
  - Destructive commands (`rm -rf /`, `sudo`, `mkfs`, `dd of=/dev/...`, `format`, shutdown) are blocked outright; child processes lose `API_KEY`/`TOKEN`/`SECRET`/`PASSWORD` environment variables.
  - Configure in `[safety.sandbox]` or use `--sandbox` / `--no-sandbox` and `TASKCODE_BUILTIN_SANDBOX=0`. `taskcode doctor` reports the active enforcement kind. External Landlock/Seatbelt wrappers (`TASKCODE_SANDBOX=landlock|seatbelt`) remain recognised.

### Advanced system prompts

The system prompt is layered: identity and operating contract, communication rules, detected stack/package manager and verification hints, a six-step execution protocol, a per-tool usage playbook, editing rules, engineering standards, context efficiency, prompt-injection boundary, failure recovery, live permission mode and sandbox status, plus `TASKCODE.md` rules, skills and project memory.

Choose a profile with `--prompt-profile`, `[agent] prompt_profile`, or `TASKCODE_PROMPT_PROFILE`:

| Profile | Behaviour |
| --- | --- |
| `standard` (default) | Balanced exploration, focused edits, proportional verification |
| `architect` | Design-first: module/data-flow map, contracts, trade-offs, edge cases and migration notes |
| `fast` | Shortest safe path, minimal exploration, terse report |
| `secure` | Threat boundaries, injection and secret hygiene, least privilege, negative-path tests |

---

## Skills

A skill is a folder containing `SKILL.md` with front matter (`name`, `description`) and instructions.

Priority (later overrides earlier by name): built-in → `~/.taskcode/skills/` → `<project>/.taskcode/skills/`.

Only names and descriptions are put in the system prompt (project/user overrides are tagged `[project]` / `[user]`); the full text loads on demand with `load_skill` or `/skill <name>`.

Built-in skills: `planner`, `debug`, `code-review`, `test-writer`, `refactor`, `git-commit`, `docs-writer`, `security-audit`, `rust-expert`, `frontend-design`, `api-design`, `performance`, `migration`, `release`. Each is a structured playbook with when-to-use guidance, workflow steps, rules and expected output.

```bash
taskcode skill new my-flow     # creates .taskcode/skills/my-flow/SKILL.md
```

In the TUI, `/skill new <name>` creates a project skill skeleton and `/skills` lists every skill with its source.

---

## MCP, hooks, subagents, memory

**MCP** — connect external servers over stdio (JSON-RPC 2.0: `initialize`, `tools/list`, `tools/call`). Tools appear as `mcp__<server>__<tool>` and require approval.

```toml
[[mcp_servers]]
name = "filesystem"
command = "npx"
args = ["-y", "@modelcontextprotocol/server-filesystem", "."]
```

**Hooks** — shell commands around tool calls and at the end of a turn. A non-zero exit from `before_tool` blocks the tool.

```toml
[hooks]
before_tool = "echo \"$TASKCODE_TOOL\" >> .taskcode/audit.log"
after_tool = ""
on_finish = ""
```

Environment: `TASKCODE_EVENT`, `TASKCODE_TOOL`, `TASKCODE_ARGS`, `TASKCODE_RESULT`, `TASKCODE_ROOT`.

**Subagents** — `spawn_subagent` runs a separate conversation with its own context and only read-only tools (`read_file`, `list_dir`, `glob`, `grep`, `find_symbol`, `git_status`, `git_diff`, `git_log`), and returns its findings.

**Memory** — the `memory` tool manages `.taskcode/memory.md`, which is injected into the system prompt in later sessions.

**Sessions** — every turn is saved to `.taskcode/sessions/<id>.jsonl` (meta line + one JSON message per line). Resume with `--resume [id]` or `/resume`, and manage them from the CLI with `taskcode sessions list|show|delete`.

---

## Project layout

```text
crates/
  cli/     binary: args, TUI runner, headless mode, doctor, slash commands, sessions, update
  core/    agent loop, loops, subagents, context, sessions, budget, hooks, memory, prompts, config, custom commands, MCP adapters
  llm/     Provider trait, presets, Anthropic, OpenAI-compatible, Ollama, SSE parser, mock provider
  tools/   Tool trait, registry and all built-in tools
  safety/  permission modes, destructive-command detection, redaction, checkpoints, built-in sandbox
  skills/  skill loader/registry and 14 built-in SKILL.md playbooks
  mcp/     stdio MCP client
  tui/     ratatui UI: state, Markdown renderer, key handling, themes, animations
install.sh / install.ps1 / uninstall.sh   platform installers
Makefile, Dockerfile, packaging/          local builds, container, deb/rpm and Homebrew templates
docs/INSTALL.md                           detailed installation guide
```

Dependency rule: `core` uses `llm`, `tools`, `safety`, `skills`, `mcp`; `tui` and `cli` use `core`; `tools` never depends on `core`.

---

## Development

```bash
make check          # cargo fmt --check, clippy -D warnings, tests
make release        # optimized build
make dist           # local release archive + SHA256SUMS
make install        # build and install to ~/.local/bin
```

Raw Cargo commands:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --workspace --release --locked
```

Tests need no API key: the agent loop is tested with a scripted `MockProvider`
(`crates/llm/src/mock.rs`), including tool execution, read-before-edit,
interactive approvals, plan mode, destructive-command denial, outside-path
denial, subagents, `/goal`, compaction, skills, checkpoints, custom commands,
sessions CLI, shell completions and installer smoke tests. CI runs fmt, clippy,
tests and a release build on Linux, macOS and Windows, plus script checks.

Releases are built by `.github/workflows/release.yml` when a `v*` tag is pushed
(or via manual workflow dispatch with a tag). The matrix covers **8 targets**:

| Platform | Targets | Archives | Native installers / packages |
| --- | --- | --- | --- |
| Linux | `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, `x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl` | `.tar.gz` | `.deb`, `.rpm` (glibc) |
| macOS | `x86_64-apple-darwin`, `aarch64-apple-darwin` | `.tar.gz` | universal `.pkg` |
| Windows | `x86_64-pc-windows-msvc`, `aarch64-pc-windows-msvc` | `.zip` | per-user `.msi` |

Every release also publishes `SHA256SUMS`, provenance attestations, and
generated manifests for **Homebrew** (`taskcode.rb`), **Scoop** (`taskcode.json`)
and **Winget** (`RealTask.Task-Code.yaml`). Run
`sh scripts/verify-release.sh <release-dir> <version>` to validate a release
directory locally.

### Known limits

- Highlighting uses terminal colours and simple Markdown styling; `syntect` and `tree-sitter` are not wired in yet, and `find_symbol` uses a declaration-pattern search instead of a parser.
- The built-in sandbox enforces command confinement (Landlock on Linux, Seatbelt on macOS, policy elsewhere; see Safety).
- `grep` uses the `regex` crate over files walked with `ignore`, not `grep-searcher`.
- Keyless `web_search` uses DuckDuckGo's HTML endpoint; if it changes markup, configure Brave or Tavily under `[web_search]`.

## License

MIT — see [LICENSE](LICENSE).
