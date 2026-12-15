#!/usr/bin/env bash
# Build a relocatable /usr/local archive for OpenBSD/amd64.
#
# Usage: packaging/package-openbsd.sh [--arch amd64] [--no-build]
# Output: $DIST/scrupulous-studio-<version>-openbsd-amd64.tar.gz
# Build on OpenBSD 8.0 or newer. OpenBSD's base X11 and OpenGL libraries are used at runtime.

set -euo pipefail
# shellcheck source=common.sh
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"

APP_DISPLAY_NAME=Scrupulous
ARCH=amd64
DO_BUILD=1

usage() { sed -n '2,6p' "$0"; }

while [[ $# -gt 0 ]]; do
    case "$1" in
        --no-build|--skip-build) DO_BUILD=0; shift ;;
        --arch)
            case "${2:-}" in
                amd64|x86_64) ARCH=amd64 ;;
                *) echo "OpenBSD packages currently support amd64; received '${2:-}'." >&2; exit 2 ;;
            esac
            shift 2
            ;;
        -h|--help) usage; exit 0 ;;
        *) echo "Unknown argument: $1" >&2; usage >&2; exit 2 ;;
    esac
done

VERSION="$(scrupulous_version)"
TARGET=x86_64-unknown-openbsd
BASE_NAME="$APP_NAME-$VERSION-openbsd-$ARCH"
BIN_DIR="$(scrupulous_target_dir "$TARGET")"

if [[ "$DO_BUILD" == 1 ]]; then
    if [[ "$(uname -s)" != OpenBSD ]]; then
        echo "Build OpenBSD binaries on an OpenBSD host; use --no-build to package existing binaries elsewhere." >&2
        exit 2
    fi
    case "$(uname -m)" in
        amd64|x86_64) ;;
        *) echo "Building OpenBSD amd64 packages requires an amd64 host; received '$(uname -m)'." >&2; exit 2 ;;
    esac
fi

command -v python3 >/dev/null || { echo "python3 is required to validate OpenBSD ELF binaries." >&2; exit 1; }
command -v tar >/dev/null || { echo "tar is required to create the OpenBSD archive." >&2; exit 1; }

echo "==> Packaging $APP_DISPLAY_NAME $VERSION for OpenBSD/$ARCH"
if [[ "$DO_BUILD" == 1 ]]; then
    scrupulous_build_release "$TARGET"
fi
scrupulous_require_binaries "$BIN_DIR"

# Reject a mislabeled Linux/FreeBSD binary before copying it into the OpenBSD archive.
python3 - "$BIN_DIR" <<'PY'
import pathlib
import struct
import sys

bin_dir = pathlib.Path(sys.argv[1])
for name in ("Scrupulous", "scrupulous-studio-cli"):
    path = bin_dir / name
    with path.open("rb") as binary:
        header = binary.read(20)
    if len(header) < 20 or header[:4] != b"\x7fELF":
        raise SystemExit(f"{path} is not a valid ELF binary")
    if header[4] != 2 or header[5] != 1 or header[6] != 1 or header[7] != 12:
        raise SystemExit(f"{path} must be a little-endian 64-bit OpenBSD ELF executable")
    machine = struct.unpack("<H", header[18:20])[0]
    if machine != 62:
        raise SystemExit(f"{path} is ELF machine {machine}, expected amd64 (62)")
    print(f"    Validated {name}: OpenBSD/amd64")
PY

umask 022
mkdir -p "$DIST"
WORK="$(mktemp -d "$DIST/.openbsd-package.XXXXXX")"
cleanup() { rm -rf "$WORK"; }
trap cleanup EXIT
STAGE="$WORK/$BASE_NAME"
PREFIX="$STAGE/usr/local"
DOCS="$PREFIX/share/doc/$APP_NAME"
mkdir -p "$PREFIX/bin" "$PREFIX/share/applications" "$PREFIX/share/mime/packages" \
    "$PREFIX/share/icons" "$PREFIX/share/metainfo" "$DOCS"

install -m 755 "$BIN_DIR/Scrupulous" "$PREFIX/bin/scrupulous-studio"
install -m 755 "$BIN_DIR/scrupulous-studio-cli" "$PREFIX/bin/scrupulous-studio-cli"
install -m 644 "$PACKAGING_DIR/linux/scrupulous.desktop" "$PREFIX/share/applications/$APP_ID.desktop"
install -m 644 "$PACKAGING_DIR/scrupulous-mime.xml" "$PREFIX/share/mime/packages/scrupulous.xml"
[[ -d "$ROOT/assets/app-icon/hicolor" ]] || { echo "Linux hicolor icon assets are missing." >&2; exit 1; }
cp -R "$ROOT/assets/app-icon/hicolor" "$PREFIX/share/icons/"

SOURCE_DATE_EPOCH="${SOURCE_DATE_EPOCH:-$(git -C "$ROOT" log -1 --format=%ct 2>/dev/null || date -u +%s)}"
RELEASE_DATE="$(python3 -c 'from datetime import datetime, timezone; import sys; print(datetime.fromtimestamp(int(sys.argv[1]), timezone.utc).date())' "$SOURCE_DATE_EPOCH")"
sed -e "s/@VERSION@/$VERSION/g" -e "s/@RELEASE_DATE@/$RELEASE_DATE/g" \
    "$PACKAGING_DIR/linux/scrupulous.metainfo.xml.in" > "$PREFIX/share/metainfo/$APP_ID.metainfo.xml"
scrupulous_copy_docs "$DOCS"
BUILD_SHA="${SCRUPULOUS_BUILD_SHA:-$(git -C "$ROOT" rev-parse HEAD 2>/dev/null || printf 'unknown')}"
BUILD_DATE="${SCRUPULOUS_BUILD_DATE:-$RELEASE_DATE}"
cat > "$DOCS/BUILDINFO.txt" <<EOF
Application: $APP_DISPLAY_NAME
Version: $VERSION
Platform: OpenBSD $ARCH
Rust target: $TARGET
Source commit: $BUILD_SHA
Build date: $BUILD_DATE
EOF
cat > "$STAGE/INSTALL-OPENBSD.txt" <<EOF
Scrupulous $VERSION for OpenBSD/$ARCH

This archive installs into /usr/local. Install it with:

  doas tar -xzf $BASE_NAME.tar.gz -C / --strip-components=1

Launch the desktop application with scrupulous-studio or the command-line
interface with scrupulous-studio-cli. The OpenBSD base X11 and OpenGL
components must be installed for the desktop application.

The current OpenBSD audio backend has no output device, so soundscapes and
typewriter sounds are unavailable. The rest of the application and CLI work
without an audio device.

To remove this installation, delete the files listed under usr/local in the
archive. This archive does not overwrite user documents or settings.
EOF

if command -v desktop-file-validate >/dev/null 2>&1; then
    desktop-file-validate "$PREFIX/share/applications/$APP_ID.desktop"
fi
if command -v appstreamcli >/dev/null 2>&1; then
    appstreamcli validate --no-net --explain "$PREFIX/share/metainfo/$APP_ID.metainfo.xml"
fi

ARCHIVE="$WORK/$BASE_NAME.tar.gz"
tar -czf "$ARCHIVE" -C "$WORK" "$BASE_NAME"
gzip -t "$ARCHIVE"
tar -tzf "$ARCHIVE" | grep -Fqx "$BASE_NAME/usr/local/bin/scrupulous-studio"
tar -tzf "$ARCHIVE" | grep -Fqx "$BASE_NAME/usr/local/bin/scrupulous-studio-cli"
tar -tzf "$ARCHIVE" | grep -Fqx "$BASE_NAME/INSTALL-OPENBSD.txt"

if [[ "$(uname -s)" == OpenBSD && "$(uname -m)" == amd64 ]]; then
    CLI_VERSION="$("$PREFIX/bin/scrupulous-studio-cli" --version)"
    [[ "$CLI_VERSION" == "Scrupulous $VERSION" ]] || {
        echo "CLI reported '$CLI_VERSION', expected 'Scrupulous $VERSION'." >&2
        exit 1
    }
fi

mv -f "$ARCHIVE" "$DIST/$BASE_NAME.tar.gz"
echo "    OpenBSD archive: $DIST/$BASE_NAME.tar.gz"
echo "==> OpenBSD packaging complete."
