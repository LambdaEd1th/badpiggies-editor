#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
out="$root/target/nsh-web"
site="$out/Bad Piggies Editor"
source "$root/scripts/toolchain.sh"

# NSH builds C dependencies for wasm with llvm-ar. rustup can supply it on macOS.
if ! command -v llvm-ar >/dev/null; then
  rust_bin="$(dirname "$(rustc --print target-libdir)")/bin"
  if [[ -x "$rust_bin/llvm-ar" ]]; then
    export PATH="$rust_bin:$PATH"
  fi
fi

"$root/scripts/build-web-worker.sh"
"$root/scripts/build-web-renderer.sh"
(cd "$root/app" && nsh_package "${1:-}" --target web --out "$out")
mkdir -p "$site/assets"
# Reused output directories must not ship dictionaries removed from the app.
rm -f "$site/assets/locales/"*.toml
for name in data locales shader ui worker renderer; do
  mkdir -p "$site/assets/$name"
  cp -R "$root/app/assets/$name/." "$site/assets/$name/"
done
for name in canvas_touch_navigation editor_canvas contraption_preview; do
  cp "$root/app/assets/$name.js" "$site/assets/"
done
printf '%s\n' "$site"
