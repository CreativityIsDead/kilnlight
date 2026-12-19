#!/usr/bin/env sh
# Builds the browser viewer into web/pkg/. Needs the wasm32 target and wasm-bindgen-cli matching Cargo.toml's pin.
set -eu
cd "$(dirname "$0")/../.."
want=0.2.130
if ! rustup target list --installed | grep -qx wasm32-unknown-unknown; then
  echo "missing target: run 'rustup target add wasm32-unknown-unknown'" >&2
  exit 1
fi
if [ "$(wasm-bindgen --version 2>/dev/null | cut -d' ' -f2)" != "$want" ]; then
  echo "need wasm-bindgen-cli $want: run 'cargo install wasm-bindgen-cli --version $want --locked'" >&2
  exit 1
fi
cargo build -p kilnlight-web --target wasm32-unknown-unknown --release
wasm-bindgen --target web --no-typescript --out-dir web/pkg \
  "${CARGO_TARGET_DIR:-target}/wasm32-unknown-unknown/release/kilnlight_web.wasm"
echo "built web/pkg; serve it with: python3 -m http.server -d web 8000"
