#!/usr/bin/env bash
# Shared helpers for Scrupulous release packaging.
# shellcheck disable=SC2034 # Variables are used by the scripts that source this file.

set -euo pipefail

PACKAGING_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$PACKAGING_DIR/.." && pwd)"
APP_NAME=scrupulous-studio
APP_ID=ai.storyteller.scrupulous-studio
REPOSITORY_URL=https://github.com/anthonyhuben/ScrupulousStudio
DIST="${DIST:-$ROOT/dist}"
if [[ "$DIST" != /* ]]; then
    DIST="$ROOT/$DIST"
fi
TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"
if [[ "$TARGET_DIR" != /* ]]; then
    TARGET_DIR="$ROOT/$TARGET_DIR"
fi
export CARGO_TARGET_DIR="$TARGET_DIR"

scrupulous_workspace_value() {
    local key="$1"
    awk -v key="$key" '
        /^[[:space:]]*\[workspace\.package\][[:space:]]*(#.*)?$/ { in_workspace_package = 1; next }
        /^[[:space:]]*\[/ { in_workspace_package = 0 }
        in_workspace_package && $0 ~ "^[[:space:]]*" key "[[:space:]]*=" {
            if (match($0, /"[^"]+"/)) {
                print substr($0, RSTART + 1, RLENGTH - 2)
                found = 1
                exit
            }
        }
        END { if (!found) exit 1 }
    ' "$ROOT/Cargo.toml" || {
        echo "Could not read [workspace.package] $key from $ROOT/Cargo.toml" >&2
        return 1
    }
}

scrupulous_version() {
    local version="${SCRUPULOUS_VERSION:-}"
    local pattern='^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z-]+(\.[0-9A-Za-z-]+)*)?(\+[0-9A-Za-z-]+(\.[0-9A-Za-z-]+)*)?$'
    if [[ -z "$version" ]]; then
        version="$(scrupulous_workspace_value version)" || return
    fi
    if [[ ! "$version" =~ $pattern ]]; then
        echo "Expected a Cargo version, got '$version'." >&2
        return 1
    fi
    printf '%s\n' "$version"
}

scrupulous_target_dir() {
    local target="${1:-}"
    if [[ -n "$target" ]]; then
        printf '%s/%s/release\n' "$TARGET_DIR" "$target"
    else
        printf '%s/release\n' "$TARGET_DIR"
    fi
}

scrupulous_build_release() (
    local target="${1:-}"
    local cmake="${2:-}"
    local args=(build --locked --release -p scrupulous-studio -p scrupulous-studio-cli)
    cd "$ROOT"
    if [[ -n "$target" ]]; then
        if command -v rustup >/dev/null 2>&1; then
            rustup target add "$target"
        fi
        args+=(--target "$target")
    fi
    if [[ -n "$cmake" ]]; then
        env "CMAKE=$cmake" "CMAKE_$target=$cmake" "CMAKE_${target//-/_}=$cmake" cargo "${args[@]}"
    else
        cargo "${args[@]}"
    fi
)

scrupulous_require_binaries() {
    local bin_dir="$1"
    local suffix="${2:-}"
    local binary
    for binary in "Scrupulous${suffix}" "scrupulous-studio-cli${suffix}"; do
        if [[ ! -f "$bin_dir/$binary" ]]; then
            echo "Missing release binary: $bin_dir/$binary" >&2
            echo "Build the release binaries first, or remove --no-build." >&2
            return 1
        fi
    done
}

scrupulous_copy_docs() {
    local destination="$1"
    mkdir -p "$destination"
    local file
    for file in README.md LICENSE-MIT LICENSE-APACHE; do
        if [[ ! -f "$ROOT/$file" ]]; then
            echo "Required release document is missing: $ROOT/$file" >&2
            return 1
        fi
        install -m 644 "$ROOT/$file" "$destination/$file"
    done
}

scrupulous_linux_arch() {
    local target="${1:-}"
    local arch="${2:-}"
    if [[ -n "$arch" ]]; then
        printf '%s\n' "$arch"
        return
    fi
    if [[ -n "$target" ]]; then
        case "$target" in
            x86_64-*) printf 'x86_64\n' ;;
            aarch64-*) printf 'aarch64\n' ;;
            riscv64*-*) printf 'riscv64\n' ;;
            armv7*-*) printf 'armv7hl\n' ;;
            i?86-*) printf 'i686\n' ;;
            ppc64le-*) printf 'ppc64le\n' ;;
            s390x-*) printf 's390x\n' ;;
            *) echo "Cannot infer package architecture from target '$target'; pass --arch." >&2; return 1 ;;
        esac
        return
    fi
    case "$(uname -m)" in
        x86_64) printf 'x86_64\n' ;;
        aarch64|arm64) printf 'aarch64\n' ;;
        riscv64) printf 'riscv64\n' ;;
        armv7l) printf 'armv7hl\n' ;;
        i?86) printf 'i686\n' ;;
        ppc64le) printf 'ppc64le\n' ;;
        s390x) printf 's390x\n' ;;
        *) echo "Unsupported host architecture '$(uname -m)'; pass --arch explicitly." >&2; return 1 ;;
    esac
}

scrupulous_deb_arch() {
    case "$1" in
        x86_64) printf 'amd64\n' ;;
        aarch64) printf 'arm64\n' ;;
        armv7hl) printf 'armhf\n' ;;
        i686) printf 'i386\n' ;;
        riscv64|ppc64le|s390x) printf '%s\n' "$1" ;;
        *) echo "Unsupported Debian architecture '$1'." >&2; return 1 ;;
    esac
}

scrupulous_rpm_arch() {
    case "$1" in
        amd64) printf 'x86_64\n' ;;
        arm64) printf 'aarch64\n' ;;
        armhf) printf 'armv7hl\n' ;;
        i386) printf 'i686\n' ;;
        x86_64|aarch64|armv7hl|i686|riscv64|ppc64le|s390x) printf '%s\n' "$1" ;;
        *) echo "Unsupported RPM architecture '$1'." >&2; return 1 ;;
    esac
}
