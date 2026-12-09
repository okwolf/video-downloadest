# Build the macOS Rust companion

This guide builds the Apple Silicon macOS companion from source. The build produces a macOS app bundle and can also package it as a drag-to-Applications DMG.

## Requirements

- An Apple Silicon Mac running macOS 13 or newer.
- Xcode Command Line Tools. They provide the macOS SDK, linker, and `codesign` used by packaging. Install them with:

  ```sh
  xcode-select --install
  ```

- The stable Rust toolchain with Cargo, installed through [rustup](https://rust-lang.org/tools/install/). On macOS, the installer command is:

  ```sh
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
  ```

  Open a new terminal after installation, then check that `rustc`, `cargo`, and `rustup` are available:

  ```sh
  rustc --version
  cargo --version
  rustup show active-toolchain
  ```

- Node.js 22 or newer and npm dependencies. The app icon has one shared SVG source, rasterized and packaged for macOS and Windows by the Node build script. Install dependencies from the repository root:

  ```sh
  npm ci
  ```

- The Rust target `aarch64-apple-darwin`. Rustup normally installs the native target on an Apple Silicon Mac. If Cargo reports that the target is missing, add it with:

  ```sh
  rustup target add aarch64-apple-darwin
  ```

  This is Rust's [Apple Silicon macOS target](https://doc.rust-lang.org/rustc/platform-support/apple-darwin.html).

The first Cargo build needs internet access to download the Rust crates used by the app. Node.js, FFmpeg, Chrome, and Homebrew are not needed to compile or package it. The app downloads Node.js and FFmpeg when it first runs; Chrome is needed to load and use the extension.

## Build and run during development

From the repository root, start the app directly with Cargo:

```sh
cargo run --manifest-path companion/Cargo.toml \
  --package videodownloadest-companion-macos
```

Cargo builds the UI crate in `companion/macos` and the setup library in `companion/rust-core`. The app loads the macOS SF system font at runtime and embeds a small Noto Emoji font fallback so status emojis render as text without generated PNGs. The release profile prioritizes binary size and strips symbols. The development app reads the extension and native host files from this checkout.

## Format and test

Check Rust formatting and run the companion workspace tests from the repository root:

```sh
npm run format:rust
npm run check:rust-format
npm run test:rust
```

The tests cover status icon selection and UI progress/success/failure transitions, Node.js release selection and verified archive installation, FFmpeg redirect and verified ZIP installation, checksum and safe-entry validation, download progress, cache lookup, extension installation, Native Messaging manifest generation, resource lookup, logging, and SHA-256 calculation. Fixtures stay in temporary directories; tests do not download runtimes or modify Chrome's real configuration.

To build an optimized Apple Silicon executable without creating the `.app` wrapper:

```sh
cargo build --manifest-path companion/Cargo.toml \
  --package videodownloadest-companion-macos \
  --release --target aarch64-apple-darwin
```

The executable is written to:

```text
companion/target/aarch64-apple-darwin/release/videodownloadest-companion-macos
```

## Build the macOS app bundle

Run the repository build script from any working directory:

```sh
./scripts/build-companion-macos.sh
```

It builds the Rust executable, generates the PNG, ICNS, and ICO app icons from `companion/assets/app-icon.svg`, copies the extension and native host resources, assembles `Info.plist`, and ad hoc signs the app for local use. The result is:

```text
dist/Video Downloadest.app
```

The first launch checks for and downloads the latest Apple Silicon Node.js LTS and FFmpeg builds. It verifies their SHA-256 checksums, registers the Chrome Native Messaging host, and installs the extension under `~/Library/Application Support/Video Downloadest/Extension`.

## Package a DMG

Create an unsigned drag-to-Applications installer with:

```sh
./scripts/package-companion-macos.sh
```

The output is `dist/Video Downloadest-0.1.0.dmg`. Set `APP_VERSION` to change the version embedded in the app and DMG filenames.

For a signed release, set `DEVELOPER_ID_APPLICATION` to the name of the Developer ID Application certificate in your keychain. To notarize and staple the DMG as well, set `NOTARY_PROFILE` to an existing `notarytool` keychain profile. For example:

```sh
DEVELOPER_ID_APPLICATION="Developer ID Application: Example (TEAMID)" \
NOTARY_PROFILE="video-downloadest-notary" \
./scripts/package-companion-macos.sh
```

The signing certificate and notary profile must already be configured in macOS Keychain Access / `notarytool`; the packaging script does not create them. See [Apple's notarization documentation](https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution).

## Troubleshooting

- If `cargo` or `rustc` is not found after installing rustup, open a new terminal. Rustup installs its tools in `~/.cargo/bin`; make sure that directory is on `PATH`.
- If the build cannot find the Apple SDK or linker, install or update Xcode Command Line Tools with `xcode-select --install` and check the selected tools with `xcode-select -p`.
- If Cargo reports a missing `aarch64-apple-darwin` target, run `rustup target add aarch64-apple-darwin`.
- If Cargo cannot download crates, restore internet access and rerun the same build command. Cargo keeps downloaded dependencies in its local cache.
- For an unsigned local app blocked by Gatekeeper, use Finder's **Open** action from the app's context menu the first time. A distribution release should be Developer ID signed and notarized.
