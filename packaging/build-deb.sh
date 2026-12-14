#!/usr/bin/env bash
# packaging/build-deb.sh
# Builds a Debian package (.deb) and portable tarball (.tar.gz) for Linux.
#
# Usage:
#   packaging/build-deb.sh [--no-build] [--target <triple>]

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
DIST="$ROOT/dist"
APP_NAME="scrupulous-studio"
APP_DISPLAY_NAME="Scrupulous"
APP_ID="ai.storyteller.scrupulous-studio"

VERSION=$(grep -m 1 '^version = ' "$ROOT/Cargo.toml" | cut -d '"' -f 2)
if [[ -z "$VERSION" ]]; then
    VERSION="0.4.0"
fi

ARCH="amd64"
TARGET=""
DO_BUILD=true

while [[ $# -gt 0 ]]; do
    case "$1" in
        --no-build)
            DO_BUILD=false
            shift
            ;;
        --target)
            TARGET="$2"
            if [[ "$TARGET" == *"aarch64"* ]]; then
                ARCH="arm64"
            fi
            shift 2
            ;;
        --arch)
            ARCH="$2"
            shift 2
            ;;
        *)
            echo "Unknown option: $1" >&2
            exit 1
            ;;
    esac
done

echo "==> Packaging $APP_DISPLAY_NAME v$VERSION for Linux ($ARCH)"

if [[ "$DO_BUILD" == "true" ]]; then
    echo "==> Building release binaries..."
    if [[ -n "$TARGET" ]]; then
        cargo build --release --target "$TARGET" -p scrupulous-studio -p scrupulous-studio-cli
        BIN_DIR="$ROOT/target/$TARGET/release"
    else
        cargo build --release -p scrupulous-studio -p scrupulous-studio-cli
        BIN_DIR="$ROOT/target/release"
    fi
else
    if [[ -n "$TARGET" ]]; then
        BIN_DIR="$ROOT/target/$TARGET/release"
    else
        BIN_DIR="$ROOT/target/release"
    fi
fi

for binary in Scrupulous scrupulous-studio-cli transcribe-cli; do
    if [[ ! -f "$BIN_DIR/$binary" ]]; then
        echo "Missing $BIN_DIR/$binary; build the desktop app or omit --no-build." >&2
        exit 1
    fi
done

mkdir -p "$DIST"
PKG_DIR="$DIST/pkg-deb"
rm -rf "$PKG_DIR"

# Assemble filesystem tree
mkdir -p "$PKG_DIR/DEBIAN"
mkdir -p "$PKG_DIR/usr/bin"
mkdir -p "$PKG_DIR/usr/share/applications"
mkdir -p "$PKG_DIR/usr/share/mime/packages"
mkdir -p "$PKG_DIR/usr/share/doc/$APP_NAME"

# Binaries
if [[ -f "$BIN_DIR/Scrupulous" ]]; then
    cp "$BIN_DIR/Scrupulous" "$PKG_DIR/usr/bin/scrupulous-studio"
    chmod 755 "$PKG_DIR/usr/bin/scrupulous-studio"
fi
if [[ -f "$BIN_DIR/scrupulous-studio-cli" ]]; then
    cp "$BIN_DIR/scrupulous-studio-cli" "$PKG_DIR/usr/bin/"
    chmod 755 "$PKG_DIR/usr/bin/scrupulous-studio-cli"
fi
install -m 755 "$BIN_DIR/transcribe-cli" "$PKG_DIR/usr/bin/transcribe-cli"

# Desktop launcher entry
cat <<EOF > "$PKG_DIR/usr/share/applications/$APP_ID.desktop"
[Desktop Entry]
Name=$APP_DISPLAY_NAME
GenericName=Screenplay Editor
Comment=Professional screenwriting, story planning, and production revisions
Exec=scrupulous-studio %F
Icon=$APP_ID
Terminal=false
Type=Application
Categories=Office;WordProcessor;AudioVideo;
MimeType=application/x-scrupulous;application/x-scrupulous-deck;application/x-scrupulous-board;application/x-scrupulous-subs;application/x-scrupulous-project;application/x-scruple;text/x-fountain;application/xml;
StartupWMClass=scrupulous-studio
Keywords=screenplay;script;screenwriting;scruple;fountain;fdx;production;
EOF
chmod 644 "$PKG_DIR/usr/share/applications/$APP_ID.desktop"
install -m 644 "$ROOT/packaging/scrupulous-mime.xml" "$PKG_DIR/usr/share/mime/packages/scrupulous.xml"

# Icons
if [[ -d "$ROOT/assets/app-icon/hicolor" ]]; then
    cp -R "$ROOT/assets/app-icon/hicolor" "$PKG_DIR/usr/share/icons/"
fi

# Documentation & copyright
cat <<EOF > "$PKG_DIR/usr/share/doc/$APP_NAME/copyright"
Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/
Upstream-Name: $APP_DISPLAY_NAME
Source: https://github.com/anthonyhuben/Scrupulous-Studio

Files: *
Copyright: 2026 Scrupulous-Studio contributors
License: MIT or Apache-2.0
EOF
if [[ -f "$ROOT/README.md" ]]; then
    cp "$ROOT/README.md" "$PKG_DIR/usr/share/doc/$APP_NAME/"
fi
install -m 644 "$BIN_DIR/transcribe.cpp-LICENSE" "$PKG_DIR/usr/share/doc/$APP_NAME/"
install -m 644 "$BIN_DIR/transcribe.cpp-THIRD-PARTY-LICENSES.md" "$PKG_DIR/usr/share/doc/$APP_NAME/"

# Control file
INSTALLED_SIZE=$(du -sk "$PKG_DIR" | cut -f 1)
cat <<EOF > "$PKG_DIR/DEBIAN/control"
Package: $APP_NAME
Version: $VERSION
Section: editors
Priority: optional
Architecture: $ARCH
Depends: libc6, libasound2, libx11-6, libxcursor1, libxi6, libxrandr2, libxkbcommon0
Installed-Size: $INSTALLED_SIZE
Maintainer: Scrupulous-Studio <1820674+anthonyhuben@users.noreply.github.com>
Homepage: https://github.com/anthonyhuben/Scrupulous-Studio
Description: Professional screenplay editor and production revisions studio
 $APP_DISPLAY_NAME is a native screenwriting and production application built in pure Rust.
 Features full writing & page views, index cards, beat board, production revisions,
 scene numbering, page locking, typewriter mode, and native FDX/Fountain interchange.
EOF

# Build .deb
DEB_NAME="${APP_DISPLAY_NAME}_${VERSION}_${ARCH}.deb"
if command -v dpkg-deb >/dev/null 2>&1; then
    echo "==> Building Debian package with dpkg-deb..."
    dpkg-deb --build --root-owner-group "$PKG_DIR" "$DIST/$DEB_NAME"
    echo "    Created: $DIST/$DEB_NAME"
else
    echo "Notice: dpkg-deb not found. Creating portable tarball instead."
fi

# Always create portable .tar.gz for non-Debian distros
TAR_NAME="${APP_DISPLAY_NAME}-${VERSION}-linux-${ARCH}.tar.gz"
echo "==> Creating portable tarball $TAR_NAME..."
TAR_STAGING="$DIST/tar-staging/$APP_DISPLAY_NAME-$VERSION"
rm -rf "$DIST/tar-staging"
mkdir -p "$TAR_STAGING"

if [[ -f "$BIN_DIR/Scrupulous" ]]; then
    cp "$BIN_DIR/Scrupulous" "$TAR_STAGING/scrupulous-studio"
fi
if [[ -f "$BIN_DIR/scrupulous-studio-cli" ]]; then
    cp "$BIN_DIR/scrupulous-studio-cli" "$TAR_STAGING/"
fi
cp "$BIN_DIR/transcribe-cli" "$TAR_STAGING/"
cp "$BIN_DIR/transcribe.cpp-LICENSE" "$TAR_STAGING/"
cp "$BIN_DIR/transcribe.cpp-THIRD-PARTY-LICENSES.md" "$TAR_STAGING/"
if [[ -f "$ROOT/README.md" ]]; then
    cp "$ROOT/README.md" "$TAR_STAGING/"
fi
if [[ -f "$ROOT/LICENSE-MIT" ]]; then
    cp "$ROOT/LICENSE-MIT" "$TAR_STAGING/"
fi
if [[ -d "$ROOT/assets/app-icon" ]]; then
    mkdir -p "$TAR_STAGING/icons"
    cp "$ROOT/assets/app-icon/scrupulous-1024.png" "$TAR_STAGING/icons/"
fi

cat <<'INSTALL_EOF' > "$TAR_STAGING/install.sh"
#!/usr/bin/env bash
set -e
PREFIX="${PREFIX:-/usr/local}"
echo "Installing Scrupulous to $PREFIX/bin..."
sudo install -m 755 scrupulous-studio "$PREFIX/bin/"
if [ -f scrupulous-studio-cli ]; then
    sudo install -m 755 scrupulous-studio-cli "$PREFIX/bin/"
fi
sudo install -m 755 transcribe-cli "$PREFIX/bin/"
sudo install -d -m 755 "$PREFIX/share/doc/scrupulous-studio"
sudo install -m 644 transcribe.cpp-LICENSE transcribe.cpp-THIRD-PARTY-LICENSES.md "$PREFIX/share/doc/scrupulous-studio/"
echo "Done! You can run 'scrupulous-studio' from your terminal."
INSTALL_EOF
chmod +x "$TAR_STAGING/install.sh"

tar -czf "$DIST/$TAR_NAME" -C "$DIST/tar-staging" "$APP_DISPLAY_NAME-$VERSION"
rm -rf "$DIST/tar-staging" "$PKG_DIR"

echo "==> Linux packaging complete:"
echo "    Tarball: $DIST/$TAR_NAME"
if [[ -f "$DIST/$DEB_NAME" ]]; then
    echo "    Debian:  $DIST/$DEB_NAME"
fi
