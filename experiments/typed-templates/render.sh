#!/usr/bin/env bash
set -euo pipefail

root=$(cd "$(dirname "$0")" && pwd)
pack=$(cd "${1:?usage: render.sh PACK_DIRECTORY [askama|sailfish]}" && pwd)
engine=${2:-askama}
cd "$root"
target=${CARGO_TARGET_DIR:-"$pack/target"}
wasm=wasm32-unknown-unknown
cargo build --quiet --locked --release --manifest-path "$pack/Cargo.toml" \
    --target-dir "$target" --target "$wasm" --no-default-features --features "$engine"
exec "$root/host/target/release/template-probe" "$target/$wasm/release/template_pack.wasm"
