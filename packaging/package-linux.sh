#!/usr/bin/env bash
# Package Scrupulous for Linux from one shared installation tree.
#
# Usage: packaging/package-linux.sh [--formats "appimage flatpak deb rpm tar"]
#        [--target TRIPLE] [--arch ARCH] [--no-build]
#
# Default formats: deb rpm tar. See docs/releasing.md for the optional formats.

set -euo pipefail
# shellcheck source=common.sh
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"

APP_DISPLAY_NAME="Scrupulous"
TARGET=""
ARCH_OVERRIDE=""
FORMATS="deb rpm tar"
DO_BUILD=1

usage() {
    sed -n '2,7p' "$0"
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

if [[ -z "${FORMATS//[[:space:]]/}" ]]; then
    echo "Choose at least one Linux package format." >&2
    exit 2
fi
read -r -a REQUESTED_FORMATS <<< "${FORMATS//$'\n'/ }"
for format in "${REQUESTED_FORMATS[@]}"; do
    case "$format" in
        appimage|flatpak|deb|rpm|tar) ;;
        *) echo "Unsupported Linux package format '$format'." >&2; exit 2 ;;
    esac
done
has_format() { [[ " ${REQUESTED_FORMATS[*]} " == *" $1 "* ]]; }

if [[ -n "$TARGET" && ! "$TARGET" =~ ^[a-z0-9_]+-[a-z0-9_-]*linux(-[a-z0-9_]+)?$ ]]; then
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

require_tool() {
    command -v "$1" >/dev/null || { echo "$1 is required for $2." >&2; exit 1; }
}
require_tool python3 "binary validation"
if has_format deb; then require_tool dpkg-deb ".deb packages"; fi
if has_format rpm; then require_tool rpmbuild ".rpm packages"; fi
if has_format appimage || has_format flatpak; then
    if [[ "$(uname -s)" != Linux || "$ARCH" != "$(scrupulous_linux_arch)" ]]; then
        echo "AppImage and Flatpak packaging require a native Linux host for $ARCH." >&2
        exit 2
    fi
fi
if has_format appimage; then
    if [[ -z "${APPIMAGETOOL:-}" || -z "${APPIMAGE_RUNTIME_FILE:-}" ]]; then
        require_tool curl "downloading pinned AppImage tools"
        require_tool sha256sum "verifying pinned AppImage tools"
    fi
    require_tool desktop-file-validate "AppImages"
fi
if has_format flatpak; then
    require_tool flatpak "Flatpaks"
    require_tool flatpak-builder "Flatpaks"
fi

VERSION="$(scrupulous_version)"
BASE_NAME="$APP_NAME-$VERSION-linux-$ARCH"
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
    with path.open("rb") as binary:
        header = binary.read(20)
    if len(header) < 20 or header[:4] != b"\x7fELF" or header[5] not in (1, 2):
        raise SystemExit(f"{path} is not a valid ELF binary")
    endian = "<" if header[5] == 1 else ">"
    machine = struct.unpack(endian + "H", header[18:20])[0]
    actual = (machine, header[4], header[5])
    if actual != expected:
        raise SystemExit(f"{path} is ELF machine/class {actual}, expected {expected} ({arch})")
    print(f"    Validated {name}: {arch}")
PY

mkdir -p "$DIST"
WORK="$(mktemp -d "$DIST/.linux-package.XXXXXX")"
cleanup() { rm -rf "$WORK"; }
trap cleanup EXIT
STAGE="$WORK/root"
OUTPUT="$WORK/output"
mkdir "$OUTPUT"
mkdir -p "$STAGE/usr/bin" "$STAGE/usr/share/applications" \
    "$STAGE/usr/share/mime/packages" "$STAGE/usr/share/icons" \
    "$STAGE/usr/share/metainfo" "$STAGE/usr/share/doc/$APP_NAME"

install -m 755 "$BIN_DIR/Scrupulous" "$STAGE/usr/bin/$APP_NAME"
install -m 755 "$BIN_DIR/scrupulous-studio-cli" "$STAGE/usr/bin/scrupulous-studio-cli"
install -m 644 "$PACKAGING_DIR/linux/scrupulous.desktop" "$STAGE/usr/share/applications/$APP_ID.desktop"
install -m 644 "$ROOT/packaging/scrupulous-mime.xml" "$STAGE/usr/share/mime/packages/scrupulous.xml"
if [[ -d "$ROOT/assets/app-icon/hicolor" ]]; then
    cp -R "$ROOT/assets/app-icon/hicolor/." "$STAGE/usr/share/icons/hicolor/"
else
    echo "Linux icon assets are missing at assets/app-icon/hicolor." >&2
    exit 1
fi

export SOURCE_DATE_EPOCH="${SOURCE_DATE_EPOCH:-$(git -C "$ROOT" log -1 --format=%ct 2>/dev/null || date -u +%s)}"
RELEASE_DATE="$(python3 -c 'from datetime import datetime, timezone; import sys; print(datetime.fromtimestamp(int(sys.argv[1]), timezone.utc).date())' "$SOURCE_DATE_EPOCH")"
sed -e "s/@VERSION@/$VERSION/g" -e "s/@RELEASE_DATE@/$RELEASE_DATE/g" \
    "$PACKAGING_DIR/linux/scrupulous.metainfo.xml.in" > "$STAGE/usr/share/metainfo/$APP_ID.metainfo.xml"
scrupulous_copy_docs "$STAGE/usr/share/doc/$APP_NAME"
cat > "$STAGE/usr/share/doc/$APP_NAME/copyright" <<EOF
Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/
Upstream-Name: $APP_DISPLAY_NAME
Source: $REPOSITORY_URL

Files: *
Copyright: ${RELEASE_DATE%%-*} Scrupulous Studio contributors
License: MIT or Apache-2.0
 See the accompanying LICENSE-MIT and LICENSE-APACHE files.
EOF

if command -v desktop-file-validate >/dev/null 2>&1; then
    desktop-file-validate "$STAGE/usr/share/applications/$APP_ID.desktop"
fi
if command -v appstreamcli >/dev/null 2>&1; then
    appstreamcli validate --no-net --explain "$STAGE/usr/share/metainfo/$APP_ID.metainfo.xml"
fi

if has_format flatpak; then
    FLATHUB=https://dl.flathub.org/repo/flathub.flatpakrepo
    cp "$PACKAGING_DIR/linux/flatpak.yml" "$WORK/"
    # Flatpak only exports MIME metadata whose filename matches the application ID.
    mv "$STAGE/usr/share/mime/packages/scrupulous.xml" "$STAGE/usr/share/mime/packages/$APP_ID.xml"
    flatpak remote-add --user --if-not-exists flathub "$FLATHUB"
    flatpak-builder --user --install-deps-from=flathub --disable-rofiles-fuse \
        --default-branch=stable --repo="$WORK/repo" --state-dir="$WORK/flatpak-state" \
        "$WORK/flatpak-build" "$WORK/flatpak.yml"
    flatpak build-bundle --runtime-repo="$FLATHUB" "$WORK/repo" "$OUTPUT/$BASE_NAME.flatpak" "$APP_ID" stable
    mv "$STAGE/usr/share/mime/packages/$APP_ID.xml" "$STAGE/usr/share/mime/packages/scrupulous.xml"
    rm -rf "$WORK/repo" "$WORK/flatpak-state" "$WORK/flatpak-build"
fi

if has_format tar; then
    TAR_ROOT="$WORK/$BASE_NAME"
    mkdir -p "$TAR_ROOT"
    cp -R "$STAGE/usr" "$TAR_ROOT/usr"
    install -m 755 "$PACKAGING_DIR/linux/install.sh" "$TAR_ROOT/install.sh"
    cp "$ROOT/LICENSE-MIT" "$ROOT/LICENSE-APACHE" "$TAR_ROOT/"
    tar --sort=name --mtime="@$SOURCE_DATE_EPOCH" --owner=0 --group=0 --numeric-owner \
        -czf "$OUTPUT/$BASE_NAME.tar.gz" -C "$WORK" "$BASE_NAME"
    rm -rf "$TAR_ROOT"
fi

if has_format deb; then
    DEB_ARCH="$(scrupulous_deb_arch "$ARCH")"
    DEB_VERSION="$VERSION"
    if [[ "${VERSION%%+*}" == *-* ]]; then
        DEB_VERSION="${VERSION%%-*}~${VERSION#*-}"
    fi
    PKG_ROOT="$WORK/deb-root"
    mkdir -p "$PKG_ROOT/DEBIAN"
    cp -R "$STAGE/." "$PKG_ROOT/"
    INSTALLED_SIZE="$(du -sk "$PKG_ROOT" | awk '{print $1}')"
    cat > "$PKG_ROOT/DEBIAN/control" <<EOF
Package: $APP_NAME
Version: $DEB_VERSION
Section: editors
Priority: optional
Architecture: $DEB_ARCH
Depends: libc6, libasound2 | libasound2t64, libx11-6, libxcursor1, libxi6, libxrandr2, libxkbcommon0, libgl1, libwayland-client0, libfontconfig1
Installed-Size: $INSTALLED_SIZE
Maintainer: Scrupulous-Studio <1820674+anthonyhuben@users.noreply.github.com>
Homepage: $REPOSITORY_URL
Description: Professional screenplay editor and production revisions studio
 $APP_DISPLAY_NAME is a native screenwriting and production application built in Rust.
 It includes screenplay writing, story planning, revision tracking, and FDX/Fountain interchange.
EOF
    chmod 755 "$PKG_ROOT/DEBIAN"
    chmod 644 "$PKG_ROOT/DEBIAN/control"
    DEB_PATH="$OUTPUT/${APP_NAME}_${VERSION}_${DEB_ARCH}.deb"
    dpkg-deb --build --root-owner-group --uniform-compression -Zxz -z9 "$PKG_ROOT" "$DEB_PATH"
    rm -rf "$PKG_ROOT"
fi

if has_format rpm; then
    RPM_ARCH="$(scrupulous_rpm_arch "$ARCH")"
    RPM_VERSION="${VERSION%%+*}"
    RPM_VERSION="${RPM_VERSION%%-*}"
    RPM_RELEASE="1"
    if [[ "${VERSION%%+*}" == *-* ]]; then
        PRERELEASE="${VERSION%%+*}"
        PRERELEASE="${PRERELEASE#*-}"
        RPM_RELEASE="0.${PRERELEASE//-/.}.1"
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
URL:            $REPOSITORY_URL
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
    rpmbuild --target "$RPM_ARCH" --define "_topdir $RPM_TOP" --define "_rpmdir $RPM_TOP/RPMS" \
        -bb "$RPM_TOP/SPECS/$APP_NAME.spec"
    RPM_PATH="$(find "$RPM_TOP/RPMS" -type f -name "$APP_NAME-$RPM_VERSION-$RPM_RELEASE*.rpm" -print -quit)"
    [[ -n "$RPM_PATH" ]] || { echo "rpmbuild did not produce an RPM." >&2; exit 1; }
    FINAL_RPM="$OUTPUT/$APP_NAME-$VERSION-$RPM_ARCH.rpm"
    install -m 644 "$RPM_PATH" "$FINAL_RPM"
    rm -rf "$RPM_TOP"
fi

if has_format appimage; then
    install -m 755 "$PACKAGING_DIR/linux/AppRun" "$STAGE/AppRun"
    ln -s "usr/share/applications/$APP_ID.desktop" "$STAGE/$APP_ID.desktop"
    ln -s "usr/share/icons/hicolor/256x256/apps/$APP_ID.png" "$STAGE/$APP_ID.png"
    ln -s "$APP_ID.png" "$STAGE/.DirIcon"
    APPIMAGETOOL_VERSION=1.9.1
    APPIMAGE_RUNTIME_VERSION=20251108
    case "$ARCH" in
        x86_64)
            APPIMAGETOOL_SHA256=ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0
            APPIMAGE_RUNTIME_SHA256=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d
            ;;
        aarch64)
            APPIMAGETOOL_SHA256=f0837e7448a0c1e4e650a93bb3e85802546e60654ef287576f46c71c126a9158
            APPIMAGE_RUNTIME_SHA256=00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444
            ;;
        *) APPIMAGETOOL_SHA256='' APPIMAGE_RUNTIME_SHA256='' ;;
    esac
    fetch_pinned() {
        local url="$1" expected_sha="$2" target="$3"
        if [[ ! -x "$target" ]]; then
            rm -f "$target.download"
            curl --proto '=https' -fsSL --retry 3 -o "$target.download" "$url"
            printf '%s  %s\n' "$expected_sha" "$target.download" | sha256sum -c -
            chmod 755 "$target.download"
            mv "$target.download" "$target"
        fi
        printf '%s  %s\n' "$expected_sha" "$target" | sha256sum -c -
    }
    mkdir -p "$CARGO_TARGET_DIR"
    TOOL="${APPIMAGETOOL:-}"
    if [[ -z "$TOOL" ]]; then
        if [[ -z "$APPIMAGETOOL_SHA256" ]]; then
            echo "No pinned appimagetool for $ARCH; set APPIMAGETOOL to a compatible executable." >&2
            exit 2
        fi
        TOOL="$CARGO_TARGET_DIR/appimagetool-$APPIMAGETOOL_VERSION-$ARCH.AppImage"
        fetch_pinned "https://github.com/AppImage/appimagetool/releases/download/$APPIMAGETOOL_VERSION/appimagetool-$ARCH.AppImage" \
            "$APPIMAGETOOL_SHA256" "$TOOL"
    elif [[ "$TOOL" == */* ]]; then
        TOOL="$(cd "$(dirname "$TOOL")" && pwd)/$(basename "$TOOL")"
    else
        TOOL="$(command -v "$TOOL" || true)"
        [[ -n "$TOOL" ]] || { echo "APPIMAGETOOL executable was not found." >&2; exit 1; }
    fi
    RUNTIME="${APPIMAGE_RUNTIME_FILE:-}"
    if [[ -z "$RUNTIME" ]]; then
        if [[ -z "$APPIMAGE_RUNTIME_SHA256" ]]; then
            echo "No pinned AppImage runtime for $ARCH; set APPIMAGE_RUNTIME_FILE to a compatible runtime." >&2
            exit 2
        fi
        RUNTIME="$CARGO_TARGET_DIR/appimage-runtime-$APPIMAGE_RUNTIME_VERSION-$ARCH"
        fetch_pinned "https://github.com/AppImage/type2-runtime/releases/download/$APPIMAGE_RUNTIME_VERSION/runtime-$ARCH" \
            "$APPIMAGE_RUNTIME_SHA256" "$RUNTIME"
    elif [[ "$RUNTIME" != /* ]]; then
        RUNTIME="$PWD/$RUNTIME"
    fi
    [[ -x "$TOOL" ]] || { echo "AppImage tool is not executable: $TOOL" >&2; exit 1; }
    [[ -f "$RUNTIME" ]] || { echo "AppImage runtime file was not found: $RUNTIME" >&2; exit 1; }
    UPDATE_REPOSITORY="${SCRUPULOUS_UPDATE_REPOSITORY:-anthonyhuben/ScrupulousStudio}"
    if [[ ! "$UPDATE_REPOSITORY" =~ ^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$ ]]; then
        echo "SCRUPULOUS_UPDATE_REPOSITORY must be in OWNER/REPOSITORY form." >&2
        exit 2
    fi
    UPDATE="gh-releases-zsync|${UPDATE_REPOSITORY%/*}|${UPDATE_REPOSITORY#*/}|latest|$APP_NAME-*-linux-$ARCH.AppImage.zsync"
    APPIMAGE_ARGS=(--no-appstream --updateinformation "$UPDATE")
    (
        cd "$OUTPUT"
        ARCH="$ARCH" VERSION="$VERSION" APPIMAGE_EXTRACT_AND_RUN=1 \
            "$TOOL" "${APPIMAGE_ARGS[@]}" --runtime-file "$RUNTIME" "$STAGE" "$OUTPUT/$BASE_NAME.AppImage"
    )
    test -s "$OUTPUT/$BASE_NAME.AppImage"
    if command -v zsyncmake >/dev/null; then
        test -s "$OUTPUT/$BASE_NAME.AppImage.zsync"
    else
        echo "warning: zsyncmake is not installed; AppImage delta-update metadata was not created." >&2
    fi
fi

for artifact in "$OUTPUT/"*; do
    mv -f "$artifact" "$DIST/"
    echo "    $DIST/${artifact##*/}"
done
echo "==> Linux packaging complete."
