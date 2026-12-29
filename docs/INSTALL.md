# Installing TASK CODE

TASK CODE ships as a single binary called `taskcode` for Linux, macOS and
Windows. Pick the method that fits your machine.

- [One-line install (Linux and macOS)](#one-line-install-linux-and-macos)
- [Windows](#windows)
- [Install script options](#install-script-options)
- [Manual install from a release](#manual-install-from-a-release)
- [Build from source](#build-from-source)
- [Docker](#docker)
- [Package managers](#package-managers)
- [Shell completions](#shell-completions)
- [Self-update](#self-update)
- [Verify the install](#verify-the-install)
- [Uninstall](#uninstall)
- [Troubleshooting](#troubleshooting)

## One-line install (Linux and macOS)

```bash
curl -fsSL https://raw.githubusercontent.com/RealTask/Task-Code/main/install.sh | sh
```

The script detects your operating system and CPU architecture, downloads the
matching release archive from GitHub Releases, verifies its SHA-256 checksum,
installs `taskcode` to `~/.local/bin`, adds that directory to your `PATH` in
your shell profile, and installs bash, zsh and fish completions.

Pin a version:

```bash
curl -fsSL https://raw.githubusercontent.com/RealTask/Task-Code/main/install.sh | sh -s -- --version 0.2.0
```

Install into a custom directory:

```bash
curl -fsSL https://raw.githubusercontent.com/RealTask/Task-Code/main/install.sh | sh -s -- --dir "$HOME/bin"
```

No release published yet, or you prefer building locally:

```bash
curl -fsSL https://raw.githubusercontent.com/RealTask/Task-Code/main/install.sh | sh -s -- --from-source
```

## Windows

PowerShell (recommended):

```powershell
irm https://raw.githubusercontent.com/RealTask/Task-Code/main/install.ps1 | iex
```

From a checkout:

```powershell
.\install.ps1
.\install.ps1 -Version 0.2.0
.\install.ps1 -InstallDir "C:\Tools\taskcode"
.\install.ps1 -FromSource
```

The installer downloads the zip archive for your architecture, verifies the
SHA-256 checksum, installs `taskcode.exe` to
`%LOCALAPPDATA%\Programs\taskcode`, adds that directory to your user `PATH`
and installs PowerShell completions.

A `install.cmd` wrapper is included for Command Prompt users.

## Install script options

Both `install.sh` and `install.ps1` support the same options (PowerShell uses
PascalCase parameter names):

| Option | Description |
| --- | --- |
| `--version <ver>` / `-Version` | Install a specific version, for example `0.2.0` or `v0.2.0` |
| `--dir <path>` / `-InstallDir` | Install directory (default: `~/.local/bin` or `%LOCALAPPDATA%\Programs\taskcode`) |
| `--from-source` / `-FromSource` | Build and install with Cargo instead of a release archive |
| `--musl` | Use the static musl build on Linux (Linux `install.sh` only) |
| `--no-modify-path` / `-NoModifyPath` | Do not edit shell profiles or the user `PATH` |
| `--no-completions` / `-NoCompletions` | Do not install shell completions |
| `--uninstall` / `-Uninstall` | Remove the binary, completions and `PATH` entries |
| `--purge` / `-Purge` | With `--uninstall`, also remove `~/.taskcode` |
| `--dry-run` / `-DryRun` | Print what would happen without changing anything |
| `--help` / `-Help` | Show help |

Environment variables for `install.sh`: `TASKCODE_VERSION`,
`TASKCODE_INSTALL_DIR`, `TASKCODE_FROM_SOURCE`, `TASKCODE_NO_MODIFY_PATH`,
`TASKCODE_NO_COMPLETIONS`, `TASKCODE_MUSL`. The Windows installer reads
`TASKCODE_VERSION` and `TASKCODE_INSTALL_DIR`.

## Manual install from a release

1. Open the [Releases](https://github.com/RealTask/Task-Code/releases) page and
   download the archive for your platform:

   | Platform | Archive |
   | --- | --- |
   | Linux x86_64 (glibc) | `taskcode-v<version>-x86_64-unknown-linux-gnu.tar.gz` |
   | Linux arm64 (glibc) | `taskcode-v<version>-aarch64-unknown-linux-gnu.tar.gz` |
   | Linux x86_64 (static musl) | `taskcode-v<version>-x86_64-unknown-linux-musl.tar.gz` |
   | Linux arm64 (static musl) | `taskcode-v<version>-aarch64-unknown-linux-musl.tar.gz` |
   | macOS Intel | `taskcode-v<version>-x86_64-apple-darwin.tar.gz` |
   | macOS Apple Silicon | `taskcode-v<version>-aarch64-apple-darwin.tar.gz` |
   | Windows x64 | `taskcode-v<version>-x86_64-pc-windows-msvc.zip` |
   | Windows arm64 | `taskcode-v<version>-aarch64-pc-windows-msvc.zip` |

2. Verify the checksum with the release `SHA256SUMS` file:

   ```bash
   sha256sum -c SHA256SUMS --ignore-missing
   ```

3. Extract the archive and move the binary somewhere on your `PATH`:

   ```bash
   tar -xzf taskcode-v0.2.0-x86_64-unknown-linux-gnu.tar.gz
   install -m 755 taskcode-v0.2.0-x86_64-unknown-linux-gnu/taskcode ~/.local/bin/taskcode
   ```

4. On Windows, unzip the archive and add the folder containing `taskcode.exe`
   to your `PATH`.

## Build from source

Requirements: Rust 1.80 or newer (install it with [rustup](https://rustup.rs)),
a C linker, and `git` for the git tools.

```bash
git clone https://github.com/RealTask/Task-Code.git
cd Task-Code
cargo build --release --locked
# binary: target/release/taskcode (taskcode.exe on Windows)
```

Install the binary with Cargo:

```bash
cargo install --path crates/cli --locked
```

Or use the Makefile:

```bash
make install          # builds release and copies to ~/.local/bin
make check            # fmt-check + clippy + tests
make dist             # local archive + SHA256SUMS
```

## Docker

Build and run the image:

```bash
docker build -t taskcode .
docker run --rm -it \
  -e ANTHROPIC_API_KEY \
  -v "$PWD:/workspace" \
  taskcode doctor
```

The image runs as a non-root user, includes `git` and `bash`, and uses
`/workspace` as the working directory. Mount the project you want to edit at
`/workspace` and pass your provider API key as an environment variable.

## Native installers and package managers

### macOS

Install the universal `.pkg` (Intel + Apple Silicon) with the GUI installer or:

```bash
sudo installer -pkg taskcode-v0.2.0-universal-apple-darwin.pkg -target /
```

It installs `taskcode` into `/usr/local/bin`.

### Windows

Each release includes per-user `.msi` installers for x64 and arm64. Double-click
the matching `.msi`, or install silently:

```powershell
msiexec /i taskcode-v0.2.0-x86_64-pc-windows-msvc.msi /qn
```

The installer places `taskcode.exe` in `%LOCALAPPDATA%\Programs\taskcode` and
adds that directory to your user `PATH`. No administrator privileges required.

### Linux

Every release includes `.deb`, `.rpm` and `.apk` packages for glibc builds on
x86_64 and arm64 (static musl builds are available as tarballs via
`install.sh --musl`):

```bash
sudo dpkg -i taskcode_0.2.0_amd64.deb
sudo rpm -i taskcode-0.2.0-1.x86_64.rpm
sudo apk add --allow-untrusted taskcode-0.2.0-x86_64.apk
```

### Package-manager manifests

Each release attaches generated manifests for:

| Manifest | Manager | Install |
| --- | --- | --- |
| `taskcode.rb` | Homebrew (macOS + Linux) | `brew install --formula ./taskcode.rb` |
| `taskcode.json` | Scoop (Windows) | `scoop install ./taskcode.json` |
| `RealTask.Task-Code.yaml` | Winget (Windows) | `winget install --manifest RealTask.Task-Code.yaml` |

All release archives, installers and packages are listed in `SHA256SUMS`, and
signed build provenance attestations are published via Sigstore. Verify a
downloaded release directory with:

```bash
sh scripts/verify-release.sh <release-dir> 0.2.0
```

## Shell completions

Completions are installed by the install scripts. You can also generate them
yourself:

```bash
taskcode completions bash       # bash
taskcode completions zsh        # zsh
taskcode completions fish       # fish
taskcode completions powershell # PowerShell
taskcode completions elvish     # Elvish
```

For bash, write the output to
`~/.local/share/bash-completion/completions/taskcode`. For zsh, write it to
`~/.zsh/completions/_taskcode` and make sure that directory is in `fpath`.

## Self-update

Once installed, `taskcode` can update itself from GitHub Releases:

```bash
taskcode update --check     # compare current and latest versions
taskcode update             # download, verify and replace the binary
taskcode update --version 0.2.0
taskcode update --force     # reinstall the current version
```

The updater verifies the SHA-256 checksum against the release `SHA256SUMS`
before replacing the binary. On Windows, close other running `taskcode`
processes first.

## Verify the install

```bash
taskcode --version
taskcode doctor
```

`taskcode doctor` checks your config files, provider settings, API key,
skills, MCP servers, sandbox status, git repository and test command.

## Uninstall

Linux and macOS:

```bash
sh install.sh --uninstall
# or, if you still have uninstall.sh:
sh uninstall.sh --purge
```

Windows:

```powershell
.\install.ps1 -Uninstall
# add -Purge to also remove %USERPROFILE%\.taskcode
```

Uninstalling removes the binary, completions and `PATH` blocks. Configuration
and credentials in `~/.taskcode` are kept unless you pass `--purge` / `-Purge`.

## Troubleshooting

**`taskcode: command not found`** — open a new terminal, or run
`export PATH="$HOME/.local/bin:$PATH"` (Linux/macOS) or check that
`%LOCALAPPDATA%\Programs\taskcode` is in your user `PATH` (Windows).

**Checksum mismatch** — the download was corrupted or the release is being
updated. Retry the install. Never bypass checksum verification.

**No release asset for my platform** — the prebuilt binaries cover Linux
x86_64/arm64 (glibc and static musl), macOS Intel/Apple Silicon and Windows
x64/arm64. On other platforms build from source with `--from-source`.

**GLIBC_2.xx not found on Linux** — your distribution is older than the build
host. Run `sh install.sh --musl` to install the statically linked musl binary.

**Install directory is not writable** — pass `--dir "$HOME/.local/bin"` or
choose a directory you own. Avoid `sudo` unless you really want a system-wide
install.

**Permission denied when running the binary** — make sure the install
directory is not mounted with `noexec`, and that the binary is executable
(`chmod +x ~/.local/bin/taskcode`).
