#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
source "$root/scripts/toolchain.sh"

host="$(rustc --print host-tuple)"
case "$host" in
  *-apple-darwin) target=macos; extension=zip ;;
  *-linux-gnu) target=linux; extension=tar.gz ;;
  *-windows-msvc) target=windows; extension=zip ;;
  *) echo "Unsupported Native Shell host: $host" >&2; exit 1 ;;
esac

name="Bad Piggies Editor"
out="$root/target/nsh-native"
mkdir -p "$out"
stage="$(mktemp -d "$out/build.XXXXXXXX")"
trap 'rm -rf "$stage"' EXIT
options=(--target "$target" --out "$stage")
archive="$stage/$name.$extension"
dest="$out/badpiggies-editor-$target-${host%%-*}"
if [[ "$target" == macos ]]; then
  options+=(--sign -)
  dest="$dest-app"
fi
if [[ -n "${1:-}" ]]; then dest="$dest-$1"; fi
dest="$dest.$extension"

# Match the workspace's ThinLTO instead of linking the whole GUI in one LLVM module.
export CARGO_PROFILE_RUNNER_LTO="${CARGO_PROFILE_RUNNER_LTO:-thin}"
(cd "$root/app" && nsh_package "${1:-}" "${options[@]}")

# Verify the contents of the archive that will be published.
case "$target" in
  macos)
    # NSH signs the app. ZIP preserves the bundle for GitHub Releases.
    ditto -c -k --sequesterRsrc --keepParent "$stage/$name.app" "$archive"
    ditto -x -k "$archive" "$stage/installed"
    app="$stage/installed/$name.app"
    codesign --verify --deep --strict "$app"
    executable="$app/Contents/MacOS/$(plutil -extract CFBundleExecutable raw "$app/Contents/Info.plist")"
    resources="$app/Contents/Resources"
    ;;
  linux)
    mkdir "$stage/installed"
    tar -xzf "$archive" -C "$stage/installed"
    resources="$stage/installed/$name"
    executable="$resources/BadPiggiesEditor"
    ;;
  windows)
    mkdir "$stage/installed"
    "$(cygpath -S)/tar.exe" -xf "$archive" -C "$stage/installed"
    resources="$stage/installed/$name"
    executable="$resources/$name.exe"
    ;;
esac
test -f "$executable"
for dir in data locales shader ui; do
  diff -qr -x .DS_Store "$root/app/assets/$dir" "$resources/nsh/assets/assets/$dir"
done
"$executable" convert "$root/crates/core/tests/fixtures/v2.3.6/levels/Level_05_data.bytes" "$stage/check.yaml"
grep -q '^objects:' "$stage/check.yaml"

mv "$archive" "$dest"
printf '%s\n' "$dest"
