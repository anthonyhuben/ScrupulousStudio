#!/usr/bin/env bash
# Build, sign, and optionally notarize Scrupulous macOS release artifacts.
#
# Usage: packaging/build-dmg.sh [--arm64 | --intel | --universal | --all |
#                               --arch ARCH | --target TRIPLE] [--skip-build]
#                              [--sign-identity IDENTITY] [--notarize | --no-notarize]
# Default: separate Apple Silicon and Intel builds. --all also makes a universal build.
#
# Signing environment:
#   MACOS_SIGN_IDENTITY   Developer ID Application identity (default: - for ad-hoc signing)
#   MACOS_KEYCHAIN        Optional keychain containing the signing identity
# Notarization environment (all three required):
#   APPLE_ID, APPLE_PASSWORD (app-specific password), APPLE_TEAM_ID
# Complete credentials and a Developer ID identity enable notarization automatically. Use
# --notarize to require it or --no-notarize to disable it for a local build.

set -euo pipefail
# shellcheck source=common.sh
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"
# shellcheck source=macos/common.sh
. "$PACKAGING_DIR/macos/common.sh"

APP_DISPLAY_NAME=Scrupulous
MODE=both
MODE_SET=0
TARGET=""
DO_BUILD=1
NOTARIZE_REQUEST=auto
SIGN_IDENTITY="${MACOS_SIGN_IDENTITY:--}"
MACOS_KEYCHAIN="${MACOS_KEYCHAIN:-}"

usage() { sed -n '2,16p' "$0"; }

set_mode() {
    [[ "$MODE_SET" == 0 ]] || { echo "Choose one architecture mode." >&2; exit 2; }
    MODE="$1"
    MODE_SET=1
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --no-build|--skip-build) DO_BUILD=0; shift ;;
        --notarize) NOTARIZE_REQUEST=required; shift ;;
        --no-notarize) NOTARIZE_REQUEST=disabled; shift ;;
        --sign-identity)
            [[ -n "${2:-}" ]] || { echo "--sign-identity requires a name, SHA-1, or '-'." >&2; exit 2; }
            SIGN_IDENTITY="$2"
            shift 2
            ;;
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
for tool in lipo codesign ditto hdiutil plutil xattr; do
    command -v "$tool" >/dev/null 2>&1 || { echo "Required macOS packaging tool not found: $tool" >&2; exit 1; }
done
if [[ "$DO_BUILD" == 1 ]]; then
    command -v cargo >/dev/null 2>&1 || { echo "Required build tool not found: cargo" >&2; exit 1; }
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

HAS_APPLE_CREDENTIALS=1
if [[ -z "${APPLE_ID:-}" || -z "${APPLE_PASSWORD:-}" || -z "${APPLE_TEAM_ID:-}" ]]; then
    HAS_APPLE_CREDENTIALS=0
fi
NOTARIZE=0
case "$NOTARIZE_REQUEST" in
    required)
        [[ "$SIGN_IDENTITY" != "-" ]] || { echo "Notarization requires a Developer ID signing identity." >&2; exit 2; }
        [[ "$HAS_APPLE_CREDENTIALS" == 1 ]] || { echo "Notarization requires APPLE_ID, APPLE_PASSWORD, and APPLE_TEAM_ID." >&2; exit 2; }
        NOTARIZE=1
        ;;
    disabled) ;;
    auto)
        if [[ "$SIGN_IDENTITY" != "-" ]] && [[ "$HAS_APPLE_CREDENTIALS" == 1 ]]; then
            NOTARIZE=1
        elif [[ "$SIGN_IDENTITY" == "-" ]]; then
            echo "warning: macOS artifacts will be ad-hoc signed and are not notarized." >&2
        elif [[ "$HAS_APPLE_CREDENTIALS" == 0 ]]; then
            echo "warning: Apple notarization credentials are incomplete; artifacts will be signed but not notarized." >&2
        fi
        ;;
esac
export MACOS_SIGN_IDENTITY="$SIGN_IDENTITY"

mkdir -p "$DIST"
WORK="$(mktemp -d "$DIST/.macos-package.XXXXXX")"
cleanup() { rm -rf "$WORK"; }
trap cleanup EXIT
mkdir -p "$WORK/output" "$WORK/bin"

build_target() (
    local target="$1"
    scrupulous_build_release "$target"
)

echo "==> Packaging Scrupulous $VERSION for macOS (${PACKAGE_ARCHES[*]}); identity: $SIGN_IDENTITY; notarize: $NOTARIZE"
if [[ "$DO_BUILD" == 1 ]]; then
    for target in "${TARGETS[@]}"; do
        build_target "$target"
    done
fi

ARM_BIN=""
INTEL_BIN=""
for target in "${TARGETS[@]}"; do
    bin_dir="$(scrupulous_target_dir "$target")"
    scrupulous_require_binaries "$bin_dir"
    case "$target" in
        aarch64-*|arm64-*) expected_arch=arm64; ARM_BIN="$bin_dir" ;;
        x86_64-*) expected_arch=x86_64; INTEL_BIN="$bin_dir" ;;
    esac
    for binary in Scrupulous scrupulous-studio-cli; do
        [[ -x "$bin_dir/$binary" ]] || { echo "Release binary is not executable: $bin_dir/$binary" >&2; exit 1; }
        lipo -verify_arch "$expected_arch" "$bin_dir/$binary"
    done
done

make_binary() {
    local binary="$1" output="$2"
    case "$PACKAGE_ARCH" in
        arm64) install -m 755 "$ARM_BIN/$binary" "$output" ;;
        x86_64) install -m 755 "$INTEL_BIN/$binary" "$output" ;;
        universal)
            [[ -n "$ARM_BIN" && -n "$INTEL_BIN" ]] || { echo "Universal output requires both Apple Silicon and Intel binaries." >&2; return 1; }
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
    sed \
        -e "s|@VERSION@|$VERSION|g" \
        -e "s|@SHORT_VERSION@|$SHORT_VERSION|g" \
        -e "s|@BUILD_SHA@|$BUILD_SHA|g" \
        -e "s|@APP_ID@|$APP_ID|g" \
        -e "s|@MINIMUM_SYSTEM_VERSION@|$MACOSX_DEPLOYMENT_TARGET|g" \
        "$PACKAGING_DIR/macos/Info.plist.in" >"$CONTENTS/Info.plist"
    plutil -lint "$CONTENTS/Info.plist"
    printf 'APPL????' >"$CONTENTS/PkgInfo"

    # Remove Finder metadata, resource forks, and any other xattrs before codesign seals the bundle.
    xattr -cr "$BUNDLE"
    scrupulous_macos_sign --options runtime --entitlements "$PACKAGING_DIR/macos/entitlements.plist" \
        "$CONTENTS/MacOS/$APP_DISPLAY_NAME"
    scrupulous_macos_sign --options runtime --entitlements "$PACKAGING_DIR/macos/entitlements.plist" "$BUNDLE"
    codesign --verify --deep --strict --all-architectures --verbose=2 "$BUNDLE"

    if [[ "$NOTARIZE" == 1 ]]; then
        APP_SUBMISSION="$WORK/$APP_DISPLAY_NAME-notarize-$PACKAGE_ARCH.zip"
        ditto -c -k --keepParent "$BUNDLE" "$APP_SUBMISSION"
        scrupulous_macos_notarize "$APP_SUBMISSION"
        scrupulous_macos_stapler_retry staple "$BUNDLE"
        scrupulous_macos_stapler_retry validate "$BUNDLE"
        spctl --assess --type execute -vvv "$BUNDLE"
    fi

    CLI_DIR="$WORK/scrupulous-studio-cli-$VERSION-macos-$PACKAGE_ARCH"
    mkdir -p "$CLI_DIR"
    make_binary scrupulous-studio-cli "$CLI_DIR/scrupulous-studio-cli"
    scrupulous_macos_sign --options runtime "$CLI_DIR/scrupulous-studio-cli"
    codesign --verify --strict --all-architectures --verbose=2 "$CLI_DIR/scrupulous-studio-cli"
    scrupulous_copy_docs "$CLI_DIR"
    CLI_ZIP="$WORK/output/scrupulous-studio-cli-$VERSION-macos-$PACKAGE_ARCH.zip"
    ditto -c -k --norsrc --noextattr --keepParent "$CLI_DIR" "$CLI_ZIP"
    unzip -tq "$CLI_ZIP"
    if [[ "$NOTARIZE" == 1 ]]; then scrupulous_macos_notarize "$CLI_ZIP"; fi

    ln -s /Applications "$STAGE/Applications"
    DMG="$WORK/output/$APP_NAME-$VERSION-macos-$PACKAGE_ARCH.dmg"
    scrupulous_macos_hdiutil_retry create -srcfolder "$STAGE" -volname "$APP_DISPLAY_NAME" \
        -fs HFS+ -format UDZO -imagekey zlib-level=9 -ov "$DMG"
    hdiutil verify "$DMG"
    if [[ "$SIGN_IDENTITY" != "-" ]]; then
        scrupulous_macos_sign "$DMG"
        codesign --verify --strict --verbose=2 "$DMG"
    fi
    "$PACKAGING_DIR/macos/verify.sh" "$DMG" "$CLI_ZIP"

    if [[ "$NOTARIZE" == 1 ]]; then
        scrupulous_macos_notarize "$DMG"
        scrupulous_macos_stapler_retry staple "$DMG"
        scrupulous_macos_stapler_retry validate "$DMG"
        spctl --assess --type open --context context:primary-signature -vvv "$DMG"
        "$PACKAGING_DIR/macos/verify.sh" --notarized "$DMG" "$CLI_ZIP"
    fi
    rm -rf "$STAGE" "$CLI_DIR"
done

for artifact in "$WORK/output/"*; do
    mv -f "$artifact" "$DIST/"
    echo "    $DIST/${artifact##*/}"
done
echo "==> macOS packaging complete."
