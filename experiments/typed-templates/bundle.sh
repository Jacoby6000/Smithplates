#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
engine=${1:-askama}
case "$engine" in
    askama|sailfish) ;;
    *) echo "usage: $0 [askama|sailfish]" >&2; exit 2 ;;
esac

channel=$(<compiler-channel)
host=x86_64-unknown-linux-gnu
target=wasm32-unknown-unknown
rustup toolchain install "$channel" --profile minimal --target "$target" \
    --no-update --no-self-update
rustc=$(rustup which --toolchain "$channel" rustc)
sysroot=$("$rustc" --print sysroot)
cargo build --release --locked --manifest-path host/Cargo.toml --target-dir host/target \
    --no-default-features --features "$engine"

mkdir -p target
stage=$(mktemp -d "$PWD/target/bundle.XXXXXXXX")
trap 'rm -rf "$stage"' EXIT
cp host/target/release/template-probe "$stage/"
compiler="$stage/compiler"
mkdir -p "$compiler"/{bin,lib/rustlib,share/doc/rust,config}
cp compiler-channel "$compiler/"
cp "$sysroot"/bin/{cargo,rustc} "$compiler/bin/"
cp "$sysroot"/lib/{libLLVM*,librustc_driver*.so} "$compiler/lib/"
cp -R "$sysroot/lib/rustlib/"{"$host","$target"} "$compiler/lib/rustlib/"
cp -R "$sysroot"/share/doc/rust/{COPYRIGHT*.html,licenses} "$compiler/share/doc/rust/"
cp -R "$sysroot/share/doc/cargo" "$compiler/share/doc/"

# Cargo emits a source replacement relative to the parent of config/.
manifest="$PWD/pack/Cargo.toml"
(
    cd "$compiler"
    cargo vendor --locked --manifest-path "$manifest" vendor > config/vendor.toml 2> vendor.log ||
        { cat vendor.log >&2; exit 1; }
    rm vendor.log
)
bundle="target/$engine"
rm -rf "$bundle"
mv "$stage" "$bundle"
du -sh "$bundle"
