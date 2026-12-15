# Packaging and releasing Scrupulous

Run the packagers from a checkout of Scrupulous Studio. They read `[workspace.package].version` from `Cargo.toml` and use the workspace lockfile. Set `DIST` or `CARGO_TARGET_DIR` to change the default `dist/` and `target/` paths. Relative overrides are resolved from the workspace root. Use `--no-build` or `-NoBuild` to package binaries or web assets from a previous build.

| Platform | Release files |
| --- | --- |
| macOS | Apple Silicon, Intel, and universal DMG and CLI ZIP |
| Windows | x64, x86, and ARM64 Setup EXE and portable ZIP |
| Linux | x86_64 and ARM64 AppImage, zsync update metadata, Flatpak, Debian package, RPM, and tarball |
| OpenBSD | amd64 tarball for OpenBSD 8.0 and newer |
| Web | Static site ZIP with the editor and PDF import worker |

## macOS

Use macOS with the Xcode command-line tools, Rust and CMake.

```sh
packaging/build-dmg.sh --arch universal
packaging/build-dmg.sh --all
```

`--arm64` and `--intel` select a single architecture. The default builds both standalone architectures, and `--all` also produces the universal pair. Each app bundle declares Scrupulous document types and carries its version and source commit in `Info.plist`. The packager checks the executable slices, clears extended attributes before signing, validates the app's property list and strict code signatures, then mounts each DMG and verifies the app both in place and after copying it out. It also checks the CLI ZIP and its embedded signature. Run `packaging/macos/verify.sh <app.dmg> [cli.zip]` later to repeat those checks.

Local builds use ad hoc code signing by default, so Gatekeeper will not trust them on another Mac. To sign with a Developer ID Application certificate, set `MACOS_SIGN_IDENTITY` to its name or SHA-1 identity; set `MACOS_KEYCHAIN` when it is in a non-default keychain. The release workflow imports an optional `APPLE_CERTIFICATE` PKCS#12 secret and enables Developer ID signing when configured. Add `APPLE_ID`, `APPLE_PASSWORD` (an app-specific password), and `APPLE_TEAM_ID` secrets to also notarize and staple the app and DMGs. The CLI ZIP is submitted for notarization too; its executable cannot carry a stapled ticket. A Developer ID identity and complete notarization credentials enable notarization automatically; pass `--notarize` to require notarization or `--no-notarize` to skip it. `packaging/macos/import-cert.sh` succeeds without a certificate and leaves local/CI packaging ad hoc signed.

## Windows

Use PowerShell, a Rust MSVC toolchain, the Visual Studio C++ build tools and Windows SDK for the selected architecture, CMake, and LLVM with libclang. Put NASM on `PATH` for x86 and x64 builds. Inno Setup 6.3 or later produces the Setup EXE. The installer defaults to a per-user install and offers an all-users option.

For ARM64 builds, use a Visual Studio Developer PowerShell session targeting ARM64 with `clang-cl` and `ninja` on `PATH`. This builds llama.cpp for the ARM64 baseline.

```powershell
pwsh packaging/build-windows.ps1 -Arch x64 -RequireInstaller
pwsh packaging/build-windows.ps1 -Arch arm64 -RequireInstaller
pwsh packaging/build-windows.ps1 -Arch x86 -PortableOnly
```

The portable ZIP and installer use the same staged GUI and CLI binaries. The script checks each PE architecture and GUI or console subsystem, smoke-checks the CLI when the build host can run it, validates the ZIP contents, and records the source revision and UTC build date in `BUILD-INFO.txt`. The Inno Setup license page is generated from both workspace license files.

Windows signing is optional. Set `WINDOWS_CERTIFICATE` to a base64-encoded PFX and optionally `WINDOWS_CERTIFICATE_PASSWORD`, or set all six `AZURE_TENANT_ID`, `AZURE_CLIENT_ID`, `AZURE_CLIENT_SECRET`, `AZURE_SIGNING_ENDPOINT`, `AZURE_SIGNING_ACCOUNT`, and `AZURE_CERT_PROFILE` variables for Azure Trusted Signing. The packager signs the GUI and CLI before creating the ZIP, then signs the installer. Unsigned local builds emit a warning; add `-RequireSigning` to fail when signing credentials are missing. `WINDOWS_TIMESTAMP_URL` and `SIGNTOOL` can override the timestamp service and Windows SDK `signtool.exe` path. The release workflow forwards optional repository secrets with these names.

## Linux

Use a Linux host with Rust, a C++ compiler, CMake, libclang, Python 3, and the ALSA, Fontconfig, OpenGL, and xkbcommon development libraries. GitHub Actions builds the Linux releases on Ubuntu 22.04 to target glibc 2.35.

```sh
packaging/package-linux.sh --formats "deb rpm tar"
packaging/package-linux.sh --formats "appimage flatpak" --skip-build
```

- **Debian and RPM.** Install `dpkg-deb` and `rpmbuild`, respectively. `packaging/build-deb.sh` and `packaging/build-rpm.sh` remain available. The tarball includes an `install.sh` that accepts `PREFIX` (default `/usr/local`) and `DESTDIR`.
- **AppImage.** Install `desktop-file-utils` and add `zsyncmake` for the update file. The packager downloads pinned `appimagetool` and runtime builds into `CARGO_TARGET_DIR` and checks their SHA-256 hashes. Set `APPIMAGETOOL` or `APPIMAGE_RUNTIME_FILE` to supply a custom executable/runtime. Set `SCRUPULOUS_UPDATE_REPOSITORY=OWNER/REPOSITORY` to point update metadata at a fork. Run the CLI with `./<file>.AppImage --cli --version`. On hosts without FUSE, set `APPIMAGE_EXTRACT_AND_RUN=1`.
- **Flatpak.** Install `flatpak`, `flatpak-builder`, and the SVG pixbuf loader (for example, `librsvg2-common` on Ubuntu). The packager installs the Freedesktop 25.08 build dependencies in the current user's Flatpak installation from Flathub. Install the resulting file with `flatpak install --user ./<file>.flatpak`.

AppImage and Flatpak packaging run on a matching native Linux architecture. For other targets, use a provisioned Rust cross-toolchain and pass `--target <triple>` with a format it supports. Desktop and AppStream metadata are validated when the corresponding tools are available.

## OpenBSD

Build on OpenBSD 8.0 or newer on amd64. Install Rust/Cargo, CMake, Ninja, LLVM with libclang, and Python 3. The release workflow builds in an OpenBSD 8.0 VM and smoke-checks the CLI after extracting the archive.

```sh
packaging/package-openbsd.sh
```

The `scrupulous-studio-<version>-openbsd-amd64.tar.gz` archive installs under `/usr/local`; its `INSTALL-OPENBSD.txt` describes installation. The desktop app needs the OpenBSD base X11 and OpenGL components. The current CPAL audio backend has no OpenBSD device, so typewriter sounds and soundscapes are unavailable there.

## Web

Install Trunk and add the Rust `wasm32-unknown-unknown` target with `rustup target add wasm32-unknown-unknown`.

```sh
packaging/package-web.sh
```

The script builds the PDF import worker first, then the static site. Both are bundled in `dist/scrupulous-studio-web-<version>.zip`. Extract the archive and serve its contents over HTTP or HTTPS from the root of a site or a subdirectory. Hosting details are included in the archive.

## GitHub Actions

1. Update the workspace version and commit the corresponding lockfile update on `main`.
2. Run **Desktop and web release** against `main` without a tag to test the complete packaging matrix. Changes to the packagers, release workflow, or bundled assets on `main` also trigger a build. These runs upload their packages as workflow artifacts.
3. Push a `v<version>` tag for the release commit. You can also manually build an existing tag and select **Dry run** if you only need workflow artifacts.
4. Review the draft release, check its packages and `SHA256SUMS.txt`, and publish the draft when ready. Use `sha256sum -c SHA256SUMS.txt` from the directory with all downloaded release files.

The packaging matrix and draft release flow were adapted from [Wordcraft's packaging](https://github.com/storytold/wordcraft/tree/main/packaging).
