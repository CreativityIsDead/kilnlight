#!/usr/bin/env sh
# Headless browser smoke test of the built viewer: no console errors, and open/import/edit/undo/export flows work.
# Needs web/pkg (run scripts/web/build.sh first), python3, node 22+ and google-chrome or chromium.
set -eu
cd "$(dirname "$0")/../.."
chrome=$(command -v google-chrome || command -v chromium || command -v chromium-browser || true)
[ -n "$chrome" ] || { echo "need google-chrome or chromium on PATH" >&2; exit 1; }
[ -s web/pkg/kilnlight_web_bg.wasm ] || { echo "run scripts/web/build.sh first" >&2; exit 1; }
port=${SMOKE_PORT:-8761}
debug=${SMOKE_DEBUG_PORT:-9333}
profile=$(mktemp -d)
python3 -m http.server -d . "$port" >/dev/null 2>&1 &
server=$!
"$chrome" --headless=new --disable-gpu --no-first-run --no-default-browser-check \
  --user-data-dir="$profile" --remote-debugging-port="$debug" about:blank >/dev/null 2>&1 &
browser=$!
trap 'kill $server $browser 2>/dev/null; wait 2>/dev/null; rm -rf "$profile" || true' EXIT
sleep 3
node scripts/web/smoke.mjs "$debug" "http://127.0.0.1:$port/web/index.html"
