#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

version=$(awk '/^name = "wasm-bindgen"$/ { getline; gsub(/"/, "", $3); print $3; exit }' Cargo.lock)
bindgen=${WASM_BINDGEN:-wasm-bindgen}
if ! actual=$("$bindgen" --version 2>/dev/null) || [[ "$actual" != "wasm-bindgen $version" ]]; then
    printf 'Install the matching tool: cargo install wasm-bindgen-cli --version %s --locked\n' "$version" >&2
    exit 1
fi

case "${1:-}" in
    '') profile=release ;;
    --debug) profile=dev ;;
    *) printf 'Usage: %s [--debug]\n' "$0" >&2; exit 2 ;;
esac
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-target}
cargo build --locked -p git-rescue-ui --lib --target wasm32-unknown-unknown --profile "$profile"
if [[ "$profile" == dev ]]; then profile=debug; fi
"$bindgen" --target web --out-dir web/pkg "$CARGO_TARGET_DIR/wasm32-unknown-unknown/$profile/git_rescue_ui.wasm"
printf 'Serve the game with: python3 -m http.server 8472 --bind 127.0.0.1 --directory web\n'
