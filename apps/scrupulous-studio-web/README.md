# Scrupulous Web (WebAssembly / Browser)

Scrupulous running natively in the browser via WebAssembly (WASM), WebGL2 (`glow`), and `eframe`.

## Features
- **Zero Install:** Runs completely client-side in any modern browser (Chrome, Firefox, Safari, Edge).
- **Embedded Fonts & Dictionaries:** Scrupulous Screenplay, Screenplay Sans, Novel, and Novel Sans font assets are baked into the binary.
- **Browser File Integration:**
  - **Open:** Upload `.scrupulous` family documents, `.scrupulous-project` workspaces, `.fdx`, `.abw`, `.fountain`, `.dita`, `.ditamap`, `.md`, `.markdown`, `.docx`, `.odt`, `.pdf`, etc. directly via browser file picker (`rfd`).
  - **Save & Export:** Downloads `.scrupulous` family documents, `.scrupulous-project` workspaces, `.pdf`, `.fdx`, `.abw`, `.fountain`, `.dita`, `.markdown`, or `.csv` files via client-side Blob URL downloads.
- **Client-Side Persistence:** Automatically preserves and recovers unsaved progress in browser `localStorage`.
- **Browser Audio:** Web Audio plays the ambient soundscapes, Musical Keys, and the key and Return effects in Typewriter Mode.

---

## How to Run Locally

### Prerequisites

The Studio workspace builds independently of ScrupulousSandbox. The browser build uses Switcher for OCR and Web Audio for sound. Automate and its local vision runtime are desktop dependencies.

1. Add the Rust WebAssembly target:
   ```bash
   rustup target add wasm32-unknown-unknown
   ```

2. Install [Trunk](https://trunkrs.dev/):
   ```bash
   cargo install trunk
   ```

### Start Development Server

From this directory (`apps/scrupulous-studio-web`), build the worker once before starting the app:
```bash
cd ../scrupulous-studio-web-pdf-worker
trunk build
cd ../scrupulous-studio-web
trunk serve --open
```
Trunk compiles the app to WebAssembly, watches files for hot-reloading, and opens `http://127.0.0.1:8080` in your default browser.

### Build for Production Deployment

From the web app directory, produce optimized static assets by building the PDF worker first, then the app:

```bash
cd ../scrupulous-studio-web-pdf-worker
trunk build --release
cd ../scrupulous-studio-web
trunk build --release
```
The output is generated in each app's `dist/` directory. From the ScrupulousStudio workspace root, pass both builds to the website checkout's packaging tool:

```bash
python3 ../anthonyhuben.github.io/tools/package_scrupulous_web.py \
  apps/scrupulous-studio-web/dist \
  --worker-dist apps/scrupulous-studio-web-pdf-worker/dist
```

The PDF worker reads the selected browser file, runs OCR, and prepares the import in a separate thread. This keeps file copying and OCR off the editor thread, shows the page preview, and lets the user stop the import.

The web package includes the FocusWriter typewriter WAVs and their accompanying `FocusWriter-COPYING.txt` license notice.

The build also includes `robots.txt` to block Anthropic's training, search, and user-directed fetch bots. Serve it at `/robots.txt` on each hostname that should opt out, even if the app itself is deployed under a subpath.
