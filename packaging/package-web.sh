#!/usr/bin/env bash
# Usage: packaging/package-web.sh [--no-build]
# Build and archive a self-contained static site, including its PDF import worker.

set -euo pipefail
# shellcheck source=common.sh
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"

case "${1:-}" in
    -h|--help) sed -n '2,3p' "$0"; exit 0 ;;
    ""|--no-build|--skip-build) [[ $# -le 1 ]] || { echo "Expected at most one option." >&2; exit 2; } ;;
    *) echo "Unknown option: $1" >&2; exit 2 ;;
esac

VERSION="$(scrupulous_version)"
APP="$ROOT/apps/scrupulous-studio-web"
SITE="$APP/dist"
NAME="scrupulous-studio-web-$VERSION"

if [[ $# -eq 0 ]]; then
    command -v trunk >/dev/null || { echo "Install Trunk to build the web package." >&2; exit 1; }
    (cd "$APP-pdf-worker" && trunk build --release --locked)
    (cd "$APP" && trunk build --release --locked)
fi

python3 - "$SITE" <<'PY'
import re
import sys
from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import urlsplit

site = Path(sys.argv[1])
required = (
    "index.html",
    "pdf-import-worker.js",
    "scrupulous-studio-web-pdf-worker.js",
    "scrupulous-studio-web-pdf-worker_bg.wasm",
    "ai.storyteller.scrupulous-studio.png",
    "FocusWriter-COPYING.txt",
    "robots.txt",
)
for name in required:
    if not (site / name).is_file():
        raise SystemExit(f"Missing {site / name}; run the packager without --no-build.")

def check_asset(url):
    parsed = urlsplit(url)
    if parsed.scheme or parsed.netloc or parsed.path.startswith("/") or ".." in Path(parsed.path).parts:
        raise SystemExit(f"Web asset must be relative to the deployment directory: {url}")
    if not (site / parsed.path).is_file():
        raise SystemExit(f"Missing web asset: {url}")

class SiteAssets(HTMLParser):
    def handle_starttag(self, tag, attrs):
        if tag in ("link", "script", "img"):
            for name, value in attrs:
                if name in ("src", "href") and value:
                    check_asset(value)

page = (site / "index.html").read_text(encoding="utf-8")
SiteAssets().feed(page)
# Trunk also references the application module and WASM from its inline bootstrap.
for extension in ("js", "wasm"):
    match = re.search(r"""['"]([^'"]*scrupulous-studio-web[^/'"]*\.""" + extension + r"""\b[^'"]*)['"]""", page)
    if not match:
        raise SystemExit(f"Trunk bootstrap has no application {extension} reference.")
    check_asset(match[1])
PY

mkdir -p "$DIST"
WORK="$(mktemp -d "$DIST/.web-package.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT
mkdir "$WORK/$NAME"
cp -R "$SITE/." "$WORK/$NAME/"
scrupulous_copy_docs "$WORK/$NAME"
install -m 644 "$PACKAGING_DIR/web-hosting.md" "$WORK/$NAME/HOSTING.md"
(cd "$WORK" && zip -q -r "$NAME.zip" "$NAME" -x '*/.DS_Store')
unzip -tq "$WORK/$NAME.zip"
mv -f "$WORK/$NAME.zip" "$DIST/$NAME.zip"
echo "    Web archive: $DIST/$NAME.zip"
