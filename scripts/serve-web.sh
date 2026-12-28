#!/usr/bin/env bash
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$repo_root"

port=8080
open=false
while (($#)); do
  case "$1" in
    --port) port="${2:?missing port}"; shift 2 ;;
    --open) open="${2:?expected true or false}"; shift 2 ;;
    *) printf 'Unknown option: %s\n' "$1" >&2; exit 2 ;;
  esac
done
./scripts/package-nsh-web.sh
if [[ "$open" == true ]]; then
  python3 -m webbrowser "http://127.0.0.1:$port/"
fi
exec python3 -m http.server "$port" --bind 127.0.0.1 --directory "target/nsh-web/Bad Piggies Editor"
