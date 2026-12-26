#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

for crate in host pack; do
    manifest="$crate/Cargo.toml"
    cargo fmt --manifest-path "$manifest" --check
    for engine in askama sailfish; do
        flags=(--locked --manifest-path "$manifest" --no-default-features --features "$engine")
        cargo clippy "${flags[@]}" --all-targets -- -D warnings
        if [[ $crate = pack ]]; then
            cargo clippy "${flags[@]}" --target wasm32-unknown-unknown -- -D warnings
        fi
    done
done
