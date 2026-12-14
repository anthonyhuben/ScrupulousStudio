#!/usr/bin/env bash
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
destination_dir="${1:-$repo_root/target/debug}"
build_root="$(mktemp -d "${TMPDIR:-/tmp}/scrupulous-transcription-engine.XXXXXX")"
trap 'rm -rf "$build_root"' EXIT

for command_name in git cmake; do
  if ! command -v "$command_name" >/dev/null 2>&1; then
    echo "Missing required command: $command_name" >&2
    exit 1
  fi
done

git clone --depth 1 https://github.com/handy-computer/transcribe.cpp.git "$build_root/source"
cmake -S "$build_root/source" -B "$build_root/build" -DCMAKE_BUILD_TYPE=Release
cmake --build "$build_root/build" --config Release --parallel --target transcribe-cli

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
