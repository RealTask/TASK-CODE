#!/bin/sh
# Uninstall TASK CODE installed by install.sh.
#
# Usage:
#   sh uninstall.sh
#   sh uninstall.sh --purge
#   sh uninstall.sh --dir "$HOME/.local/bin"
#
# Environment:
#   TASKCODE_INSTALL_DIR   install directory (default: ~/.local/bin)

set -eu

INSTALL_DIR="${TASKCODE_INSTALL_DIR:-${HOME:-}/.local/bin}"
PURGE=0
DRY_RUN=0

PATH_START="# >>> taskcode PATH >>>"
PATH_END="# <<< taskcode PATH <<<"
COMP_START="# >>> taskcode completions >>>"
COMP_END="# <<< taskcode completions <<<"

usage() {
    cat <<'EOF'
Uninstall TASK CODE

Usage:
  uninstall.sh [options]

Options:
  -d, --dir <path>   Install directory (default: ~/.local/bin)
      --purge        Also remove ~/.taskcode configuration and credentials
      --dry-run      Show what would happen and exit
  -h, --help         Show this help
EOF
}

while [ $# -gt 0 ]; do
    case "$1" in
        -d|--dir)
            [ $# -ge 2 ] || { echo "error: --dir needs a value" >&2; exit 1; }
            INSTALL_DIR="$2"
            shift 2
            ;;
        --dir=*)
            INSTALL_DIR="${1#*=}"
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
            echo "error: unknown option: $1 (try --help)" >&2
            exit 1
            ;;
    esac
done

# shellcheck disable=SC2088 # literal "~" prefix is expanded below, not by the shell
case "$INSTALL_DIR" in
    '~') INSTALL_DIR="$HOME" ;;
    '~/'*) INSTALL_DIR="$HOME/${INSTALL_DIR#??}" ;;
esac

remove_block() {
    file="$1"
    start_marker="$2"
    end_marker="$3"
    [ -f "$file" ] || return 0
    grep -Fq "$start_marker" "$file" || return 0
    if [ "$DRY_RUN" -eq 1 ]; then
        echo "Would remove entries from $file"
        return 0
    fi
    tmp="$(mktemp "${TMPDIR:-/tmp}/taskcode-uninstall.XXXXXX")"
    awk -v start="$start_marker" -v end="$end_marker" '
        $0 == start { skip = 1; next }
        $0 == end { skip = 0; next }
        !skip { print }
    ' "$file" > "$tmp"
    mv "$tmp" "$file"
    echo "Removed entries from $file"
}

echo "==> Uninstalling TASK CODE"

for candidate in \
    "$INSTALL_DIR/taskcode" \
    "$INSTALL_DIR/.taskcode.new" \
    "$INSTALL_DIR/taskcode.exe"; do
    if [ -e "$candidate" ]; then
        if [ "$DRY_RUN" -eq 1 ]; then
            echo "Would remove $candidate"
        else
            rm -f "$candidate"
            echo "Removed $candidate"
        fi
    fi
done

data_home="${XDG_DATA_HOME:-$HOME/.local/share}"
config_home="${XDG_CONFIG_HOME:-$HOME/.config}"
for completion in \
    "$data_home/bash-completion/completions/taskcode" \
    "$HOME/.zsh/completions/_taskcode" \
    "$config_home/fish/completions/taskcode.fish"; do
    if [ -e "$completion" ]; then
        if [ "$DRY_RUN" -eq 1 ]; then
            echo "Would remove $completion"
        else
            rm -f "$completion"
            echo "Removed $completion"
        fi
    fi
done

for file in \
    "$HOME/.bashrc" \
    "$HOME/.bash_profile" \
    "$HOME/.profile" \
    "$HOME/.zshrc" \
    "$config_home/fish/config.fish"; do
    remove_block "$file" "$PATH_START" "$PATH_END"
    remove_block "$file" "$COMP_START" "$COMP_END"
done

if [ "$PURGE" -eq 1 ] && [ -d "$HOME/.taskcode" ]; then
    if [ "$DRY_RUN" -eq 1 ]; then
        echo "Would remove $HOME/.taskcode"
    else
        rm -rf "$HOME/.taskcode"
        echo "Removed $HOME/.taskcode"
    fi
fi

echo "==> TASK CODE uninstalled"
if [ "$PURGE" -eq 0 ]; then
    echo "    Configuration in ~/.taskcode was kept (use --purge to remove it)."
fi
