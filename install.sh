#!/bin/sh
# TASK CODE installer for Linux and macOS.
#
# Usage:
#   curl -fsSL https://raw.githubusercontent.com/RealTask/Task-Code/main/install.sh | sh
#   sh install.sh --version 0.2.0
#   sh install.sh --dir "$HOME/bin"
#   sh install.sh --from-source
#   sh install.sh --musl
#   sh install.sh --uninstall
#
# Environment variables:
#   TASKCODE_VERSION        version to install (default: latest release)
#   TASKCODE_INSTALL_DIR    install directory (default: ~/.local/bin)
#   TASKCODE_NO_MODIFY_PATH set to 1 to skip shell profile edits
#   TASKCODE_NO_COMPLETIONS set to 1 to skip shell completions
#   TASKCODE_FROM_SOURCE    set to 1 to build from source
#   TASKCODE_MUSL           set to 1 to use static musl builds on Linux

set -eu

REPO="RealTask/Task-Code"
BIN_NAME="taskcode"
VERSION="${TASKCODE_VERSION:-}"
INSTALL_DIR="${TASKCODE_INSTALL_DIR:-${HOME:-}/.local/bin}"
FROM_SOURCE="${TASKCODE_FROM_SOURCE:-0}"
NO_MODIFY_PATH="${TASKCODE_NO_MODIFY_PATH:-0}"
NO_COMPLETIONS="${TASKCODE_NO_COMPLETIONS:-0}"
MUSL="${TASKCODE_MUSL:-0}"
UNINSTALL=0
PURGE=0
DRY_RUN=0

PATH_START="# >>> taskcode PATH >>>"
PATH_END="# <<< taskcode PATH <<<"
COMP_START="# >>> taskcode completions >>>"
COMP_END="# <<< taskcode completions <<<"

usage() {
    cat <<'EOF'
TASK CODE installer for Linux and macOS

Usage:
  install.sh [options]

Options:
  -v, --version <ver>    Install a specific version (for example 0.2.0 or v0.2.0)
  -d, --dir <path>       Install directory (default: ~/.local/bin)
      --from-source      Build and install with Cargo instead of a release archive
      --musl             Use the static musl build on Linux (for older glibc)
      --no-modify-path   Do not edit shell profiles to add the install directory
      --no-completions   Do not install shell completions
      --uninstall        Remove the binary, completions and PATH entries
      --purge            With --uninstall, also remove ~/.taskcode configuration
      --dry-run          Show what would happen and exit
  -h, --help             Show this help

Environment:
  TASKCODE_VERSION, TASKCODE_INSTALL_DIR, TASKCODE_FROM_SOURCE,
  TASKCODE_NO_MODIFY_PATH, TASKCODE_NO_COMPLETIONS, TASKCODE_MUSL

Examples:
  curl -fsSL https://raw.githubusercontent.com/RealTask/Task-Code/main/install.sh | sh
  sh install.sh --version 0.2.0 --dir "$HOME/.local/bin"
  sh install.sh --from-source
  sh install.sh --uninstall
EOF
}

if [ -t 1 ] && [ -z "${NO_COLOR:-}" ]; then
    C_RESET=$(printf '\033[0m')
    C_BOLD=$(printf '\033[1m')
    C_DIM=$(printf '\033[2m')
    C_GREEN=$(printf '\033[32m')
    C_YELLOW=$(printf '\033[33m')
    C_RED=$(printf '\033[31m')
else
    C_RESET=""
    C_BOLD=""
    C_DIM=""
    C_GREEN=""
    C_YELLOW=""
    C_RED=""
fi

info() {
    printf '%s==>%s %s\n' "$C_BOLD$C_GREEN" "$C_RESET" "$*"
}

note() {
    printf '%s%s%s\n' "$C_DIM" "$*" "$C_RESET"
}

warn() {
    printf '%swarning:%s %s\n' "$C_YELLOW" "$C_RESET" "$*" >&2
}

die() {
    printf '%serror:%s %s\n' "$C_RED" "$C_RESET" "$*" >&2
    exit 1
}

# Parse arguments.
while [ $# -gt 0 ]; do
    case "$1" in
        -v|--version)
            [ $# -ge 2 ] || die "--version needs a value"
            VERSION="$2"
            shift 2
            ;;
        --version=*)
            VERSION="${1#*=}"
            shift
            ;;
        -d|--dir)
            [ $# -ge 2 ] || die "--dir needs a value"
            INSTALL_DIR="$2"
            shift 2
            ;;
        --dir=*)
            INSTALL_DIR="${1#*=}"
            shift
            ;;
        --from-source)
            FROM_SOURCE=1
            shift
            ;;
        --musl)
            MUSL=1
            shift
            ;;
        --no-modify-path)
            NO_MODIFY_PATH=1
            shift
            ;;
        --no-completions)
            NO_COMPLETIONS=1
            shift
            ;;
        --uninstall)
            UNINSTALL=1
            shift
            ;;
        --purge)
            PURGE=1
            shift
            ;;
        --dry-run)
            DRY_RUN=1
            shift
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            die "unknown option: $1 (try --help)"
            ;;
    esac
done

PURGE="${PURGE:-0}"
if [ "$UNINSTALL" -eq 0 ] && [ "$PURGE" -eq 1 ]; then    die "--purge can only be used with --uninstall"
fi

# Resolve the install directory to an absolute path where possible.
# shellcheck disable=SC2088 # literal "~" prefix is expanded below, not by the shell
case "$INSTALL_DIR" in
    '~') INSTALL_DIR="$HOME" ;;
    '~/'*) INSTALL_DIR="$HOME/${INSTALL_DIR#??}" ;;
esac
if [ -z "$INSTALL_DIR" ]; then
    die "install directory is empty"
fi

detect_target() {
    os=$(uname -s 2>/dev/null || echo unknown)
    arch=$(uname -m 2>/dev/null || echo unknown)
    case "$os" in
        Linux) os="linux" ;;
        Darwin) os="macos" ;;
        *) die "unsupported operating system: $os (Linux and macOS are supported; on Windows use install.ps1)" ;;
    esac
    case "$arch" in
        x86_64|amd64) arch="x86_64" ;;
        arm64|aarch64) arch="aarch64" ;;
        *) die "unsupported architecture: $arch" ;;
    esac
    case "${os}-${arch}" in
        linux-x86_64)
            if [ "$MUSL" = "1" ]; then echo "x86_64-unknown-linux-musl"; else echo "x86_64-unknown-linux-gnu"; fi
            ;;
        linux-aarch64)
            if [ "$MUSL" = "1" ]; then echo "aarch64-unknown-linux-musl"; else echo "aarch64-unknown-linux-gnu"; fi
            ;;
        macos-x86_64) echo "x86_64-apple-darwin" ;;
        macos-aarch64) echo "aarch64-apple-darwin" ;;
        *) die "no prebuilt binary for ${os}/${arch}; try --from-source" ;;
    esac
}

detect_shell() {
    if [ -n "${SHELL:-}" ]; then
        basename "$SHELL" 2>/dev/null || echo sh
    else
        echo sh
    fi
}

# Profile files that may contain PATH or completion blocks.
profile_files() {
    for file in \
        "$HOME/.bashrc" \
        "$HOME/.bash_profile" \
        "$HOME/.profile" \
        "$HOME/.zshrc" \
        "${XDG_CONFIG_HOME:-$HOME/.config}/fish/config.fish"; do
        if [ -f "$file" ]; then
            printf '%s\n' "$file"
        fi
    done
}

# Remove a marker-delimited block from a file, if present.
remove_block() {
    file="$1"
    start_marker="$2"
    end_marker="$3"
    [ -f "$file" ] || return 0
    grep -Fq "$start_marker" "$file" || return 0
    tmp="$(mktemp "${TMPDIR:-/tmp}/taskcode-block.XXXXXX")"
    awk -v start="$start_marker" -v end="$end_marker" '
        $0 == start { skip = 1; next }
        $0 == end { skip = 0; next }
        !skip { print }
    ' "$file" > "$tmp"
    mv "$tmp" "$file"
    note "Removed entries from $file"
}

add_block_if_missing() {
    file="$1"
    marker="$2"
    content="$3"
    if [ -f "$file" ] && grep -Fq "$marker" "$file"; then
        return 0
    fi
    if [ "$DRY_RUN" -eq 1 ]; then
        note "Would add PATH setup to $file"
        return 0
    fi
    mkdir -p "$(dirname "$file")"
    if [ -s "$file" ]; then
        printf '\n' >> "$file"
    fi
    printf '%s\n' "$content" >> "$file"
    note "Updated $file"
}

cleanup_completions() {
    data_home="${XDG_DATA_HOME:-$HOME/.local/share}"
    config_home="${XDG_CONFIG_HOME:-$HOME/.config}"
    rm -f "$data_home/bash-completion/completions/taskcode"
    rm -f "$HOME/.zsh/completions/_taskcode"
    rm -f "$config_home/fish/completions/taskcode.fish"
}

uninstall() {
    info "Uninstalling TASK CODE"
    for candidate in \
        "$INSTALL_DIR/$BIN_NAME" \
        "$INSTALL_DIR/.$BIN_NAME.new" \
        "$INSTALL_DIR/$BIN_NAME.exe"; do
        if [ -e "$candidate" ]; then
            if [ "$DRY_RUN" -eq 1 ]; then
                note "Would remove $candidate"
            else
                rm -f "$candidate"
                note "Removed $candidate"
            fi
        fi
    done
    if [ "$DRY_RUN" -eq 1 ]; then
        note "Would remove shell completions"
    else
        cleanup_completions
        note "Removed shell completions"
    fi
    # Remove PATH/completion blocks from common profile files.
    for file in \
        "$HOME/.bashrc" \
        "$HOME/.bash_profile" \
        "$HOME/.profile" \
        "$HOME/.zshrc" \
        "${XDG_CONFIG_HOME:-$HOME/.config}/fish/config.fish"; do
        if [ "$DRY_RUN" -eq 1 ]; then
            if [ -f "$file" ] && grep -Fq "$PATH_START" "$file"; then
                note "Would remove PATH block from $file"
            fi
        else
            remove_block "$file" "$PATH_START" "$PATH_END"
            remove_block "$file" "$COMP_START" "$COMP_END"
        fi
    done
    if [ "$PURGE" -eq 1 ]; then
        if [ -d "$HOME/.taskcode" ]; then
            if [ "$DRY_RUN" -eq 1 ]; then
                note "Would remove $HOME/.taskcode"
            else
                rm -rf "$HOME/.taskcode"
                note "Removed $HOME/.taskcode"
            fi
        fi
    fi
    info "TASK CODE uninstalled"
    if [ "$PURGE" -eq 0 ]; then
        note "Configuration in ~/.taskcode was kept (use --purge to remove it)."
    fi
}

if [ "$UNINSTALL" -eq 1 ]; then
    uninstall
    exit 0
fi

TARGET="$(detect_target)"
mkdir -p "$INSTALL_DIR" 2>/dev/null || true
if [ ! -d "$INSTALL_DIR" ]; then
    die "cannot create install directory $INSTALL_DIR"
fi
if [ ! -w "$INSTALL_DIR" ]; then
    die "install directory $INSTALL_DIR is not writable (use --dir or run with sudo)"
fi

if [ "$FROM_SOURCE" != "1" ] && [ -z "$VERSION" ]; then
    if [ "$DRY_RUN" -eq 1 ]; then
        VERSION="latest"
    fi
fi

info "TASK CODE installer"
note "platform:  $TARGET"
note "directory: $INSTALL_DIR"
if [ -n "$VERSION" ]; then
    note "version:   v$(printf '%s' "$VERSION" | sed 's/^v//')"
else
    note "version:   latest release"
fi

if [ "$DRY_RUN" -eq 1 ]; then
    if [ "$FROM_SOURCE" = "1" ]; then
        note "Would build from source with Cargo and install to $INSTALL_DIR/$BIN_NAME"
    else
        note "Would download taskcode-v${VERSION#v}-${TARGET}.tar.gz from GitHub Releases"
        note "Would verify SHA256SUMS and install to $INSTALL_DIR/$BIN_NAME"
    fi
    if [ "$NO_COMPLETIONS" != "1" ]; then
        note "Would install shell completions (bash, zsh, fish)"
    fi
    if [ "$NO_MODIFY_PATH" != "1" ]; then
        note "Would add $INSTALL_DIR to PATH in shell profiles if needed"
    fi
    exit 0
fi

download_to() {
    url="$1"
    dest="$2"
    if command -v curl >/dev/null 2>&1; then
        curl -fsSL --retry 3 --connect-timeout 20 -o "$dest" "$url"
    elif command -v wget >/dev/null 2>&1; then
        wget -q -O "$dest" "$url"
    else
        die "curl or wget is required to download releases"
    fi
}

fetch_text() {
    url="$1"
    if command -v curl >/dev/null 2>&1; then
        curl -fsSL --retry 3 --connect-timeout 20 "$url"
    elif command -v wget >/dev/null 2>&1; then
        wget -q -O - "$url"
    else
        die "curl or wget is required to download releases"
    fi
}

sha256_of() {
    file="$1"
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$file" | awk '{print $1}'
    elif command -v shasum >/dev/null 2>&1; then
        shasum -a 256 "$file" | awk '{print $1}'
    else
        die "sha256sum or shasum is required to verify downloads"
    fi
}

TMP_DIR="$(mktemp -d "${TMPDIR:-/tmp}/taskcode-install.XXXXXX")"
cleanup() {
    rm -rf "$TMP_DIR"
}
trap cleanup EXIT INT TERM

BINARY=""

install_from_source() {
    command -v cargo >/dev/null 2>&1 || die "cargo is required for --from-source (install Rust from https://rustup.rs)"
    info "Building TASK CODE from source (this can take a few minutes)"
    script_dir=""
    if [ -n "${0:-}" ] && [ -f "$0" ]; then
        script_dir="$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)"
    fi
    if [ -n "$script_dir" ] && [ -f "$script_dir/Cargo.toml" ] && [ -d "$script_dir/crates/cli" ]; then
        ( cd "$script_dir" && cargo build --release --locked )
        BINARY="$script_dir/target/release/$BIN_NAME"
    else
        git_url="https://github.com/${REPO}.git"
        if [ -n "$VERSION" ] && [ "$VERSION" != "latest" ]; then
            cargo install --git "$git_url" --tag "v${VERSION#v}" --locked --force --root "$TMP_DIR/cargo-root"
        else
            cargo install --git "$git_url" --locked --force --root "$TMP_DIR/cargo-root"
        fi
        BINARY="$TMP_DIR/cargo-root/bin/$BIN_NAME"
    fi
    [ -f "$BINARY" ] || die "build finished but $BINARY was not found"
}

install_from_release() {
    if [ -z "$VERSION" ] || [ "$VERSION" = "latest" ]; then
        info "Looking up the latest release"
        release_json="$(fetch_text "https://api.github.com/repos/${REPO}/releases/latest" 2>/dev/null || true)"
        VERSION="$(printf '%s\n' "$release_json" | sed -n 's/.*"tag_name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' | head -n 1)"
        VERSION="${VERSION#v}"
        if [ -z "$VERSION" ]; then
            die "could not find a published release (the repository may not have one yet). Try: sh install.sh --from-source"
        fi
        note "latest version: v$VERSION"
    else
        VERSION="${VERSION#v}"
    fi
    asset="${BIN_NAME}-v${VERSION}-${TARGET}.tar.gz"
    base_url="https://github.com/${REPO}/releases/download/v${VERSION}"
    info "Downloading ${asset}"
    download_to "${base_url}/${asset}" "$TMP_DIR/$asset" || die "download failed: ${base_url}/${asset}"
    info "Verifying checksum"
    if download_to "${base_url}/SHA256SUMS" "$TMP_DIR/SHA256SUMS" 2>/dev/null; then
        expected="$(awk -v file="$asset" '{ name=$2; sub(/^\*/, "", name); if (name == file) { print $1; exit } }' "$TMP_DIR/SHA256SUMS")"
        [ -n "$expected" ] || die "SHA256SUMS has no entry for $asset"
        actual="$(sha256_of "$TMP_DIR/$asset")"
        if [ "$expected" != "$actual" ]; then
            die "checksum mismatch for $asset (expected $expected, got $actual)"
        fi
        note "checksum ok"
    else
        die "could not download SHA256SUMS for v$VERSION; refusing to install an unverified binary"
    fi
    tar -xzf "$TMP_DIR/$asset" -C "$TMP_DIR"
    BINARY="$(find "$TMP_DIR" -type f -name "$BIN_NAME" | head -n 1)"
    if [ -z "$BINARY" ] || [ ! -f "$BINARY" ]; then
        die "release archive did not contain $BIN_NAME"
    fi
}

if [ "$FROM_SOURCE" = "1" ]; then
    install_from_source
else
    install_from_release
fi

info "Installing to $INSTALL_DIR/$BIN_NAME"
staged="$INSTALL_DIR/.$BIN_NAME.new"
cp "$BINARY" "$staged"
chmod 755 "$staged"
mv -f "$staged" "$INSTALL_DIR/$BIN_NAME"

# Verify the installed binary runs.
if "$INSTALL_DIR/$BIN_NAME" --version >/dev/null 2>&1; then
    installed_version="$("$INSTALL_DIR/$BIN_NAME" --version 2>/dev/null | head -n 1)"
    info "Installed ${installed_version:-$BIN_NAME}"
else
    warn "installed binary could not be executed; check that $INSTALL_DIR is mounted without noexec"
fi

# Install shell completions.
if [ "$NO_COMPLETIONS" != "1" ]; then
    data_home="${XDG_DATA_HOME:-$HOME/.local/share}"
    config_home="${XDG_CONFIG_HOME:-$HOME/.config}"
    if "$INSTALL_DIR/$BIN_NAME" completions bash >/dev/null 2>&1; then
        mkdir -p "$data_home/bash-completion/completions"
        "$INSTALL_DIR/$BIN_NAME" completions bash > "$data_home/bash-completion/completions/taskcode"
        note "Installed bash completion"
    fi
    if "$INSTALL_DIR/$BIN_NAME" completions zsh >/dev/null 2>&1; then
        mkdir -p "$HOME/.zsh/completions"
        "$INSTALL_DIR/$BIN_NAME" completions zsh > "$HOME/.zsh/completions/_taskcode"
        if [ "$NO_MODIFY_PATH" != "1" ]; then
            zsh_block="$COMP_START
fpath=(\"$HOME/.zsh/completions\" \$fpath)
autoload -Uz compinit && compinit -C
$COMP_END"
            add_block_if_missing "$HOME/.zshrc" "$COMP_START" "$zsh_block"
        fi
        note "Installed zsh completion"
    fi
    if "$INSTALL_DIR/$BIN_NAME" completions fish >/dev/null 2>&1; then
        mkdir -p "$config_home/fish/completions"
        "$INSTALL_DIR/$BIN_NAME" completions fish > "$config_home/fish/completions/taskcode.fish"
        note "Installed fish completion"
    fi
fi

# Add the install directory to PATH in shell profiles when needed.
case ":${PATH:-}:" in
    *":$INSTALL_DIR:"*) path_ok=1 ;;
    *) path_ok=0 ;;
esac

if [ "$NO_MODIFY_PATH" != "1" ] && [ "$path_ok" -eq 0 ]; then
    shell_name="$(detect_shell)"
    case "$shell_name" in
        zsh)
            rc_file="$HOME/.zshrc"
            ;;
        bash)
            if [ "$(uname -s 2>/dev/null || echo)" = "Darwin" ]; then
                rc_file="$HOME/.bash_profile"
            else
                rc_file="$HOME/.bashrc"
            fi
            ;;
        fish)
            rc_file="${XDG_CONFIG_HOME:-$HOME/.config}/fish/config.fish"
            ;;
        *)
            rc_file="$HOME/.profile"
            ;;
    esac
    if [ "$shell_name" = "fish" ]; then
        block="$PATH_START
fish_add_path \"$INSTALL_DIR\"
$PATH_END"
    else
        block="$PATH_START
case \":\$PATH:\" in
  *\":$INSTALL_DIR:\"*) ;;
  *) export PATH=\"$INSTALL_DIR:\$PATH\" ;;
esac
$PATH_END"
    fi
    add_block_if_missing "$rc_file" "$PATH_START" "$block"
    if [ "$DRY_RUN" -eq 0 ]; then
        note "Open a new terminal or run: export PATH=\"$INSTALL_DIR:\$PATH\""
    fi
else
    note "PATH already contains $INSTALL_DIR (or profile edits were disabled)"
fi

info "Done. Run 'taskcode --help' to get started."
note "Set an API key: export ANTHROPIC_API_KEY=... (or OPENAI_API_KEY / GEMINI_API_KEY / ...)"
note "Then run: taskcode doctor"
