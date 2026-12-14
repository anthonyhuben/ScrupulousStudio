#!/usr/bin/env bash
# packaging/build-dmg.sh
# Builds architecture-specific release app bundles and distributable .dmg installers for macOS.
#
# Requirements: macOS with Xcode command line tools (hdiutil, codesign).
# Usage:
#   packaging/build-dmg.sh [--arm64 | --intel | --universal | --target <triple>] [--no-build]

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
DIST="$ROOT/dist"
APP_NAME="Scrupulous"
APP_ID="ai.storyteller.scrupulous-studio"

VERSION=$(grep -m 1 '^version = ' "$ROOT/Cargo.toml" | cut -d '"' -f 2)
if [[ -z "$VERSION" ]]; then
    VERSION="0.4.0"
fi

DO_BUILD=true
BUILD_MODE="both"
TARGET=""

while [[ $# -gt 0 ]]; do
    case "$1" in
        --no-build)
            DO_BUILD=false
            shift
            ;;
        --arm64|--intel|--universal)
            if [[ "$BUILD_MODE" != "both" ]]; then
                echo "Choose only one of --arm64, --intel, --universal, or --target." >&2
                exit 1
            fi
            BUILD_MODE="${1#--}"
            shift
            ;;
        --target)
            if [[ "$BUILD_MODE" != "both" ]]; then
                echo "Choose only one of --arm64, --intel, --universal, or --target." >&2
                exit 1
            fi
            if [[ $# -lt 2 || -z "$2" ]]; then
                echo "Error: --target requires a Rust target triple." >&2
                exit 1
            fi
            BUILD_MODE="target"
            TARGET="$2"
            shift 2
            ;;
        *)
            echo "Unknown option: $1" >&2
            exit 1
            ;;
    esac
done

echo "==> Packaging $APP_NAME v$VERSION for macOS"

if [[ "$BUILD_MODE" == "universal" ]] && ! command -v lipo >/dev/null 2>&1; then
    echo "Error: lipo is required to create a universal macOS binary." >&2
    exit 1
fi

build_target() {
    local target="$1"
    local cmake=""
    case "$(uname -m)" in
        arm64)
            if [[ -x /opt/homebrew/bin/cmake ]]; then
                cmake="/opt/homebrew/bin/cmake"
            fi
            ;;
        x86_64)
            if [[ -x /usr/local/bin/cmake ]]; then
                cmake="/usr/local/bin/cmake"
            fi
            ;;
    esac

    if [[ -n "$cmake" ]]; then
        # Run CMake natively so xcrun loads the host architecture's libraries.
        env \
            "CMAKE_${target}=$cmake" \
            "CMAKE_${target//-/_}=$cmake" \
            "CMAKE=$cmake" \
            cargo build --release --target "$target" -p scrupulous-studio -p scrupulous-studio-cli
    else
        cargo build --release --target "$target" -p scrupulous-studio -p scrupulous-studio-cli
    fi
}

if [[ "$DO_BUILD" == "true" ]]; then
    echo "==> Building release binaries..."
    case "$BUILD_MODE" in
        both)
            build_target "aarch64-apple-darwin"
            build_target "x86_64-apple-darwin"
            ;;
        arm64)
            build_target "aarch64-apple-darwin"
            ;;
        intel)
            build_target "x86_64-apple-darwin"
            ;;
        target)
            build_target "$TARGET"
            ;;
        universal)
            build_target "aarch64-apple-darwin"
            build_target "x86_64-apple-darwin"
            ;;
    esac
fi

find_app_binary() {
    local bin_dir="$1"
    if [[ -f "$bin_dir/$APP_NAME" ]]; then
        echo "$bin_dir/$APP_NAME"
    else
        echo "Error: app binary not found in $bin_dir" >&2
        return 1
    fi
}

target_arch_label() {
    case "$1" in
        aarch64-*|arm64-*) echo "arm64" ;;
        x86_64-*) echo "x86_64" ;;
        *) echo "$1" | tr '/ ' '--' ;;
    esac
}

case "$BUILD_MODE" in
    both) PACKAGE_ARCHES=("arm64" "x86_64") ;;
    arm64) PACKAGE_ARCHES=("arm64") ;;
    intel) PACKAGE_ARCHES=("x86_64") ;;
    target) PACKAGE_ARCHES=("$(target_arch_label "$TARGET")") ;;
    universal) PACKAGE_ARCHES=("universal") ;;
esac

for PACKAGE_ARCH in "${PACKAGE_ARCHES[@]}"; do
    BUNDLE="$DIST/$APP_NAME-$PACKAGE_ARCH.app"
    STAGING="$DIST/dmg-staging-$PACKAGE_ARCH"

    case "$BUILD_MODE" in
        both)
            if [[ "$PACKAGE_ARCH" == "arm64" ]]; then
                SRC_BIN="$(find_app_binary "$ROOT/target/aarch64-apple-darwin/release")"
                ENGINE_BIN="$ROOT/target/aarch64-apple-darwin/release/transcribe-cli"
            else
                SRC_BIN="$(find_app_binary "$ROOT/target/x86_64-apple-darwin/release")"
                ENGINE_BIN="$ROOT/target/x86_64-apple-darwin/release/transcribe-cli"
            fi
            ;;
        arm64)
            SRC_BIN="$(find_app_binary "$ROOT/target/aarch64-apple-darwin/release")"
            ENGINE_BIN="$ROOT/target/aarch64-apple-darwin/release/transcribe-cli"
            ;;
        intel)
            SRC_BIN="$(find_app_binary "$ROOT/target/x86_64-apple-darwin/release")"
            ENGINE_BIN="$ROOT/target/x86_64-apple-darwin/release/transcribe-cli"
            ;;
        target)
            SRC_BIN="$(find_app_binary "$ROOT/target/$TARGET/release")"
            ENGINE_BIN="$ROOT/target/$TARGET/release/transcribe-cli"
            ;;
        universal)
            ARM_BIN="$(find_app_binary "$ROOT/target/aarch64-apple-darwin/release")"
            INTEL_BIN="$(find_app_binary "$ROOT/target/x86_64-apple-darwin/release")"
            ARM_ENGINE="$ROOT/target/aarch64-apple-darwin/release/transcribe-cli"
            INTEL_ENGINE="$ROOT/target/x86_64-apple-darwin/release/transcribe-cli"
            ;;
    esac

    echo "==> Assembling $BUNDLE..."
    rm -rf "$BUNDLE"
    mkdir -p "$BUNDLE/Contents/MacOS" "$BUNDLE/Contents/Resources"

    if [[ "$BUILD_MODE" == "universal" ]]; then
        echo "==> Combining Apple Silicon and Intel binaries..."
        lipo -create "$ARM_BIN" "$INTEL_BIN" -output "$BUNDLE/Contents/MacOS/$APP_NAME"
        mkdir -p "$BUNDLE/Contents/Resources/binaries"
        lipo -create "$ARM_ENGINE" "$INTEL_ENGINE" -output "$BUNDLE/Contents/Resources/binaries/transcribe-cli"
        cp "$ROOT/target/aarch64-apple-darwin/release/transcribe.cpp-LICENSE" \
            "$ROOT/target/aarch64-apple-darwin/release/transcribe.cpp-THIRD-PARTY-LICENSES.md" \
            "$BUNDLE/Contents/Resources/binaries/"
    else
        cp "$SRC_BIN" "$BUNDLE/Contents/MacOS/$APP_NAME"
        if [[ ! -f "$ENGINE_BIN" ]]; then
            echo "Missing $ENGINE_BIN; build the desktop app or omit --no-build." >&2
            exit 1
        fi
        mkdir -p "$BUNDLE/Contents/Resources/binaries"
        cp "$ENGINE_BIN" "$BUNDLE/Contents/Resources/binaries/transcribe-cli"
        cp "$(dirname "$ENGINE_BIN")/transcribe.cpp-LICENSE" \
            "$(dirname "$ENGINE_BIN")/transcribe.cpp-THIRD-PARTY-LICENSES.md" \
            "$BUNDLE/Contents/Resources/binaries/"
    fi
    chmod +x "$BUNDLE/Contents/Resources/binaries/transcribe-cli"
    chmod +x "$BUNDLE/Contents/MacOS/$APP_NAME"

    if [[ -f "$ROOT/assets/app-icon/scrupulous.icns" ]]; then
        cp "$ROOT/assets/app-icon/scrupulous.icns" "$BUNDLE/Contents/Resources/scrupulous.icns"
    fi

cat <<EOF > "$BUNDLE/Contents/Info.plist"
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleDisplayName</key>
	<string>$APP_NAME</string>
	<key>CFBundleExecutable</key>
	<string>$APP_NAME</string>
	<key>CFBundleIdentifier</key>
	<string>$APP_ID</string>
	<key>CFBundleName</key>
	<string>$APP_NAME</string>
	<key>CFBundlePackageType</key>
	<string>APPL</string>
	<key>CFBundleShortVersionString</key>
	<string>$VERSION</string>
	<key>CFBundleVersion</key>
	<string>$VERSION</string>
	<key>CFBundleIconFile</key>
	<string>scrupulous.icns</string>
	<key>NSHighResolutionCapable</key>
	<true/>
	<key>NSSupportsAutomaticGraphicsSwitching</key>
	<true/>
	<key>CFBundleDocumentTypes</key>
	<array>
		<dict>
			<key>CFBundleTypeName</key>
			<string>Scrupulous Screenplay</string>
			<key>CFBundleTypeExtensions</key>
			<array>
				<string>scrupulous</string>
			</array>
			<key>CFBundleTypeRole</key>
			<string>Editor</string>
		</dict>
		<dict>
			<key>CFBundleTypeName</key>
			<string>Scrupulous Pitch Deck</string>
			<key>CFBundleTypeExtensions</key>
			<array>
				<string>scrupulous-deck</string>
			</array>
			<key>CFBundleTypeRole</key>
			<string>Editor</string>
		</dict>
		<dict>
			<key>CFBundleTypeName</key>
			<string>Scrupulous Storyboard</string>
			<key>CFBundleTypeExtensions</key>
			<array>
				<string>scrupulous-board</string>
			</array>
			<key>CFBundleTypeRole</key>
			<string>Editor</string>
		</dict>
		<dict>
			<key>CFBundleTypeName</key>
			<string>Scrupulous Subtitle Track</string>
			<key>CFBundleTypeExtensions</key>
			<array>
				<string>scrupulous-subs</string>
			</array>
			<key>CFBundleTypeRole</key>
			<string>Editor</string>
		</dict>
		<dict>
			<key>CFBundleTypeName</key>
			<string>Scrupulous Project Workspace</string>
			<key>CFBundleTypeExtensions</key>
			<array>
				<string>scrupulous-project</string>
			</array>
			<key>CFBundleTypeRole</key>
			<string>Editor</string>
		</dict>
		<dict>
			<key>CFBundleTypeName</key>
			<string>Final Draft XML</string>
			<key>CFBundleTypeExtensions</key>
			<array>
				<string>fdx</string>
			</array>
			<key>CFBundleTypeRole</key>
			<string>Editor</string>
		</dict>
		<dict>
			<key>CFBundleTypeName</key>
			<string>Fountain Screenplay</string>
			<key>CFBundleTypeExtensions</key>
			<array>
				<string>fountain</string>
			</array>
			<key>CFBundleTypeRole</key>
			<string>Editor</string>
		</dict>
		<dict>
			<key>CFBundleTypeName</key>
			<string>Scruple Modern Screenplay (.scrupule)</string>
			<key>CFBundleTypeExtensions</key>
			<array>
				<string>scrupule</string>
			</array>
			<key>CFBundleTypeRole</key>
			<string>Editor</string>
		</dict>
	</array>
</dict>
</plist>
EOF

# Ad-hoc code sign bundle
    if command -v codesign >/dev/null 2>&1; then
        echo "==> Ad-hoc signing $BUNDLE..."
        codesign --force --deep --sign - "$BUNDLE"
    fi

    echo "==> Creating $PACKAGE_ARCH DMG installer..."
    rm -rf "$STAGING"
    mkdir -p "$STAGING"

    cp -R "$BUNDLE" "$STAGING/$APP_NAME.app"
    ln -s /Applications "$STAGING/Applications"

    DMG_NAME="$APP_NAME-$VERSION-macOS-$PACKAGE_ARCH.dmg"
    DMG_PATH="$DIST/$DMG_NAME"
    rm -f "$DMG_PATH"

    hdiutil create -volname "$APP_NAME" -format UDZO -srcfolder "$STAGING" "$DMG_PATH"

    rm -rf "$STAGING"

    echo "==> Successfully created:"
    echo "    App Bundle: $BUNDLE"
    echo "    DMG:        $DMG_PATH"
done
