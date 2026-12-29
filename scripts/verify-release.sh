#!/bin/sh
# Verify a local release directory against its SHA256SUMS file.
#
# Usage:
#   scripts/verify-release.sh <release-dir> [version]
#
# Checks that every file listed in SHA256SUMS exists and matches its digest,
# that all core archives for <version> are present, and that checksums embedded
# in generated package-manager manifests match SHA256SUMS.

set -eu

if [ $# -lt 1 ]; then
    echo "usage: $0 <release-dir> [version]" >&2
    exit 1
fi

DIR="$1"
VERSION="${2:-}"
VERSION="${VERSION#v}"

[ -d "$DIR" ] || { echo "error: release directory not found: $DIR" >&2; exit 1; }
SUMS="$DIR/SHA256SUMS"
[ -f "$SUMS" ] || { echo "error: missing $SUMS" >&2; exit 1; }

if command -v sha256sum >/dev/null 2>&1; then
    ( cd "$DIR" && sha256sum -c SHA256SUMS >/dev/null )
elif command -v shasum >/dev/null 2>&1; then
    ( cd "$DIR" && shasum -a 256 -c SHA256SUMS >/dev/null )
else
    echo "error: sha256sum or shasum is required" >&2
    exit 1
fi

count="$(awk 'NF >= 2 { n++ } END { print n + 0 }' "$SUMS")"
echo "OK: $count checksums verified in $SUMS"

if [ -n "$VERSION" ]; then
    required="
taskcode-v${VERSION}-x86_64-unknown-linux-gnu.tar.gz
taskcode-v${VERSION}-aarch64-unknown-linux-gnu.tar.gz
taskcode-v${VERSION}-x86_64-unknown-linux-musl.tar.gz
taskcode-v${VERSION}-aarch64-unknown-linux-musl.tar.gz
taskcode-v${VERSION}-x86_64-apple-darwin.tar.gz
taskcode-v${VERSION}-aarch64-apple-darwin.tar.gz
taskcode-v${VERSION}-x86_64-pc-windows-msvc.zip
taskcode-v${VERSION}-aarch64-pc-windows-msvc.zip
taskcode-v${VERSION}-universal-apple-darwin.pkg
taskcode-v${VERSION}-x86_64-pc-windows-msvc.msi
taskcode-v${VERSION}-aarch64-pc-windows-msvc.msi
taskcode.rb
taskcode.json
RealTask.Task-Code.yaml
"
    missing=0
    for asset in $required; do
        if [ ! -f "$DIR/$asset" ]; then
            echo "MISSING: $asset" >&2
            missing=1
        fi
    done
    if [ "$missing" -ne 0 ]; then
        echo "error: release $DIR is incomplete for v$VERSION" >&2
        exit 1
    fi
    echo "OK: all required artifacts present for v$VERSION"
fi

# Ensure every 64-character hex digest embedded in a manifest exists in SHA256SUMS.
for manifest in taskcode.rb taskcode.json RealTask.Task-Code.yaml; do
    [ -f "$DIR/$manifest" ] || continue
    digests="$(grep -oE '[0-9a-fA-F]{64}' "$DIR/$manifest" | sort -u || true)"
    while IFS= read -r digest; do
        [ -n "$digest" ] || continue
        if ! grep -qi "^$digest" "$SUMS"; then
            echo "error: $manifest references unknown checksum $digest" >&2
            exit 1
        fi
    done <<EOF
$digests
EOF
    echo "OK: $manifest checksums match SHA256SUMS"
done
