#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
unset SERVICE_ID CARGO_TARGET_DIR
golden=../../templates/rust/tests/http-json-client-api/expected/src/generated/example
{
    sed -n '/^pub const SERVICE_/p' "$golden/client.rs"
    echo
    awk '/^pub struct GetItemInput / { print prev; found=1 }
         found { print; if ($0 == "}") exit }
         { prev=$0 }' "$golden/models.rs"
} > "$work/expected"

probe=host/target/release/template-probe
wasm=wasm32-unknown-unknown
pack="$work/consumer"
mkdir -p "$pack/templates"
cp -R pack/{src,build.rs,Cargo.toml,Cargo.lock} "$pack"

expect_failure() {
    local error=$1
    if ./render.sh "$pack" "$engine" > "$work/out" 2> "$work/error" ||
        [[ -s $work/out ]] || ! grep -Fq "$error" "$work/error"; then
        cat "$work/error" >&2
        echo "Expected $error and no output" >&2
        exit 1
    fi
}

reject() {
    local file=$1 expression=$2 error=$3
    cp "pack/templates/$file" "$pack/templates/$file"
    echo "$expression" >> "$pack/templates/$file"
    expect_failure "$error"
    echo "Rejected $file: $expression ($error)"
    cp "pack/templates/$file" "$pack/templates/$file"
}

for engine in askama sailfish; do
    echo "Checking $engine"
    flags=(--locked --no-default-features --features "$engine")
    cargo build --release --manifest-path host/Cargo.toml "${flags[@]}"
    "$probe" > "$work/out"
    diff -u "$work/expected" "$work/out"
    sha256sum "$probe" > "$work/host.sha"
    ext=txt
    if [[ $engine = sailfish ]]; then ext=stpl; fi
    cp pack/templates/{client,version}."$ext" "$pack/templates/"
    export CARGO_TARGET_DIR="$PWD/target/consumer"
    ./render.sh "$pack" "$engine" > "$work/out"
    diff -u "$work/expected" "$work/out"
    cargo check --quiet --manifest-path "$pack/Cargo.toml" --target "$wasm" "${flags[@]}"
    sed -i 's/SERVICE_VERSION/CONSUMER_VERSION/' "$pack/templates/version.$ext"
    time cargo check --quiet --manifest-path "$pack/Cargo.toml" --target "$wasm" "${flags[@]}"
    SERVICE_ID='example#Other' ./render.sh "$pack" "$engine" > "$work/out"
    sed -e 's/SERVICE_VERSION/CONSUMER_VERSION/' -e 's/example#Catalog/example#Other/' \
        "$work/expected" > "$work/edited"
    diff -u "$work/edited" "$work/out"
    wc -c "$probe" "$CARGO_TARGET_DIR/$wasm/release/template_pack.wasm"
    "$probe" --bench
    if [[ $engine = askama ]]; then
        echo '{% include "brand.txt" %}' > "$pack/templates/client.txt"
        echo '// {{ service.id }}' > "$pack/templates/brand.txt"
        ./render.sh "$pack" > "$work/out"
        sed '1,2c // example#Catalog' "$work/expected" > "$work/branded"
        diff -u "$work/branded" "$work/out"
        reject client.txt '{{ service.typo }}' E0609
        reject client.txt '{{ service.fields.len() }}' E0609
        reject client.txt '{{ service.version.as_str() }}' E0599
        reject version.txt '{% if service.version.is_none() %}{{ crate::quote(42) }}{% endif %}' E0308
        reject version.txt '{% if false %}{{ service.bad }}{% endif %}' 'Askama can prune'
        reject client.txt '{% if missing is defined %}{{ missing }}{% endif %}' 'Askama can prune'
    else
        reject client.stpl '<%- self.service.typo %>' E0609
        reject client.stpl '<%- self.service.fields.len() %>' E0609
        reject client.stpl '<%- self.service.version.as_str() %>' E0599
        reject version.stpl '<% if self.service.version.is_none() { %><%- crate::quote(42) %><% } %>' E0308
    fi
    sed -i 's/pub id: String/pub identifier: String/' "$pack/src/lib.rs"
    expect_failure E0609
    sed 's/render_service_v1/render_service_v0/' pack/src/lib.rs > "$pack/src/lib.rs"
    expect_failure render_service_v1
    cp pack/src/lib.rs "$pack/src/lib.rs"
    sha256sum --check "$work/host.sha"
    unset CARGO_TARGET_DIR
done
