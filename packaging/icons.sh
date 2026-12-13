#!/usr/bin/env bash
# Regenerate platform icon sizes from assets/app-icon/scrupulous-1024.png, the canonical artwork.
# The source already includes the macOS squircle-safe transparent margin.
#
# Needs ImageMagick (magick/convert) or sips for resizing, ImageMagick for the Windows .ico,
# and Python 3 to assemble the macOS .icns. Outputs are committed, so builds do not need these
# tools.
#
#   packaging/icons.sh
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DIR="$ROOT/assets/app-icon"
SOURCE="$DIR/scrupulous-1024.png"
APP_ID="ai.storyteller.scrupulous-studio"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

render() {
  local size="$1"
  local output="$2"
  if command -v magick >/dev/null; then
    magick "$SOURCE" -resize "${size}x${size}!" "$output"
  elif command -v convert >/dev/null; then
    convert "$SOURCE" -resize "${size}x${size}!" "$output"
  elif command -v sips >/dev/null; then
    sips -s format png -z "$size" "$size" "$SOURCE" --out "$output" >/dev/null
  else
    echo "error: ImageMagick or macOS sips is required to resize the app icon" >&2
    exit 1
  fi
}

write_embedded_svg() {
  local png="$1"
  local output="$2"
  local size="$3"
  local data
  data="$(base64 < "$png" | tr -d '\r\n')"
  cat >"$output" <<EOF
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 $size $size" width="$size" height="$size">
  <image href="data:image/png;base64,$data" width="$size" height="$size" />
</svg>
EOF
}

# The master PNG already has the standard macOS icon margin, so all platforms use the same artwork.
render 512 "$DIR/scrupulous-macos-512.png"

# Linux hicolor theme. Windows and Linux use the same rounded tile artwork.
for size in 16 24 32 48 64 128 256 512; do
  mkdir -p "$DIR/hicolor/${size}x${size}/apps"
  render "$size" "$DIR/hicolor/${size}x${size}/apps/$APP_ID.png"
done

# Keep a lightweight preview SVG in the app-icon directory. The full SVG points to its PNG master.
cat >"$DIR/scrupulous.svg" <<'EOF'
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024" width="1024" height="1024">
  <image href="scrupulous-1024.png" width="1024" height="1024" />
</svg>
EOF
render 256 "$TMP/scrupulous-small.png"
write_embedded_svg "$TMP/scrupulous-small.png" "$DIR/scrupulous-small.svg" 256

# Windows .ico.
ICO_PNGS=()
for size in 16 20 24 32 40 48 64 128 256; do
  render "$size" "$TMP/ico-$size.png"
  ICO_PNGS+=("$TMP/ico-$size.png")
done
if command -v magick >/dev/null; then
  magick "${ICO_PNGS[@]}" "$DIR/scrupulous.ico"
elif command -v convert >/dev/null; then
  convert "${ICO_PNGS[@]}" "$DIR/scrupulous.ico"
else
  echo "warning: ImageMagick not found; scrupulous.ico not regenerated" >&2
fi

# macOS .icns, assembled from the same PNG outputs used by the other platforms.
python3 "$ROOT/packaging/build-icns.py" "$DIR" "$DIR/scrupulous.icns"

# The scalable Linux slot embeds a 512 px render so it remains self-contained when packaged.
mkdir -p "$DIR/hicolor/scalable/apps"
write_embedded_svg \
  "$DIR/hicolor/512x512/apps/$APP_ID.png" \
  "$DIR/hicolor/scalable/apps/$APP_ID.svg" \
  512

echo "icons written to $DIR"
