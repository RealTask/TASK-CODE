# Security Policy

## Reporting a vulnerability

Please do not open a public issue for security problems. Report them privately
to the repository maintainers through GitHub's private vulnerability reporting
on the [Security](https://github.com/RealTask/Task-Code/security) tab, or by
opening a draft security advisory.

Include the affected version, a description of the problem, and steps to
reproduce it. You can expect an acknowledgement within a few days.

## Scope

TASK CODE runs commands and edits files on your machine by design, so the
following are in scope:

- Permission checks that can be bypassed (for example a destructive command or
  a write outside the project running without approval).
- Secret redaction failures that leak API keys or tokens into output, logs or
  session files.
- Checkpoint or update paths that write outside the intended directory.
- Unsafe handling of file, web or tool content that lets it act as
  instructions to the agent.

## Defensive design

- Destructive commands always require approval, in every permission mode.
- Writes outside the project directory always require approval.
- A file must be read before it is edited, and edits fail if the file changed
  on disk since it was read.
- Secrets are redacted from tool output, logs and error messages.
- Release downloads are verified against `SHA256SUMS` by the installers and by
  `taskcode update`.
- API keys are read from environment variables or `~/.taskcode/credentials.toml`
  with owner-only permissions (`0600`) on Unix.
