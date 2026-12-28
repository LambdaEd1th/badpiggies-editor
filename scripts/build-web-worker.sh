#!/usr/bin/env bash
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
crate="$repo_root/crates/worker"
asset_root="$repo_root/app/assets/worker"
source "$repo_root/scripts/toolchain.sh"

rm -rf "$asset_root/threaded"

"$WASM_PACK" build "$crate" \
  --target web \
  --profile wasm-release --no-opt \
  --out-dir "$asset_root/pkg" \
  --out-name badpiggies_editor_worker

rm -f "$asset_root/.gitignore" "$asset_root/pkg/.gitignore"
