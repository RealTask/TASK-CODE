# TASK CODE

**TASK CODE** is a fast, single-binary coding agent for the terminal, written in Rust. It reads a codebase, plans, edits files, runs commands, verifies its own work and repeats until the task is done.

- Binary: `taskcode` · Linux, macOS and Windows
- One binary, no runtime dependencies · cold start well under 100 ms
- Streaming Markdown chat, animated boot logo and mascot, diff/approval prompts
- Permission modes, checkpoints with `/undo`, secret redaction, destructive-command guard
- Skills, subagents, MCP client, hooks, sessions, context compaction, loop commands
- Headless mode with JSON events for scripting and CI

---

## Install

### From source

```bash
git clone https://github.com/RealTask/Task-Code.git
cd Task-Code
cargo build --release
# binary at target/release/taskcode (taskcode.exe on Windows)
```

Copy `target/release/taskcode` somewhere on your `PATH`, or:

```bash
cargo install --path crates/cli
```

Requirements: Rust 1.80+ (stable), a C linker, and `git` for the git tools.

### Quick start

```bash
export ANTHROPIC_API_KEY=sk-ant-...        # or OPENAI_API_KEY, or use Ollama
taskcode                                    # interactive UI
taskcode "add a login page"                 # open the UI with an initial prompt
taskcode -p "run tests and fix" --mode auto-edit
taskcode --resume
taskcode --no-anim
taskcode doctor                             # check the setup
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
kind = "anthropic"            # anthropic | openai | ollama
model = "claude-sonnet-4-5"   # never hardcoded in the binary
# base_url = "https://api.openai.com/v1"
api_key_env = "ANTHROPIC_API_KEY"
max_tokens = 8192
context_tokens = 200000
input_cost_per_mtok = 3.0
output_cost_per_mtok = 15.0

[safety]
mode = "ask"                  # plan | ask | auto-edit | full-auto

[ui]
theme = "dark"                # dark | light | neon
anim = true
```

### Providers

| `kind` | Endpoint | API key |
| --- | --- | --- |
| `anthropic` | `https://api.anthropic.com/v1/messages` (SSE streaming, prompt caching on the system prompt) | `ANTHROPIC_API_KEY` |
| `openai` | `{base_url}/chat/completions`; default `https://api.openai.com/v1`. Works with any OpenAI-compatible API (OpenRouter, DeepSeek, Groq, vLLM, ...) | `OPENAI_API_KEY` |
| `ollama` | `http://localhost:11434/v1` (OpenAI-compatible) | not required |

API keys are read from the environment variable named by `api_key_env` first, then from `~/.taskcode/credentials.toml` (mode `0600`). Save a key there with your own editor:

```toml
# ~/.taskcode/credentials.toml
[api_keys]
anthropic = "sk-ant-..."
openai = "sk-..."
```

Secrets are redacted from tool output, logs and error messages (`sk-...`, `ghp_...`, `AKIA...`, Bearer tokens, `password = ...`).

---

## Using TASK CODE

### Agent loop

1. Builds the context: system prompt, `TASKCODE.md` project rules, skill list, memory, history.
2. Streams the model response.
3. Validates tool arguments, checks permission, runs read-only tools in parallel and writes one at a time.
4. Feeds results (including errors) back to the model.
5. After edits, runs diagnostics and the test suite automatically; failures are fed back to be fixed.
6. Repeats until the model gives a final answer or a limit is hit.

Limits from `[agent]`: `max_turns`, `max_tokens`, `max_cost_usd`, `max_time_secs`. Network errors are retried twice with exponential backoff. `Esc` cancels cleanly at any point. Context is compacted automatically above 80% of `context_tokens` by summarizing older turns.

### Keyboard

| Key | Action |
| --- | --- |
| `Enter` | send |
| `Alt+Enter` / `Ctrl+J` | newline |
| `Esc` | cancel the running turn / clear input |
| `PgUp` / `PgDn` | scroll the chat |
| `Up` / `Down` | input history |
| `Ctrl+T` | cycle theme |
| `Ctrl+C` / `Ctrl+D` (empty input) | quit |

### Slash commands

| Command | Description |
| --- | --- |
| `/help` | command list |
| `/model [name]` | show or switch model |
| `/mode [plan\|ask\|auto-edit\|full-auto]` | show or set mode |
| `/plan` | read-only plan mode |
| `/clear` | clear the conversation |
| `/compact` | summarize older context now |
| `/resume [id]` | resume the latest or a given session |
| `/undo` | restore files from the last edit checkpoint |
| `/diff` | git diff of the working tree |
| `/cost` | turns, tokens, cost, context usage |
| `/init` | create `TASKCODE.md` |
| `/skills`, `/skill <name>` | list skills / load one |
| `/mcp` | MCP servers and tools |
| `/theme [dark\|light\|neon]` | show or switch theme |
| `/loop <interval> <prompt>` | repeat a prompt on a timer (`30s`, `5m`, `1h`) |
| `/goal <prompt> --check "<cmd>"` | work until the check exits 0 |
| `/fix` | run tests, fix failures, repeat until green |
| `/review-loop` | subagent reviews changes, main agent fixes, max 3 rounds |
| `/exit` | quit |

Every loop shows round number and cost, has a hard round cap (`[agent] loop_max_rounds`), stops on `Esc`, and is instructed never to delete or weaken tests to pass.

### CLI

```text
taskcode [OPTIONS] [PROMPT] [COMMAND]

Options:
  -p, --print              headless: stream answer to stdout and exit
      --json               newline-delimited JSON events (implies headless)
      --resume [<ID>]      resume the latest or a specific session
      --mode <MODE>        plan | ask | auto-edit | full-auto
      --model <NAME>       override model
      --provider <KIND>    anthropic | openai | ollama
      --theme <NAME>       dark | light | neon
      --no-anim            disable boot animation and animated widgets
  -y, --yes                approve tool calls without prompting (headless)
      --max-turns <N>      override [agent] max_turns

Commands:
  doctor                   check config, API key, skills, MCP, sandbox, tests
  skill new <name>         create .taskcode/skills/<name>/SKILL.md
  skill list               list built-in, user and project skills
  config                   show config paths and effective provider
```

Headless mode is used automatically when `-p`/`--json` is given or stdout is not a terminal:

```bash
taskcode -p "fix the failing test" --json | jq .
echo "explain src/main.rs" | taskcode -p --yes
```

In headless mode tool calls that need approval are denied unless `--yes` is passed. Destructive commands are still flagged in the approval reason.

---

## Built-in tools

| Group | Tools |
| --- | --- |
| Files | `read_file`, `write_file`, `edit_file`, `multi_edit`, `apply_patch`, `list_dir` |
| Search | `glob`, `grep`, `find_symbol` |
| Shell | `bash`, `bg_start`, `bg_output`, `bg_kill` |
| Git | `git_status`, `git_diff`, `git_log`, `git_commit` |
| Web | `web_fetch`, `web_search` (Brave or Tavily, configured under `[web_search]`) |
| Agent | `todo_write`, `ask_user`, `spawn_subagent`, `load_skill`, `memory` |
| Quality | `run_tests`, `diagnostics`, `undo` |

Rules enforced by the tools:

- A file must be read before it is edited, and fails if it changed on disk since the read.
- `edit_file` requires a unique match unless `replace_all` is set; `multi_edit` is atomic.
- Long output is capped and says how much was cut; every command has a timeout.
- On Windows shell tools run through PowerShell; elsewhere `bash -lc`.
- A checkpoint is taken before every write/edit/patch so `/undo` restores the previous files.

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
- **OS sandbox:** TASK CODE does not implement kernel sandboxing itself. It detects whether it runs inside a Landlock/Seatbelt wrapper (`TASKCODE_SANDBOX=landlock|seatbelt`) and reports it in `taskcode doctor` and the status area. Without a wrapper it reports that no sandbox is active — command filters are not a sandbox.

---

## Skills

A skill is a folder containing `SKILL.md` with front matter (`name`, `description`) and instructions.

Priority (later overrides earlier by name): built-in → `~/.taskcode/skills/` → `<project>/.taskcode/skills/`.

Only names and descriptions are put in the system prompt; the full text loads on demand with `load_skill` or `/skill <name>`.

Built-in skills: `planner`, `debug`, `code-review`, `test-writer`, `refactor`, `git-commit`, `docs-writer`, `security-audit`, `rust-expert`, `frontend-design`.

```bash
taskcode skill new my-flow     # creates .taskcode/skills/my-flow/SKILL.md
```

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

**Sessions** — every turn is saved to `.taskcode/sessions/<id>.jsonl` (meta line + one JSON message per line). Resume with `--resume [id]` or `/resume`.

---

## Project layout

```text
crates/
  cli/     binary: args, TUI runner, headless mode, doctor, slash commands
  core/    agent loop, loops, subagents, context, sessions, budget, hooks, memory, prompts, config, MCP adapters
  llm/     Provider trait, Anthropic, OpenAI-compatible, Ollama, SSE parser, mock provider
  tools/   Tool trait, registry and all built-in tools
  safety/  permission modes, destructive-command detection, redaction, checkpoints, sandbox detection
  skills/  skill loader/registry and 10 built-in SKILL.md files
  mcp/     stdio MCP client
  tui/     ratatui UI: state, key handling, themes, animations
```

Dependency rule: `core` uses `llm`, `tools`, `safety`, `skills`, `mcp`; `tui` and `cli` use `core`; `tools` never depends on `core`.

---

## Development

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --workspace --release
```

Tests need no API key: the agent loop is tested with a scripted `MockProvider` (`crates/llm/src/mock.rs`), including tool execution, read-before-edit, interactive approvals, plan mode, destructive-command denial, outside-path denial, subagents, `/goal`, compaction, skills, checkpoints and CLI smoke tests. CI runs fmt, clippy, tests and a release build on Linux, macOS and Windows.

### Known limits

- Highlighting uses terminal colours and simple Markdown styling; `syntect` and `tree-sitter` are not wired in yet, and `find_symbol` uses a declaration-pattern search instead of a parser.
- OS sandboxing is detected, not enforced (see Safety).
- `grep` uses the `regex` crate over files walked with `ignore`, not `grep-searcher`.
- `web_search` needs a Brave or Tavily key; without one the tool returns a clear configuration error.

## License

MIT — see [LICENSE](LICENSE).
