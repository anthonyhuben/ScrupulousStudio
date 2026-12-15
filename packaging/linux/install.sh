#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PREFIX="${PREFIX:-/usr/local}"
DESTDIR="${DESTDIR:-}"
PREFIX="${PREFIX%/}"
# Install the same files as the native packages, including new metadata and licenses.
while IFS= read -r -d '' file; do
    mode=644
    if [[ "$file" == "$ROOT/usr/bin/"* ]]; then mode=755; fi
    install -D -m "$mode" "$file" "$DESTDIR$PREFIX/${file#"$ROOT/usr/"}"
done < <(find "$ROOT/usr" -type f -print0)
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$DESTDIR$PREFIX/share/applications" || true
fi
if command -v update-mime-database >/dev/null 2>&1; then
    update-mime-database "$DESTDIR$PREFIX/share/mime" || true
fi
printf 'Scrupulous installed under %s\n' "$DESTDIR$PREFIX"
