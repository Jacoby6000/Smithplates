#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
mkdir -p target
work=$(mktemp -d "$PWD/target/verify.XXXXXXXX")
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

templates="$work/user templates"
mkdir "$templates"

probe() {
    ./run-isolated.sh "$bundle" "$home" "$templates" "$@"
}

generate() {
    probe --templates "/user templates"
}

expect_failure() {
    local error=$1
    if generate > "$work/out" 2> "$work/error" ||
        [[ -s $work/out ]] || ! grep -Fq "$error" "$work/error"; then
        cat "$work/error" >&2
        echo "Expected $error and no output" >&2
        exit 1
    fi
}

reject() {
    local file=$1 expression=$2 error=$3
    cp "pack/templates/$file" "$templates/$file"
    echo "$expression" >> "$templates/$file"
    expect_failure "$error"
    if [[ $engine = askama && $error = E0308 ]]; then
        grep -F "/user templates/$file:2:51" "$work/error"
        grep -F 'crate::quote(42)' "$work/error"
    fi
    echo "Rejected $file: $expression ($error)"
    cp "pack/templates/$file" "$templates/$file"
}

for engine in askama sailfish; do
    echo "Checking $engine"
    ./bundle.sh "$engine"
    bundle="target/$engine"
    home="$work/$engine"
    mkdir "$home"
    HOST_ONLY=1 probe > "$work/out"
    diff -u "$work/expected" "$work/out"
    sha256sum "$bundle/template-probe" > "$work/host.sha"
    ext=txt
    if [[ $engine = sailfish ]]; then ext=stpl; fi
    expect_failure "missing client.$ext"
    cp pack/templates/{client,version}."$ext" "$templates/"
    generate > "$work/out"
    diff -u "$work/expected" "$work/out"
    du -sh "$home/.cache"
    HOST_ONLY=1 generate > "$work/out"
    diff -u "$work/expected" "$work/out"
    sed -i 's/SERVICE_VERSION/CONSUMER_VERSION/' "$templates/version.$ext"
    HOST_ONLY=1 expect_failure "reinstall the full bundle"
    SERVICE_ID='example#Other' generate > "$work/out"
    sed -e 's/SERVICE_VERSION/CONSUMER_VERSION/' -e 's/example#Catalog/example#Other/' \
        "$work/expected" > "$work/edited"
    diff -u "$work/edited" "$work/out"
    [[ $(find "$templates" -mindepth 1 | wc -l) = 2 ]]
    rm "$templates/version.$ext"
    expect_failure "version.$ext"
    cp "pack/templates/version.$ext" "$templates/"
    probe --bench
    if [[ $engine = askama ]]; then
        echo '{% include "brand.txt" %}' > "$templates/client.txt"
        echo '// {{ service.id }}' > "$templates/brand.txt"
        generate > "$work/out"
        sed '1,2c // example#Catalog' "$work/expected" > "$work/branded"
        diff -u "$work/branded" "$work/out"
        rm "$templates/brand.txt"
        reject client.txt '{{ service.typo }}' E0609
        reject client.txt '{{ service.fields.len() }}' E0609
        reject client.txt '{{ service.version.as_str() }}' E0599
        # Reproduce the include diagnostic with no prior compiler or module cache.
        home="$work/fresh"
        mkdir "$home"
        reject version.txt '{% if service.version.is_none() %}{{ crate::quote(42) }}{% endif %}' E0308
        reject version.txt '{% if false %}{{ service.bad }}{% endif %}' 'Askama can prune'
        reject client.txt '{% if missing is defined %}{{ missing }}{% endif %}' 'Askama can prune'
    else
        reject client.stpl '<%- self.service.typo %>' E0609
        reject client.stpl '<%- self.service.fields.len() %>' E0609
        reject client.stpl '<%- self.service.version.as_str() %>' E0599
        reject version.stpl '<% if self.service.version.is_none() { %><%- crate::quote(42) %><% } %>' E0308
    fi
    generate > "$work/out"
    diff -u "$work/expected" "$work/out"
    HOST_ONLY=1 generate > "$work/out"
    diff -u "$work/expected" "$work/out"
    rm "$templates/"*."$ext"
    sha256sum --check "$work/host.sha"
done
