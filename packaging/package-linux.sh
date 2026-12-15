#!/usr/bin/env bash
# Stage and package Scrupulous for Linux as .deb, .rpm, and portable FHS tar.gz.
#
# Usage: packaging/package-linux.sh [--formats "deb rpm tar"] [--target TRIPLE]
#        [--arch ARCH] [--no-build]
#
# Requires Cargo. Debian/RPM formats also require dpkg-deb/rpmbuild respectively.

set -euo pipefail
# shellcheck source=common.sh
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"

APP_NAME="scrupulous-studio"
APP_DISPLAY_NAME="Scrupulous"
APP_ID="ai.storyteller.scrupulous-studio"
VERSION="$(scrupulous_version)"
TARGET=""
ARCH_OVERRIDE=""
FORMATS="deb rpm tar"
DO_BUILD=1

usage() {
    sed -n '2,9p' "$0"
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --no-build|--skip-build) DO_BUILD=0; shift ;;
        --formats)
            [[ -n "${2:-}" ]] || { echo "--formats requires a value" >&2; exit 2; }
            FORMATS="${2//,/ }"
            shift 2
            ;;
        --target)
            [[ -n "${2:-}" ]] || { echo "--target requires a Rust target triple" >&2; exit 2; }
            TARGET="$2"
            shift 2
            ;;
        --arch)
            [[ -n "${2:-}" ]] || { echo "--arch requires a package architecture" >&2; exit 2; }
            ARCH_OVERRIDE="$2"
            shift 2
            ;;
        -h|--help) usage; exit 0 ;;
        *) echo "Unknown argument: $1" >&2; usage >&2; exit 2 ;;
    esac
done

declare -A REQUESTED_FORMATS=()
for format in $FORMATS; do
    case "$format" in
        deb|rpm|tar) REQUESTED_FORMATS["$format"]=1 ;;
        *) echo "Unsupported Linux package format '$format' (choose deb, rpm, and/or tar)." >&2; exit 2 ;;
    esac
done
if [[ ${#REQUESTED_FORMATS[@]} -eq 0 ]]; then
    echo "Choose at least one Linux package format." >&2
    exit 2
fi
has_format() { [[ -n "${REQUESTED_FORMATS[$1]:-}" ]]; }

if [[ -n "$TARGET" && "$TARGET" != *linux* ]]; then
    echo "Linux packages require a Linux Rust target; received '$TARGET'." >&2
    exit 2
fi
if [[ -n "$TARGET" ]]; then
    TARGET_ARCH="$(scrupulous_linux_arch "$TARGET")"
else
    TARGET_ARCH="$(scrupulous_linux_arch)"
fi
if [[ -n "$ARCH_OVERRIDE" ]]; then
    case "$ARCH_OVERRIDE" in
        amd64|x86_64) ARCH="x86_64" ;;
        arm64|aarch64) ARCH="aarch64" ;;
        armhf|armv7hl) ARCH="armv7hl" ;;
        i386|i686) ARCH="i686" ;;
        riscv64|ppc64le|s390x) ARCH="$ARCH_OVERRIDE" ;;
        *) echo "Unsupported package architecture '$ARCH_OVERRIDE'." >&2; exit 2 ;;
    esac
    if [[ "$ARCH" != "$TARGET_ARCH" ]]; then
        echo "Package architecture '$ARCH_OVERRIDE' does not match binary target '$TARGET_ARCH'. Pass a matching --target." >&2
        exit 2
    fi
else
    ARCH="$TARGET_ARCH"
fi

BIN_DIR="$(scrupulous_target_dir "$TARGET")"
echo "==> Packaging $APP_DISPLAY_NAME $VERSION for Linux ($ARCH): $FORMATS"
if [[ "$DO_BUILD" == 1 ]]; then
    scrupulous_build_release "$TARGET"
fi
scrupulous_require_binaries "$BIN_DIR"
python3 - "$BIN_DIR" "$ARCH" <<'PY'
import pathlib
import struct
import sys

bin_dir = pathlib.Path(sys.argv[1])
arch = sys.argv[2]
expected = {
    "x86_64": (62, 2, 1),
    "aarch64": (183, 2, 1),
    "riscv64": (243, 2, 1),
    "armv7hl": (40, 1, 1),
    "i686": (3, 1, 1),
    "ppc64le": (21, 2, 1),
    "s390x": (22, 2, 2),
}[arch]
for name in ("Scrupulous", "scrupulous-studio-cli"):
    path = bin_dir / name
    header = path.read_bytes()[:20]
    if len(header) < 20 or header[:4] != b"\x7fELF" or header[5] not in (1, 2):
        raise SystemExit(f"{path} is not a valid ELF binary")
    endian = "<" if header[5] == 1 else ">"
    machine = struct.unpack(endian + "H", header[18:20])[0]
    actual = (machine, header[4], header[5])
    if actual != expected:
        raise SystemExit(f"{path} is ELF machine/class {actual}, expected {expected} ({arch})")
    print(f"    Validated {name}: {arch}")
PY

if has_format deb; then command -v dpkg-deb >/dev/null || { echo "dpkg-deb is required for .deb packages." >&2; exit 1; }; fi
if has_format rpm; then command -v rpmbuild >/dev/null || { echo "rpmbuild is required for .rpm packages." >&2; exit 1; }; fi

mkdir -p "$DIST" "$TARGET_DIR"
WORK="$(mktemp -d "$TARGET_DIR/scrupulous-linux-package.XXXXXX")"
cleanup() { rm -rf "$WORK"; }
trap cleanup EXIT
STAGE="$WORK/root"
mkdir -p "$STAGE/usr/bin" "$STAGE/usr/share/applications" \
    "$STAGE/usr/share/mime/packages" "$STAGE/usr/share/icons" \
    "$STAGE/usr/share/metainfo" "$STAGE/usr/share/doc/$APP_NAME"

install -m 755 "$BIN_DIR/Scrupulous" "$STAGE/usr/bin/$APP_NAME"
install -m 755 "$BIN_DIR/scrupulous-studio-cli" "$STAGE/usr/bin/scrupulous-studio-cli"
cat > "$STAGE/usr/share/applications/$APP_ID.desktop" <<EOF
[Desktop Entry]
Name=$APP_DISPLAY_NAME
GenericName=Screenplay Editor
Comment=Professional screenwriting, story planning, and production revisions
Exec=$APP_NAME %F
Icon=$APP_ID
Terminal=false
Type=Application
Categories=Office;WordProcessor;AudioVideo;
MimeType=application/x-scrupulous;application/x-scrupulous-deck;application/x-scrupulous-board;application/x-scrupulous-subs;application/x-scrupulous-project;application/x-scruple;text/x-fountain;application/xml;
StartupWMClass=scrupulous-studio
Keywords=screenplay;script;screenwriting;scruple;fountain;fdx;production;
EOF
install -m 644 "$ROOT/packaging/scrupulous-mime.xml" "$STAGE/usr/share/mime/packages/scrupulous.xml"
if [[ -d "$ROOT/assets/app-icon/hicolor" ]]; then
    cp -R "$ROOT/assets/app-icon/hicolor/." "$STAGE/usr/share/icons/hicolor/"
else
    echo "Linux icon assets are missing at assets/app-icon/hicolor." >&2
    exit 1
fi

BUILD_EPOCH="${SOURCE_DATE_EPOCH:-$(git -C "$ROOT" log -1 --format=%ct 2>/dev/null || printf '0')}"
RELEASE_DATE="$(date -u -d "@$BUILD_EPOCH" '+%Y-%m-%d' 2>/dev/null || date -u '+%Y-%m-%d')"
cat > "$STAGE/usr/share/metainfo/$APP_ID.metainfo.xml" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<component type="desktop-application">
  <id>$APP_ID</id>
  <metadata_license>CC0-1.0</metadata_license>
  <project_license>MIT OR Apache-2.0</project_license>
  <name>$APP_DISPLAY_NAME</name>
  <summary>Professional screenwriting and production studio</summary>
  <developer id="ai.storyteller">
    <name>Scrupulous Studio contributors</name>
  </developer>
  <description>
    <p>A native screenwriting application for writing, story planning, and production revisions.</p>
  </description>
  <launchable type="desktop-id">$APP_ID.desktop</launchable>
  <icon type="stock">$APP_ID</icon>
  <url type="homepage">https://github.com/anthonyhuben/Scrupulous-Studio</url>
  <categories><category>Office</category><category>WordProcessor</category></categories>
  <keywords>
    <keyword>screenplay</keyword>
    <keyword>screenwriting</keyword>
    <keyword>script</keyword>
    <keyword>fountain</keyword>
    <keyword>production</keyword>
  </keywords>
  <provides>
    <binary>$APP_NAME</binary>
    <mediatype>application/x-scrupulous</mediatype>
    <mediatype>application/x-scrupulous-deck</mediatype>
    <mediatype>application/x-scrupulous-board</mediatype>
    <mediatype>application/x-scrupulous-subs</mediatype>
    <mediatype>application/x-scrupulous-project</mediatype>
    <mediatype>application/x-scruple</mediatype>
  </provides>
  <content_rating type="oars-1.1"/>
  <releases>
    <release version="$VERSION" date="$RELEASE_DATE"/>
  </releases>
</component>
EOF
scrupulous_copy_docs "$STAGE/usr/share/doc/$APP_NAME"
cat > "$STAGE/usr/share/doc/$APP_NAME/copyright" <<EOF
Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/
Upstream-Name: $APP_DISPLAY_NAME
Source: https://github.com/anthonyhuben/Scrupulous-Studio

Files: *
Copyright: $(date -u -d "@$BUILD_EPOCH" '+%Y') Scrupulous-Studio contributors
License: MIT or Apache-2.0
 See the accompanying LICENSE-MIT and LICENSE-APACHE files.
EOF

if command -v desktop-file-validate >/dev/null 2>&1; then
    desktop-file-validate "$STAGE/usr/share/applications/$APP_ID.desktop"
fi
if command -v appstreamcli >/dev/null 2>&1; then
    appstreamcli validate --no-net --explain "$STAGE/usr/share/metainfo/$APP_ID.metainfo.xml"
fi

if has_format tar; then
    TAR_ROOT="$WORK/$APP_NAME-$VERSION-linux-$ARCH"
    mkdir -p "$TAR_ROOT"
    cp -R "$STAGE/usr" "$TAR_ROOT/usr"
    cat > "$TAR_ROOT/install.sh" <<'INSTALL_EOF'
#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PREFIX="${PREFIX:-/usr/local}"
DESTDIR="${DESTDIR:-}"
PREFIX="${PREFIX%/}"
install -D -m 755 "$ROOT/usr/bin/scrupulous-studio" "$DESTDIR$PREFIX/bin/scrupulous-studio"
install -D -m 755 "$ROOT/usr/bin/scrupulous-studio-cli" "$DESTDIR$PREFIX/bin/scrupulous-studio-cli"
install -D -m 644 "$ROOT/usr/share/applications/ai.storyteller.scrupulous-studio.desktop" \
    "$DESTDIR$PREFIX/share/applications/ai.storyteller.scrupulous-studio.desktop"
install -D -m 644 "$ROOT/usr/share/mime/packages/scrupulous.xml" "$DESTDIR$PREFIX/share/mime/packages/scrupulous.xml"
install -D -m 644 "$ROOT/usr/share/metainfo/ai.storyteller.scrupulous-studio.metainfo.xml" \
    "$DESTDIR$PREFIX/share/metainfo/ai.storyteller.scrupulous-studio.metainfo.xml"
install -D -m 644 "$ROOT/usr/share/doc/scrupulous-studio/README.md" "$DESTDIR$PREFIX/share/doc/scrupulous-studio/README.md"
install -D -m 644 "$ROOT/usr/share/doc/scrupulous-studio/LICENSE-MIT" "$DESTDIR$PREFIX/share/doc/scrupulous-studio/LICENSE-MIT"
install -D -m 644 "$ROOT/usr/share/doc/scrupulous-studio/LICENSE-APACHE" "$DESTDIR$PREFIX/share/doc/scrupulous-studio/LICENSE-APACHE"
mkdir -p "$DESTDIR$PREFIX/share/icons"
cp -R "$ROOT/usr/share/icons/hicolor" "$DESTDIR$PREFIX/share/icons/"
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$DESTDIR$PREFIX/share/applications" || true
fi
if command -v update-mime-database >/dev/null 2>&1; then
    update-mime-database "$DESTDIR$PREFIX/share/mime" || true
fi
printf 'Scrupulous installed under %s\n' "$DESTDIR$PREFIX"
INSTALL_EOF
    chmod 755 "$TAR_ROOT/install.sh"
    cp "$ROOT/LICENSE-MIT" "$ROOT/LICENSE-APACHE" "$TAR_ROOT/"
    TAR_PATH="$DIST/$APP_NAME-$VERSION-linux-$ARCH.tar.gz"
    tar --sort=name --mtime="@$BUILD_EPOCH" --owner=0 --group=0 --numeric-owner \
        -czf "$TAR_PATH" -C "$WORK" "$APP_NAME-$VERSION-linux-$ARCH"
    echo "    Tarball: $TAR_PATH"
fi

if has_format deb; then
    DEB_ARCH="$(scrupulous_deb_arch "$ARCH")"
    PKG_ROOT="$WORK/deb-root"
    mkdir -p "$PKG_ROOT/DEBIAN"
    cp -R "$STAGE/." "$PKG_ROOT/"
    INSTALLED_SIZE="$(du -sk "$PKG_ROOT" | awk '{print $1}')"
    cat > "$PKG_ROOT/DEBIAN/control" <<EOF
Package: $APP_NAME
Version: $VERSION
Section: editors
Priority: optional
Architecture: $DEB_ARCH
Depends: libc6, libasound2 | libasound2t64, libx11-6, libxcursor1, libxi6, libxrandr2, libxkbcommon0, libgl1, libwayland-client0, libfontconfig1
Installed-Size: $INSTALLED_SIZE
Maintainer: Scrupulous-Studio <1820674+anthonyhuben@users.noreply.github.com>
Homepage: https://github.com/anthonyhuben/Scrupulous-Studio
Description: Professional screenplay editor and production revisions studio
 $APP_DISPLAY_NAME is a native screenwriting and production application built in Rust.
 It includes screenplay writing, story planning, revision tracking, and FDX/Fountain interchange.
EOF
    chmod 755 "$PKG_ROOT/DEBIAN"
    chmod 644 "$PKG_ROOT/DEBIAN/control"
    DEB_PATH="$DIST/${APP_NAME}_${VERSION}_${DEB_ARCH}.deb"
    dpkg-deb --build --root-owner-group --uniform-compression --compression-level=9 "$PKG_ROOT" "$DEB_PATH"
    echo "    Debian:  $DEB_PATH"
fi

if has_format rpm; then
    RPM_ARCH="$(scrupulous_rpm_arch "$ARCH")"
    RPM_VERSION="${VERSION%%-*}"
    RPM_RELEASE="1"
    if [[ "$RPM_VERSION" != "$VERSION" ]]; then
        RPM_RELEASE="0.${VERSION#*-}.1"
    fi
    RPM_TOP="$WORK/rpmbuild"
    mkdir -p "$RPM_TOP/BUILD" "$RPM_TOP/BUILDROOT" "$RPM_TOP/RPMS" \
        "$RPM_TOP/SOURCES" "$RPM_TOP/SPECS" "$RPM_TOP/SRPMS"
    # %setup expects the archive's top-level directory to match RPM's sanitized version.
    mkdir -p "$RPM_TOP/SOURCES/$APP_NAME-$RPM_VERSION"
    cp -R "$STAGE/." "$RPM_TOP/SOURCES/$APP_NAME-$RPM_VERSION/"
    tar -czf "$RPM_TOP/SOURCES/$APP_NAME-$VERSION.tar.gz" \
        -C "$RPM_TOP/SOURCES" "$APP_NAME-$RPM_VERSION"
    cat > "$RPM_TOP/SPECS/$APP_NAME.spec" <<EOF
Name:           $APP_NAME
Version:        $RPM_VERSION
Release:        $RPM_RELEASE%{?dist}
Summary:        Professional screenplay editor and production revisions studio
License:        MIT OR Apache-2.0
URL:            https://github.com/anthonyhuben/Scrupulous-Studio
Source0:        %{name}-$VERSION.tar.gz
BuildArch:      $RPM_ARCH
Requires:       glibc, alsa-lib, libX11, libXcursor, libXi, libXrandr, libxkbcommon, mesa-libGL, fontconfig

%description
$APP_DISPLAY_NAME is a native screenwriting and production application for writing,
story planning, production revisions, and FDX/Fountain interchange.

%prep
%setup -q

%build

%install
mkdir -p %{buildroot}
cp -a ./. %{buildroot}/

%files
%{_bindir}/scrupulous-studio
%{_bindir}/scrupulous-studio-cli
%{_datadir}/applications/$APP_ID.desktop
%{_datadir}/mime/packages/scrupulous.xml
%{_datadir}/metainfo/$APP_ID.metainfo.xml
%{_datadir}/icons/hicolor/
%{_datadir}/doc/$APP_NAME/
EOF
    rpmbuild --define "_topdir $RPM_TOP" --define "_rpmdir $RPM_TOP/RPMS" \
        -bb "$RPM_TOP/SPECS/$APP_NAME.spec"
    RPM_PATH="$(find "$RPM_TOP/RPMS" -type f -name "$APP_NAME-$RPM_VERSION-$RPM_RELEASE*.rpm" -print -quit)"
    [[ -n "$RPM_PATH" ]] || { echo "rpmbuild did not produce an RPM." >&2; exit 1; }
    FINAL_RPM="$DIST/$APP_NAME-$VERSION-$RPM_ARCH.rpm"
    install -m 644 "$RPM_PATH" "$FINAL_RPM"
    echo "    RPM:     $FINAL_RPM"
fi

echo "==> Linux packaging complete."
