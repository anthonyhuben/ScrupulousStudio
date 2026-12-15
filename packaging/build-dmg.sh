#!/usr/bin/env bash
# Build unsigned Scrupulous.app disk images and a matching command-line archive.
#
# Usage: packaging/build-dmg.sh [--arm64 | --intel | --universal | --target TRIPLE] [--no-build]
# Requirements: macOS, Rust, lipo for universal packages, and hdiutil.

set -euo pipefail
# shellcheck source=common.sh
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"

APP_NAME="Scrupulous"
APP_ID="ai.storyteller.scrupulous-studio"
VERSION="$(scrupulous_version)"
SHORT_VERSION="${VERSION%%-*}"
MODE="both"
MODE_SET=0
TARGET=""
DO_BUILD=1

usage() { sed -n '2,5p' "$0"; }
while [[ $# -gt 0 ]]; do
    case "$1" in
        --no-build) DO_BUILD=0; shift ;;
        --arm64|--intel|--universal)
            [[ "$MODE_SET" == 0 ]] || { echo "Choose one architecture mode." >&2; exit 2; }
            MODE="${1#--}"
            MODE_SET=1
            shift
            ;;
        --target)
            [[ "$MODE_SET" == 0 && -n "${2:-}" ]] || { echo "--target needs a target triple and cannot be combined with another architecture mode." >&2; exit 2; }
            MODE="target"
            MODE_SET=1
            TARGET="$2"
            shift 2
            ;;
        -h|--help) usage; exit 0 ;;
        *) echo "Unknown argument: $1" >&2; usage >&2; exit 2 ;;
    esac
done

case "$MODE" in
    arm64) TARGETS=(aarch64-apple-darwin); PACKAGE_ARCHES=(arm64) ;;
    intel) TARGETS=(x86_64-apple-darwin); PACKAGE_ARCHES=(x86_64) ;;
    both) TARGETS=(aarch64-apple-darwin x86_64-apple-darwin); PACKAGE_ARCHES=(arm64 x86_64) ;;
    universal) TARGETS=(aarch64-apple-darwin x86_64-apple-darwin); PACKAGE_ARCHES=(universal) ;;
    target)
        [[ "$TARGET" == *-apple-darwin ]] || { echo "macOS packages require an Apple Darwin target; received '$TARGET'." >&2; exit 2; }
        TARGETS=("$TARGET")
        case "$TARGET" in
            aarch64-*|arm64-*) PACKAGE_ARCHES=(arm64) ;;
            x86_64-*) PACKAGE_ARCHES=(x86_64) ;;
            *) echo "Unsupported macOS architecture in target '$TARGET'." >&2; exit 2 ;;
        esac
        ;;
esac

if [[ "$(uname -s)" != Darwin ]]; then
    echo "The macOS bundle and DMG must be assembled on macOS." >&2
    exit 1
fi
command -v hdiutil >/dev/null || { echo "hdiutil is required to create a DMG." >&2; exit 1; }
command -v lipo >/dev/null || { echo "lipo is required to validate macOS binaries." >&2; exit 1; }
if [[ "$MODE" == universal ]]; then
    command -v lipo >/dev/null || { echo "lipo is required to create a universal package." >&2; exit 1; }
fi
if [[ ! "$SHORT_VERSION" =~ ^[0-9]+(\.[0-9]+){1,3}$ ]]; then
    echo "The macOS bundle version must contain numeric version components; got '$SHORT_VERSION'." >&2
    exit 1
fi

export MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-11.0}"
BUILD_SHA="${SCRUPULOUS_BUILD_SHA:-$(git -C "$ROOT" rev-parse HEAD 2>/dev/null || printf 'unknown')}"
WORK="$(mktemp -d "$TARGET_DIR/scrupulous-macos-package.XXXXXX")"
cleanup() { rm -rf "$WORK"; }
trap cleanup EXIT

build_target() {
    local target="$1"
    local cmake=""
    case "$(uname -m)" in
        arm64) [[ -x /opt/homebrew/bin/cmake ]] && cmake=/opt/homebrew/bin/cmake ;;
        x86_64) [[ -x /usr/local/bin/cmake ]] && cmake=/usr/local/bin/cmake ;;
    esac
    if [[ -n "$cmake" ]]; then
        (cd "$ROOT" && env "CMAKE_$target=$cmake" "CMAKE_${target//-/_}=$cmake" CMAKE="$cmake" \
            cargo build --locked --release -p scrupulous-studio -p scrupulous-studio-cli --target "$target")
    else
        scrupulous_build_release "$target"
    fi
}

echo "==> Packaging Scrupulous $VERSION for macOS (${PACKAGE_ARCHES[*]})"
if [[ "$DO_BUILD" == 1 ]]; then
    for target in "${TARGETS[@]}"; do
        build_target "$target"
    done
fi

BIN_DIRS=()
for target in "${TARGETS[@]}"; do
    bin_dir="$(scrupulous_target_dir "$target")"
    scrupulous_require_binaries "$bin_dir"
    case "$target" in
        aarch64-*|arm64-*) expected_arch=arm64 ;;
        x86_64-*) expected_arch=x86_64 ;;
    esac
    lipo -verify_arch "$expected_arch" "$bin_dir/Scrupulous"
    lipo -verify_arch "$expected_arch" "$bin_dir/scrupulous-studio-cli"
    BIN_DIRS+=("$bin_dir")
done

make_binary() {
    local binary="$1" output="$2"
    local inputs=()
    local bin_dir
    for bin_dir in "${BIN_DIRS[@]}"; do inputs+=("$bin_dir/$binary"); done
    if [[ ${#inputs[@]} -eq 1 ]]; then
        install -m 755 "${inputs[0]}" "$output"
    else
        lipo -create -output "$output" "${inputs[@]}"
        lipo -info "$output"
        lipo -verify_arch arm64 x86_64 "$output"
    fi
}

for PACKAGE_ARCH in "${PACKAGE_ARCHES[@]}"; do
    BUNDLE="$WORK/$APP_NAME-$PACKAGE_ARCH.app"
    CONTENTS="$BUNDLE/Contents"
    mkdir -p "$CONTENTS/MacOS" "$CONTENTS/Resources"
    make_binary Scrupulous "$CONTENTS/MacOS/$APP_NAME"
    install -m 644 "$ROOT/assets/app-icon/scrupulous.icns" "$CONTENTS/Resources/scrupulous.icns"
    scrupulous_copy_docs "$CONTENTS/Resources"
    cat > "$CONTENTS/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key><string>en</string>
  <key>CFBundleDisplayName</key><string>$APP_NAME</string>
  <key>CFBundleExecutable</key><string>$APP_NAME</string>
  <key>CFBundleIdentifier</key><string>$APP_ID</string>
  <key>CFBundleIconFile</key><string>scrupulous.icns</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleName</key><string>$APP_NAME</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$SHORT_VERSION</string>
  <key>CFBundleVersion</key><string>$SHORT_VERSION</string>
  <key>LSMinimumSystemVersion</key><string>$MACOSX_DEPLOYMENT_TARGET</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.productivity</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSSupportsAutomaticGraphicsSwitching</key><true/>
  <key>ScrupulousBuildCommit</key><string>$BUILD_SHA</string>
  <key>ScrupulousVersion</key><string>$VERSION</string>
  <key>CFBundleDocumentTypes</key>
  <array>
    <dict><key>CFBundleTypeName</key><string>Scrupulous Screenplay</string><key>CFBundleTypeExtensions</key><array><string>scrupulous</string></array><key>CFBundleTypeRole</key><string>Editor</string></dict>
    <dict><key>CFBundleTypeName</key><string>Scrupulous Pitch Deck</string><key>CFBundleTypeExtensions</key><array><string>scrupulous-deck</string></array><key>CFBundleTypeRole</key><string>Editor</string></dict>
    <dict><key>CFBundleTypeName</key><string>Scrupulous Storyboard</string><key>CFBundleTypeExtensions</key><array><string>scrupulous-board</string></array><key>CFBundleTypeRole</key><string>Editor</string></dict>
    <dict><key>CFBundleTypeName</key><string>Scrupulous Subtitle Track</string><key>CFBundleTypeExtensions</key><array><string>scrupulous-subs</string></array><key>CFBundleTypeRole</key><string>Editor</string></dict>
    <dict><key>CFBundleTypeName</key><string>Scrupulous Project Workspace</string><key>CFBundleTypeExtensions</key><array><string>scrupulous-project</string></array><key>CFBundleTypeRole</key><string>Editor</string></dict>
    <dict><key>CFBundleTypeName</key><string>Final Draft XML</string><key>CFBundleTypeExtensions</key><array><string>fdx</string></array><key>CFBundleTypeRole</key><string>Editor</string></dict>
    <dict><key>CFBundleTypeName</key><string>Fountain Screenplay</string><key>CFBundleTypeExtensions</key><array><string>fountain</string></array><key>CFBundleTypeRole</key><string>Editor</string></dict>
    <dict><key>CFBundleTypeName</key><string>Scruple Modern Screenplay</string><key>CFBundleTypeExtensions</key><array><string>scrupule</string></array><key>CFBundleTypeRole</key><string>Editor</string></dict>
  </array>
</dict>
</plist>
EOF
    printf 'APPL????' > "$CONTENTS/PkgInfo"
    plutil -lint "$CONTENTS/Info.plist"

    CLI_DIR="$WORK/scrupulous-studio-cli-$VERSION-macos-$PACKAGE_ARCH"
    mkdir -p "$CLI_DIR"
    make_binary scrupulous-studio-cli "$CLI_DIR/scrupulous-studio-cli"
    scrupulous_copy_docs "$CLI_DIR"
    CLI_ZIP="$DIST/scrupulous-studio-cli-$VERSION-macos-$PACKAGE_ARCH.zip"
    mkdir -p "$DIST"
    rm -f "$CLI_ZIP"
    ditto -c -k --norsrc --noextattr --keepParent "$CLI_DIR" "$CLI_ZIP"

    STAGE="$WORK/dmg-stage-$PACKAGE_ARCH"
    mkdir -p "$STAGE"
    ditto "$BUNDLE" "$STAGE/$APP_NAME.app"
    ln -s /Applications "$STAGE/Applications"
    DMG="$DIST/scrupulous-studio-$VERSION-macos-$PACKAGE_ARCH.dmg"
    rm -f "$DMG"
    ATTEMPT=1
    until hdiutil create -srcfolder "$STAGE" -volname "$APP_NAME" -fs HFS+ \
        -format UDZO -imagekey zlib-level=9 -ov "$DMG"; do
        if [[ "$ATTEMPT" -ge 4 ]]; then
            echo "hdiutil failed to create $DMG after $ATTEMPT attempts." >&2
            exit 1
        fi
        echo "hdiutil create failed (attempt $ATTEMPT of 4); retrying." >&2
        sleep $((ATTEMPT * 5))
        ATTEMPT=$((ATTEMPT + 1))
    done
    echo "    App bundle: $BUNDLE"
    echo "    Disk image: $DMG"
    echo "    CLI archive: $CLI_ZIP"
done
echo "==> macOS packaging complete (unsigned)."
