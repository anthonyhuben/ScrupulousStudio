#!/usr/bin/env bash
# Builds an RPM package for Linux.
#
# Usage:
#   packaging/build-rpm.sh [--no-build] [--target <triple>] [--arch <rpm-arch>]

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

TARGET=""
DO_BUILD=true
ARCH_OVERRIDE=false
TARGET_ARCH=""
HOST_OS="$(uname -s)"
case "$(uname -m)" in
    x86_64) ARCH="x86_64" ;;
    aarch64|arm64) ARCH="aarch64" ;;
    armv7l) ARCH="armv7hl" ;;
    i?86) ARCH="i686" ;;
    *) ARCH="$(uname -m)" ;;
esac

while [[ $# -gt 0 ]]; do
    case "$1" in
        --no-build)
            DO_BUILD=false
            shift
            ;;
        --target)
            if [[ $# -lt 2 ]]; then
                echo "Missing value for --target" >&2
                exit 1
            fi
            TARGET="$2"
            case "$TARGET" in
                *x86_64*) TARGET_ARCH="x86_64" ;;
                *aarch64*) TARGET_ARCH="aarch64" ;;
                *armv7*) TARGET_ARCH="armv7hl" ;;
                *i686*|*i586*) TARGET_ARCH="i686" ;;
                *riscv64*) TARGET_ARCH="riscv64" ;;
                *s390x*) TARGET_ARCH="s390x" ;;
                *powerpc64le*) TARGET_ARCH="ppc64le" ;;
            esac
            shift 2
            ;;
        --arch)
            if [[ $# -lt 2 ]]; then
                echo "Missing value for --arch" >&2
                exit 1
            fi
            ARCH="$2"
            ARCH_OVERRIDE=true
            shift 2
            ;;
        *)
            echo "Unknown option: $1" >&2
            exit 1
            ;;
    esac
done

if [[ -n "$TARGET" ]]; then
    if [[ "$TARGET" != *linux* ]]; then
        echo "RPM packages require a Linux Rust target; received '$TARGET'." >&2
        exit 1
    fi
    if [[ "$ARCH_OVERRIDE" == "false" ]]; then
        if [[ -z "$TARGET_ARCH" ]]; then
            echo "Cannot infer the RPM architecture from '$TARGET'; pass --arch explicitly." >&2
            exit 1
        fi
        ARCH="$TARGET_ARCH"
    fi
elif [[ "$HOST_OS" != "Linux" ]]; then
    echo "RPM packages require a Linux host or an explicit Linux --target." >&2
    exit 1
fi

if ! command -v rpmbuild >/dev/null 2>&1; then
    echo "rpmbuild is required to build an RPM (install the rpm build tools package)." >&2
    exit 1
fi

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
elif [[ -n "$TARGET" ]]; then
    BIN_DIR="$ROOT/target/$TARGET/release"
else
    BIN_DIR="$ROOT/target/release"
fi

for binary in Scrupulous scrupulous-studio-cli transcribe-cli; do
    if [[ ! -f "$BIN_DIR/$binary" ]]; then
        echo "Missing $BIN_DIR/$binary; build the desktop app or omit --no-build." >&2
        exit 1
    fi
done
for notice in transcribe.cpp-LICENSE transcribe.cpp-THIRD-PARTY-LICENSES.md; do
    if [[ ! -f "$BIN_DIR/$notice" ]]; then
        echo "Missing $BIN_DIR/$notice; rebuild the desktop app." >&2
        exit 1
    fi
done

mkdir -p "$DIST"
RPMBUILD_DIR="$DIST/rpmbuild-scrupulous-studio"
rm -rf "$RPMBUILD_DIR"
mkdir -p "$RPMBUILD_DIR/BUILD" "$RPMBUILD_DIR/BUILDROOT" \
    "$RPMBUILD_DIR/RPMS" "$RPMBUILD_DIR/SOURCES" "$RPMBUILD_DIR/SPECS" \
    "$RPMBUILD_DIR/SRPMS"

# Assemble the package's filesystem tree. The same layout works across RPM-based distributions.
PAYLOAD="$RPMBUILD_DIR/payload/root"
mkdir -p "$PAYLOAD/usr/bin" "$PAYLOAD/usr/share/applications" \
    "$PAYLOAD/usr/share/mime/packages" \
    "$PAYLOAD/usr/share/icons"
install -m 755 "$BIN_DIR/Scrupulous" "$PAYLOAD/usr/bin/scrupulous-studio"
install -m 755 "$BIN_DIR/scrupulous-studio-cli" "$PAYLOAD/usr/bin/scrupulous-studio-cli"
install -m 755 "$BIN_DIR/transcribe-cli" "$PAYLOAD/usr/bin/transcribe-cli"
mkdir -p "$PAYLOAD/usr/share/doc/$APP_NAME"
install -m 644 "$BIN_DIR/transcribe.cpp-LICENSE" "$BIN_DIR/transcribe.cpp-THIRD-PARTY-LICENSES.md" \
    "$PAYLOAD/usr/share/doc/$APP_NAME/"

cat <<EOF > "$PAYLOAD/usr/share/applications/$APP_ID.desktop"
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
chmod 644 "$PAYLOAD/usr/share/applications/$APP_ID.desktop"
install -m 644 "$ROOT/packaging/scrupulous-mime.xml" "$PAYLOAD/usr/share/mime/packages/scrupulous.xml"

if [[ -d "$ROOT/assets/app-icon/hicolor" ]]; then
    cp -R "$ROOT/assets/app-icon/hicolor" "$PAYLOAD/usr/share/icons/"
fi
cp "$ROOT/README.md" "$ROOT/LICENSE-MIT" "$ROOT/LICENSE-APACHE" "$RPMBUILD_DIR/payload/"
tar -czf "$RPMBUILD_DIR/SOURCES/$APP_NAME-$VERSION.tar.gz" \
    -C "$RPMBUILD_DIR/payload" root README.md LICENSE-MIT LICENSE-APACHE

cat <<EOF > "$RPMBUILD_DIR/SPECS/$APP_NAME.spec"
Name:           $APP_NAME
Version:        $VERSION
Release:        1%{?dist}
Summary:        Professional screenplay editor and production revisions studio
License:        MIT OR Apache-2.0
URL:            https://github.com/anthonyhuben/Scrupulous-Studio
Source0:        %{name}-%{version}.tar.gz
BuildArch:      $ARCH
Requires:       alsa-lib
Requires:       libX11
Requires:       libXcursor
Requires:       libXi
Requires:       libXrandr
Requires:       libxkbcommon

%description
$APP_DISPLAY_NAME is a native screenwriting and production application built in pure Rust.
It includes full writing and page views, index cards, a beat board, production
revisions, scene numbering, page locking, typewriter mode, and FDX/Fountain interchange.

%prep
%setup -q -c

%build

%install
mkdir -p %{buildroot}
cp -a root/. %{buildroot}/

%files
%{_bindir}/scrupulous-studio
%{_bindir}/scrupulous-studio-cli
%{_bindir}/transcribe-cli
%{_datadir}/applications/$APP_ID.desktop
%{_datadir}/mime/packages/scrupulous.xml
%{_datadir}/doc/$APP_NAME/transcribe.cpp-LICENSE
%{_datadir}/doc/$APP_NAME/transcribe.cpp-THIRD-PARTY-LICENSES.md
%{_datadir}/icons/hicolor/*/apps/$APP_ID.png
%{_datadir}/icons/hicolor/scalable/apps/$APP_ID.svg
%doc README.md
%license LICENSE-MIT LICENSE-APACHE

%changelog
* $(LC_ALL=C date -u '+%a %b %d %Y') Scrupulous-Studio <1820674+anthonyhuben@users.noreply.github.com> - $VERSION-1
- Initial RPM package
EOF

echo "==> Building RPM with rpmbuild..."
rpmbuild --define "_topdir $RPMBUILD_DIR" --define "_rpmdir $RPMBUILD_DIR/RPMS" \
    -bb "$RPMBUILD_DIR/SPECS/$APP_NAME.spec"

shopt -s nullglob
RPM_FILES=( "$RPMBUILD_DIR/RPMS/$ARCH/$APP_NAME-$VERSION-1"*.rpm )
shopt -u nullglob
if [[ ${#RPM_FILES[@]} -eq 0 ]]; then
    echo "rpmbuild completed but no RPM was found for architecture $ARCH." >&2
    exit 1
fi

for rpm_file in "${RPM_FILES[@]}"; do
    rpm_name=${rpm_file##*/}
    output_name="$APP_DISPLAY_NAME-${rpm_name#"$APP_NAME-"}"
    cp "$rpm_file" "$DIST/$output_name"
    echo "    Created: $DIST/$output_name"
done

rm -rf "$RPMBUILD_DIR"
echo "==> RPM packaging complete."
