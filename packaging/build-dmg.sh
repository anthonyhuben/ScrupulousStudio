#!/usr/bin/env bash
# Build Scrupulous disk images and matching command-line archives on macOS.
#
# Usage: packaging/build-dmg.sh [--arm64 | --intel | --universal | --all |
#                               --arch ARCH | --target TRIPLE] [--no-build]
# Default: separate Apple Silicon and Intel builds. --all also makes a universal build.

set -euo pipefail
# shellcheck source=common.sh
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"

APP_DISPLAY_NAME=Scrupulous
MODE="both"
MODE_SET=0
TARGET=""
DO_BUILD=1

usage() { sed -n '2,6p' "$0"; }

set_mode() {
    [[ "$MODE_SET" == 0 ]] || { echo "Choose one architecture mode." >&2; exit 2; }
    MODE="$1"
    MODE_SET=1
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --no-build|--skip-build) DO_BUILD=0; shift ;;
        --arm64|--intel|--universal|--all)
            set_mode "${1#--}"
            shift
            ;;
        --arch)
            case "${2:-}" in
                arm64|aarch64) set_mode arm64 ;;
                intel|x86_64) set_mode intel ;;
                universal|all) set_mode "$2" ;;
                *) echo "--arch requires arm64, x86_64, universal, or all." >&2; exit 2 ;;
            esac
            shift 2
            ;;
        --target)
            [[ -n "${2:-}" ]] || { echo "--target requires a Rust target triple." >&2; exit 2; }
            set_mode target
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
    all) TARGETS=(aarch64-apple-darwin x86_64-apple-darwin); PACKAGE_ARCHES=(arm64 x86_64 universal) ;;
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
VERSION="$(scrupulous_version)"
SHORT_VERSION="${VERSION%%+*}"
SHORT_VERSION="${SHORT_VERSION%%-*}"
export MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-11.0}"
if [[ ! "$MACOSX_DEPLOYMENT_TARGET" =~ ^[0-9]+(\.[0-9]+){1,2}$ ]]; then
    echo "Invalid MACOSX_DEPLOYMENT_TARGET '$MACOSX_DEPLOYMENT_TARGET'." >&2
    exit 2
fi
BUILD_SHA="${SCRUPULOUS_BUILD_SHA:-$(git -C "$ROOT" rev-parse HEAD 2>/dev/null || printf 'unknown')}"
if [[ ! "$BUILD_SHA" =~ ^([[:xdigit:]]{7,64}|unknown)$ ]]; then
    echo "Expected SCRUPULOUS_BUILD_SHA to be a Git commit SHA." >&2
    exit 2
fi
mkdir -p "$DIST"
WORK="$(mktemp -d "$DIST/.macos-package.XXXXXX")"
cleanup() { rm -rf "$WORK"; }
trap cleanup EXIT
mkdir "$WORK/output"

build_target() (
    local target="$1"
    local cmake
    cmake="$(command -v cmake)" || { echo "CMake is required to build Scrupulous." >&2; exit 1; }
    scrupulous_build_release "$target" "$cmake"
)

echo "==> Packaging Scrupulous $VERSION for macOS (${PACKAGE_ARCHES[*]})"
if [[ "$DO_BUILD" == 1 ]]; then
    for target in "${TARGETS[@]}"; do
        build_target "$target"
    done
fi

for target in "${TARGETS[@]}"; do
    bin_dir="$(scrupulous_target_dir "$target")"
    scrupulous_require_binaries "$bin_dir"
    case "$target" in
        aarch64-*|arm64-*) expected_arch=arm64 ;;
        x86_64-*) expected_arch=x86_64 ;;
    esac
    lipo -verify_arch "$expected_arch" "$bin_dir/Scrupulous"
    lipo -verify_arch "$expected_arch" "$bin_dir/scrupulous-studio-cli"
    case "$expected_arch" in
        arm64) ARM_BIN="$bin_dir" ;;
        x86_64) INTEL_BIN="$bin_dir" ;;
    esac
done

make_binary() {
    local binary="$1" output="$2"
    case "$PACKAGE_ARCH" in
        arm64) install -m 755 "$ARM_BIN/$binary" "$output" ;;
        x86_64) install -m 755 "$INTEL_BIN/$binary" "$output" ;;
        universal)
            lipo -create -output "$output" "$ARM_BIN/$binary" "$INTEL_BIN/$binary"
            lipo -verify_arch arm64 x86_64 "$output"
            chmod 755 "$output"
            ;;
    esac
}

for PACKAGE_ARCH in "${PACKAGE_ARCHES[@]}"; do
    STAGE="$WORK/dmg-stage-$PACKAGE_ARCH"
    BUNDLE="$STAGE/$APP_DISPLAY_NAME.app"
    CONTENTS="$BUNDLE/Contents"
    mkdir -p "$CONTENTS/MacOS" "$CONTENTS/Resources"
    make_binary Scrupulous "$CONTENTS/MacOS/$APP_DISPLAY_NAME"
    install -m 644 "$ROOT/assets/app-icon/scrupulous.icns" "$CONTENTS/Resources/scrupulous.icns"
    scrupulous_copy_docs "$CONTENTS/Resources"
    cat > "$CONTENTS/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key><string>en</string>
  <key>CFBundleDisplayName</key><string>$APP_DISPLAY_NAME</string>
  <key>CFBundleExecutable</key><string>$APP_DISPLAY_NAME</string>
  <key>CFBundleIdentifier</key><string>$APP_ID</string>
  <key>CFBundleIconFile</key><string>scrupulous.icns</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleName</key><string>$APP_DISPLAY_NAME</string>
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
    # Seal the bundle for Apple Silicon with the local ad hoc identity.
    codesign --force --sign - "$BUNDLE"
    codesign --verify --strict --all-architectures "$BUNDLE"

    CLI_DIR="$WORK/scrupulous-studio-cli-$VERSION-macos-$PACKAGE_ARCH"
    mkdir -p "$CLI_DIR"
    make_binary scrupulous-studio-cli "$CLI_DIR/scrupulous-studio-cli"
    codesign --force --sign - "$CLI_DIR/scrupulous-studio-cli"
    codesign --verify --strict --all-architectures "$CLI_DIR/scrupulous-studio-cli"
    scrupulous_copy_docs "$CLI_DIR"
    CLI_ZIP="$WORK/output/scrupulous-studio-cli-$VERSION-macos-$PACKAGE_ARCH.zip"
    ditto -c -k --norsrc --noextattr --keepParent "$CLI_DIR" "$CLI_ZIP"
    unzip -tq "$CLI_ZIP"

    ln -s /Applications "$STAGE/Applications"
    DMG="$WORK/output/$APP_NAME-$VERSION-macos-$PACKAGE_ARCH.dmg"
    ATTEMPT=1
    until hdiutil create -srcfolder "$STAGE" -volname "$APP_DISPLAY_NAME" -fs HFS+ \
        -format UDZO -imagekey zlib-level=9 -ov "$DMG"; do
        if [[ "$ATTEMPT" -ge 4 ]]; then
            echo "hdiutil failed to create $DMG after $ATTEMPT attempts." >&2
            exit 1
        fi
        echo "hdiutil create failed (attempt $ATTEMPT of 4); retrying." >&2
        sleep $((ATTEMPT * 5))
        ATTEMPT=$((ATTEMPT + 1))
    done
    hdiutil verify "$DMG"
    rm -rf "$STAGE" "$CLI_DIR"
done
for artifact in "$WORK/output/"*; do
    mv -f "$artifact" "$DIST/"
    echo "    $DIST/${artifact##*/}"
done
echo "==> macOS packaging complete."
