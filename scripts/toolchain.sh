#!/usr/bin/env bash
# Prefer the project-local SDK for both desktop and Web builds.
sdk="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)/target/ui-sdk"
if [[ -x "$sdk/nsh/bin/nsh" ]]; then
  : "${NSH_CLI:=$sdk/nsh/bin/nsh}"
fi
if [[ -x "$sdk/wasm-pack" ]]; then
  : "${WASM_PACK:=$sdk/wasm-pack}"
fi
if [[ -x "$sdk/wasm-bindgen" ]]; then
  export PATH="$sdk:$PATH"
fi
unset sdk

: "${NSH_CLI:=nsh}"
: "${WASM_PACK:=wasm-pack}"

# A release tag overrides the manifest version on both desktop and Web.
nsh_package() {
  local tag="$1"
  shift
  if [[ -n "$tag" ]]; then
    [[ "$tag" =~ ^v[0-9][0-9A-Za-z.+-]*$ ]] || { echo "Expected a v-prefixed version" >&2; return 1; }
    set -- "$@" --app-version "${tag#v}"
  fi
  "$NSH_CLI" package "$@"
}
