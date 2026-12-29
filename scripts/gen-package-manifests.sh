#!/bin/sh
# Render package-manager manifests from a release SHA256SUMS file.
#
# Usage:
#   scripts/gen-package-manifests.sh <version> <SHA256SUMS> <output-dir>
#
# Produces:
#   taskcode.rb                  Homebrew formula (macOS + Linux)
#   taskcode.json                Scoop manifest (Windows)
#   RealTask.Task-Code.yaml      Winget manifest (Windows)
#
# The version may be given with or without a leading "v".

set -eu

if [ $# -lt 3 ]; then
    echo "usage: $0 <version> <SHA256SUMS> <output-dir>" >&2
    exit 1
fi

VERSION="${1#v}"
SUMS="$2"
OUT_DIR="$3"
SCRIPT_DIR="$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)"
ROOT_DIR="$(CDPATH='' cd -- "$SCRIPT_DIR/.." && pwd)"

[ -f "$SUMS" ] || { echo "error: checksum file not found: $SUMS" >&2; exit 1; }
mkdir -p "$OUT_DIR"

checksum_for() {
    asset="$1"
    awk -v file="$asset" '
        {
            name = $2
            sub(/^\*/, "", name)
            sub(/^.*\//, "", name)
            if (name == file) { print $1; exit }
        }
    ' "$SUMS"
}

sha_win_x64="$(checksum_for "taskcode-v${VERSION}-x86_64-pc-windows-msvc.zip")"
sha_win_arm64="$(checksum_for "taskcode-v${VERSION}-aarch64-pc-windows-msvc.zip")"

for value in "$sha_win_x64" "$sha_win_arm64"; do
    if [ -z "$value" ]; then
        echo "error: SHA256SUMS is missing a Windows release archive for v$VERSION" >&2
        exit 1
    fi
done

# Homebrew formula (delegates to the existing generator).
sh "$SCRIPT_DIR/gen-homebrew-formula.sh" "$VERSION" "$SUMS" "$OUT_DIR/taskcode.rb"

render() {
    template="$1"
    output="$2"
    awk \
        -v version="$VERSION" \
        -v win_x64="$sha_win_x64" \
        -v win_arm64="$sha_win_arm64" \
        '{
            gsub(/\{\{VERSION\}\}/, version)
            gsub(/\{\{SHA256_WIN_X64\}\}/, win_x64)
            gsub(/\{\{SHA256_WIN_ARM64\}\}/, win_arm64)
            print
        }' "$template" > "$output"
    echo "Wrote $output for v$VERSION"
}

render "$ROOT_DIR/packaging/scoop/taskcode.json.tmpl" "$OUT_DIR/taskcode.json"
render "$ROOT_DIR/packaging/winget/RealTask.Task-Code.yaml.tmpl" "$OUT_DIR/RealTask.Task-Code.yaml"
