#!/usr/bin/env bash
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
destination_dir="${1:-$repo_root/target/debug}"
target_triple="${2:-}"
cmake_bin="${CMAKE:-}"
if [[ -z "$cmake_bin" ]]; then
  case "$(uname -s):$(uname -m)" in
    Darwin:arm64)
      if [[ -x /opt/homebrew/bin/cmake ]]; then cmake_bin=/opt/homebrew/bin/cmake; fi
      ;;
    Darwin:x86_64)
      if [[ -x /usr/local/bin/cmake ]]; then cmake_bin=/usr/local/bin/cmake; fi
      ;;
  esac
fi
cmake_bin="${cmake_bin:-cmake}"
build_root="$(mktemp -d "${TMPDIR:-/tmp}/scrupulous-transcription-engine.XXXXXX")"
trap 'rm -rf "$build_root"' EXIT

for command_name in git; do
  if ! command -v "$command_name" >/dev/null 2>&1; then
    echo "Missing required command: $command_name" >&2
    exit 1
  fi
done
if ! command -v "$cmake_bin" >/dev/null 2>&1; then
  echo "Missing required command: $cmake_bin" >&2
  exit 1
fi

if [[ "$(uname -s)" == Darwin ]]; then
  if [[ -x /Library/Developer/CommandLineTools/usr/bin/clang ]]; then
    export CC="${CC:-/Library/Developer/CommandLineTools/usr/bin/clang}"
    export CXX="${CXX:-/Library/Developer/CommandLineTools/usr/bin/clang++}"
  fi
fi

git clone --depth 1 https://github.com/handy-computer/transcribe.cpp.git "$build_root/source"
osx_architecture=""
case "$target_triple" in
  aarch64-apple-darwin|arm64-apple-darwin)
    osx_architecture=arm64
    ;;
  x86_64-apple-darwin)
    osx_architecture=x86_64
    ;;
esac
if [[ -n "$osx_architecture" ]]; then
  "$cmake_bin" -S "$build_root/source" -B "$build_root/build" \
    -DCMAKE_BUILD_TYPE=Release -DCMAKE_OSX_ARCHITECTURES="$osx_architecture"
else
  "$cmake_bin" -S "$build_root/source" -B "$build_root/build" -DCMAKE_BUILD_TYPE=Release
fi
"$cmake_bin" --build "$build_root/build" --config Release --parallel --target transcribe-cli

engine="$(find "$build_root/build" -type f -name transcribe-cli -perm -111 -print -quit)"
if [[ -z "$engine" ]]; then
  echo "Could not find transcribe-cli in the build output." >&2
  exit 1
fi

mkdir -p "$destination_dir"
cp "$engine" "$destination_dir/transcribe-cli"
chmod +x "$destination_dir/transcribe-cli"
if [[ -f "$build_root/source/LICENSE" ]]; then
  cp "$build_root/source/LICENSE" "$destination_dir/transcribe.cpp-LICENSE"
fi
if [[ -f "$build_root/source/THIRD-PARTY-LICENSES.md" ]]; then
  cp "$build_root/source/THIRD-PARTY-LICENSES.md" "$destination_dir/transcribe.cpp-THIRD-PARTY-LICENSES.md"
fi
printf 'Transcription engine installed at %s/transcribe-cli\n' "$destination_dir"
