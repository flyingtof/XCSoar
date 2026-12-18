#!/bin/sh
# Builds the Rust/WASM glide ratio module.
#   dist/web/      ES module (target web) - needs http(s)
#   dist/node/     CommonJS (target nodejs) - used by test.mjs
#   dist/bundle/   single classic script with the .wasm inlined (works from file://)
set -e
cd "$(dirname "$0")"

# prefer the rustup toolchain (which has the wasm32 target) over e.g. Homebrew's rust
[ -d "$HOME/.cargo/bin" ] && PATH="$HOME/.cargo/bin:$PATH"
if command -v rustup >/dev/null; then
  rustup target add wasm32-unknown-unknown
fi

wasm-pack build --release --target web --out-dir dist/web --out-name glide_ratio
wasm-pack build --release --target nodejs --out-dir dist/node --out-name glide_ratio
wasm-pack build --release --target no-modules --out-dir dist/nomodules --out-name glide_ratio

node make-bundle.mjs
echo "Built: dist/web, dist/node, dist/bundle/glide_ratio_bundle.js"
