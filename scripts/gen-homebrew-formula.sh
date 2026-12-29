#!/bin/sh
# Render packaging/homebrew/taskcode.rb.tmpl using a release SHA256SUMS file.
#
# Usage:
#   scripts/gen-homebrew-formula.sh <version> <SHA256SUMS> <output.rb>
#
# The version may be given with or without a leading "v".

set -eu

if [ $# -lt 3 ]; then
    echo "usage: $0 <version> <SHA256SUMS> <output.rb>" >&2
    exit 1
fi

VERSION="${1#v}"
SUMS="$2"
OUT="$3"
SCRIPT_DIR="$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)"
TEMPLATE="$SCRIPT_DIR/../packaging/homebrew/taskcode.rb.tmpl"

[ -f "$SUMS" ] || { echo "error: checksum file not found: $SUMS" >&2; exit 1; }
[ -f "$TEMPLATE" ] || { echo "error: template not found: $TEMPLATE" >&2; exit 1; }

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

sha_linux_x86_64="$(checksum_for "taskcode-v${VERSION}-x86_64-unknown-linux-gnu.tar.gz")"
sha_linux_arm64="$(checksum_for "taskcode-v${VERSION}-aarch64-unknown-linux-gnu.tar.gz")"
sha_macos_x86_64="$(checksum_for "taskcode-v${VERSION}-x86_64-apple-darwin.tar.gz")"
sha_macos_arm64="$(checksum_for "taskcode-v${VERSION}-aarch64-apple-darwin.tar.gz")"

for value in "$sha_linux_x86_64" "$sha_linux_arm64" "$sha_macos_x86_64" "$sha_macos_arm64"; do
    if [ -z "$value" ]; then
        echo "error: SHA256SUMS is missing one of the release archives for v$VERSION" >&2
        exit 1
    fi
done

awk \
    -v version="$VERSION" \
    -v linux_x86_64="$sha_linux_x86_64" \
    -v linux_arm64="$sha_linux_arm64" \
    -v macos_x86_64="$sha_macos_x86_64" \
    -v macos_arm64="$sha_macos_arm64" \
    '{
        gsub(/\{\{VERSION\}\}/, version)
        gsub(/\{\{SHA256_LINUX_X86_64\}\}/, linux_x86_64)
        gsub(/\{\{SHA256_LINUX_ARM64\}\}/, linux_arm64)
        gsub(/\{\{SHA256_MACOS_X86_64\}\}/, macos_x86_64)
        gsub(/\{\{SHA256_MACOS_ARM64\}\}/, macos_arm64)
        print
    }' "$TEMPLATE" > "$OUT"

echo "Wrote $OUT for v$VERSION"
