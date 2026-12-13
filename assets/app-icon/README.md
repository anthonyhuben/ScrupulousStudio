# Scrupulous app icon

<img src="scrupulous-small.svg" alt="Scrupulous app icon: an engraved film reel and screenplay page curling into film on violet" width="128">

**Artwork:** this redesign keeps the engraved film reel and violet, ivory, dark-ink, and cyan palette of the user's VideoStore icon. A screenplay page curls into a perforated film strip, connecting scriptwriting to the finished image. The source master is `scrupulous-1024.png`.

**Tile:** the 1024 px PNG master includes its transparent corner and margin treatment. All platform sizes are resized from it without changing the composition.

**Licence:** [LICENSE.txt](LICENSE.txt) (`MIT OR Apache-2.0`, like the repo).

## Files

| File | What it is |
|---|---|
| `scrupulous-1024.png` | canonical artwork for the redesigned Scrupulous icon |
| `scrupulous.svg` | SVG preview that references the canonical PNG |
| `scrupulous-small.svg` | compact SVG preview with a 256 px embedded PNG |
| `scrupulous-macos-512.png` | 512 px icon with the transparent margin already present in the source artwork |
| `scrupulous.icns` | macOS icon bundle generated from the PNG sizes (`CFBundleIconFile`) |
| `scrupulous.ico` | Windows icon (16–256 px) |
| `hicolor/<n>x<n>/apps/ai.storyteller.scrupulous-studio.png` | Linux hicolor theme, 16–512 px; the 128 px one is embedded by `apps/scrupulous-studio/src/main.rs` |
| `hicolor/scalable/apps/ai.storyteller.scrupulous-studio.svg` | self-contained Linux scalable icon with a 512 px embedded PNG |

## How the icon reaches each OS

- **macOS:** the window icon set at startup comes from the 128 px hicolor PNG. The `.app` bundle uses `scrupulous.icns` through `CFBundleIconFile`.
- **Windows:** the installer and packaged app use `scrupulous.ico`.
- **Linux:** the runtime icon plus `ai.storyteller.scrupulous-studio` app id, which Wayland matches to the `.desktop` file. Install the `hicolor/` tree under `/usr/share/icons/hicolor/` and the desktop file under `/usr/share/applications/`.

## Regenerate

Run `packaging/icons.sh` to regenerate the PNG, Windows ICO, and macOS ICNS outputs. Resizing uses ImageMagick (`magick` or `convert`) or macOS `sips`; Windows `.ico` generation uses ImageMagick, and `packaging/build-icns.py` assembles the `.icns` from the same PNGs using Python's standard library.
