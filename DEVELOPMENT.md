# Development

Run commands from the directory containing the workspace [Cargo.toml](Cargo.toml).
The [Native Shell UI](app/src/shell/) uses the [core library](crates/core/) and
[wgpu renderer](crates/renderer/). The [Web Worker](crates/worker/) runs CPU-intensive
operations off the browser's main thread.

## Setup

- **Rust:** Install [rustup](https://rustup.rs/). [rust-toolchain.toml](rust-toolchain.toml)
  selects stable Rust and the required components. On Linux, install GTK 4.14+
  development files, Clang and pkg-config. Desktop packages also need WebKitGTK 6.
- **Packaging:** Put [Native Shell 0.11.1](https://github.com/longbridge/nsh/releases/tag/v0.11.1)
  on `PATH` or set `NSH_CLI` to its executable. Use Git Bash on Windows.
- **Web:** Install Clang, `wasm-pack` and the `wasm-bindgen` CLI matching [Cargo.lock](Cargo.lock).
  Python 3 serves the local site. The scripts use Rust's LLVM tools if `llvm-ar`
  is not on `PATH`.

```bash
bindgen="$(cargo pkgid --locked wasm-bindgen)"
cargo install wasm-bindgen-cli --version "${bindgen##*@}" --locked
cargo install wasm-pack --version 0.15.2 --locked
./scripts/serve-web.sh
```

Open [127.0.0.1:8080](http://127.0.0.1:8080/). Restart the script to rebuild after changes.
For a project-local SDK, see the paths in [toolchain.sh](scripts/toolchain.sh).

## Packaging

Both scripts use `nsh package` and [app/nsh.json](app/nsh.json). Pass a tag such
as `v0.5.0-beta3` as the first argument to override the manifest version.

| Command | Output |
|---|---|
| `./scripts/package-nsh-native.sh` | `target/nsh-native/` for the current OS and CPU |
| `./scripts/package-nsh-web.sh` | `target/nsh-web/Bad Piggies Editor/` including both workers |

The [release workflow](.github/workflows/release-pages.yml) builds a Windows ZIP,
an ad hoc signed (not notarized) macOS app ZIP, and a portable Linux `.tar.gz`
with `nsh package --target linux`. On Linux, extract the archive and run
`./BadPiggiesEditor` from the extracted directory.
Desktop packaging checks the bundled resources and converts a sample level.

## CLI

Use `cargo run -p badpiggies-editor-app --` in place of `badpiggies-editor` when
running from source. For packaged builds, use `./BadPiggiesEditor` on Linux,
`"Bad Piggies Editor.exe"` on Windows or
`"Bad Piggies Editor.app/Contents/MacOS/BadPiggiesEditor"` on macOS.

```bash
badpiggies-editor convert level.bytes level.yaml
badpiggies-editor decrypt Progress.dat -o Progress.xml
badpiggies-editor encrypt Progress.xml Progress.dat
badpiggies-editor --help
```

## Runtime assets

Keep [app/assets/](app/assets/) alongside the source. The Unity package is a
runtime file, not embedded in the executable or WASM. Desktop overrides:

| Variable | Purpose |
|---|---|
| `BP_EDITOR_RUNTIME_ASSETS_DIR` | Alternative root with `data/`, `locales/`, `shader/` and `ui/` |
| `BP_EDITOR_EXTERNAL_UNITYPACKAGE_PATH` | Replace only the bundled Unity package |
| `BP_EDITOR_OFFSCREEN_VIEWPORT=1` | Test the image-based viewport on macOS |

Keep all [locale dictionaries](app/assets/locales/) and their named placeholders.
English is the fallback. For diagnostics, open **Settings > View application logs**.

## Checks

```bash
cargo fmt --all --check
cargo check --workspace --all-targets
cargo check --workspace --target wasm32-unknown-unknown
cargo test --workspace --all-targets
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --workspace --target wasm32-unknown-unknown --all-targets -- -D warnings
```

With the Web server running, use Node.js and Chrome in a second terminal:

```bash
cd scripts/ui-tests
npm ci
NSH_URL=http://127.0.0.1:8080 \
  LEVEL_FIXTURE=../../crates/core/tests/fixtures/v2.3.6/levels/Level_05_data.bytes npm test
```

Set `UI_CASES=viewportDrag,smoke` to run a subset. Screenshots go to
`target/ui-comparison/`. For an optional comparison, set `DIOXUS_URL` to the
served Dioxus reference build. See [CI](.github/workflows/ci.yml) for its build command.

On macOS, run the AppKit tests with `nsh` on `PATH`:

```bash
mkdir -p target/ui-comparison
cd app
BP_EDITOR_RUNTIME_ASSETS_DIR="$PWD/assets" nsh test MacWorkspace.test.ts --target macos --release --headless
```

The [Linux smoke test](scripts/ui-tests/linux-native.py) uses Xvfb, a GTK file
portal, Mesa, AT-SPI, Pillow, ImageMagick, Openbox, xdotool and xclip:

```bash
cargo build -p badpiggies-editor-app
/usr/bin/python3 scripts/ui-tests/linux-native.py target/debug/badpiggies-editor \
  crates/core/tests/fixtures/v2.3.6/levels/Level_05_data.bytes target/ui-comparison
```
