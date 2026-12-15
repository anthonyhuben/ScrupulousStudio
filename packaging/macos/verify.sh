#!/usr/bin/env bash
# Verify a Scrupulous DMG and, optionally, its matching CLI ZIP.
#
# Usage: packaging/macos/verify.sh [--notarized] <app.dmg> [cli.zip]

set -euo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PACKAGING_DIR="$(cd "$HERE/.." && pwd)"
# shellcheck source=../common.sh
. "$PACKAGING_DIR/common.sh"
# shellcheck source=common.sh
. "$HERE/common.sh"

NOTARIZED=0
if [[ "${1:-}" == --notarized ]]; then
    NOTARIZED=1
    shift
fi
if [[ $# -lt 1 || $# -gt 2 ]]; then
    sed -n '2,4p' "$0" >&2
    exit 2
fi
DMG="$1"
CLI_ZIP="${2:-}"
if [[ ! -f "$DMG" ]]; then echo "DMG does not exist: $DMG" >&2; exit 1; fi
if [[ -n "$CLI_ZIP" && ! -f "$CLI_ZIP" ]]; then echo "CLI ZIP does not exist: $CLI_ZIP" >&2; exit 1; fi
if [[ "$(uname -s)" != Darwin ]]; then
    echo "macOS artifacts must be verified on macOS." >&2
    exit 1
fi
for tool in codesign ditto hdiutil xattr; do
    command -v "$tool" >/dev/null 2>&1 || { echo "Required macOS verification tool not found: $tool" >&2; exit 1; }
done

WORK="$(mktemp -d "${TMPDIR:-/tmp}/scrupulous-macos-verify.XXXXXX")"
cleanup() { rm -rf "$WORK"; }
trap cleanup EXIT

echo "==> Checking disk image $(basename "$DMG")"
hdiutil verify "$DMG"
if codesign --display --verbose=2 "$DMG" >/dev/null 2>&1; then
    codesign --verify --strict --verbose=2 "$DMG"
fi
scrupulous_macos_verify_dmg_app "$DMG" "$WORK" "$NOTARIZED"
if [[ "$NOTARIZED" == 1 ]]; then
    xcrun stapler validate "$DMG"
    spctl --assess --type open --context context:primary-signature -vvv "$DMG"
fi

if [[ -n "$CLI_ZIP" ]]; then
    echo "==> Checking CLI archive $(basename "$CLI_ZIP")"
    mkdir -p "$WORK/cli"
    ditto -x -k "$CLI_ZIP" "$WORK/cli"
    CLI_BINARIES="$(find "$WORK/cli" -type f -name scrupulous-studio-cli -print)"
    if [[ -z "$CLI_BINARIES" || "$CLI_BINARIES" == *$'\n'* ]]; then
        echo "CLI archive must contain exactly one scrupulous-studio-cli executable." >&2
        exit 1
    fi
    [[ -x "$CLI_BINARIES" ]] || { echo "CLI executable is not marked executable." >&2; exit 1; }
    codesign --verify --strict --all-architectures --verbose=2 "$CLI_BINARIES"
fi
echo "==> macOS artifact verification passed."
