#!/usr/bin/env bash
# Run each executable with only its ELF dependencies, distribution and consumer files.
set -euo pipefail
install=$(realpath "${1:?pass the unpacked binary distribution directory}")
consumer=$(realpath "${2:?pass the separate Rust host executable}")
version=${3:?pass the distribution version}
pages=${4:?pass the source distribution template directory}
dist="$(dirname "$0")/../../rust/target/dist"
mkdir -p "$dist"
work=$(mktemp -d "$dist/offline.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
project=$work/project
mkdir -p "$project/custom" "$work/home" "$work/output"

run() {
    local executable=$1 output=$2 file
    local -a libs=()
    shift 2
    while read -r file; do
        libs+=(--ro-bind "$file" "$file")
    done < <(ldd "$executable" | awk '$2 == "=>" {print $3} $1 ~ /^\// {print $1}')
    bwrap --unshare-all --clearenv --dev /dev --proc /proc "${libs[@]}" \
        --ro-bind "$install" "/opt/Smithplates CLI" \
        --ro-bind "$executable" "/opt/test program" \
        --ro-bind "$project" /project --chdir /project \
        --bind "$output" /output --bind "$work/home" /home/user \
        --setenv HOME /home/user --setenv PATH /nonexistent \
        -- "/opt/test program" "$@"
}

cli() {
    run "$install/bin/smithplates" "$work/output" "$@"
}

generate() {
    cli --settings settings.json --output /output/generated < "$project/model.json"
    local embedded
    embedded=$(mktemp -d "$work/embedded.XXXXXXXX")
    run "$consumer" "$embedded" < "$project/model.json"
    diff -ru --no-dereference "$embedded" "$work/output/generated"
}

cat > "$project/model.json" <<'JSON'
{"smithy":"2.0","shapes":{
  "example#Inventory":{"type":"service","version":"1","operations":[{"target":"example#Read"}],
    "traits":{"smithplates.codegen.http#httpService":{}}},
  "example#Read":{"type":"operation","input":{"target":"smithy.api#Unit"},
    "output":{"target":"example#Item"},"traits":{"smithy.api#readonly":{},
    "smithy.api#tags":["items"],"smithy.api#http":{"method":"GET","uri":"/item","code":200}}},
  "example#Item":{"type":"structure","members":{"title":{"target":"smithy.api#String"}}}
}}
JSON
cat > "$project/settings.json" <<'JSON'
{"typescript":{"enableExternalTemplates":true,"http":{
  "client":{"httpLibrary":"fetch","additionalTemplatesDirectory":"custom"},
  "outputs":[{"sourceOutputDir":"src","testOutputDir":"tests"}]
}}}
JSON
cat > "$project/custom/outputs.json" <<'JSON'
{"shared":[{"id":"summary","artifactKind":"src","template":"summary.txt",
  "binding":{"type":"service"},"outputPath":"summary.txt"},
  {"id":"bytes","type":"static","artifactKind":"test","filePath":"data.bin","copyToPath":"data.bin"}]}
JSON
printf '\000\377\012\015' > "$project/custom/data.bin"
echo '{% include "name.txt" %}' > "$project/custom/summary.txt"
leaf=$project/custom/name.txt
summary=$work/output/generated/src/summary.txt
echo 'API {{ service.id }}' > "$leaf"
reported=$(cli --version)
if [[ $reported != "smithplates $version" ]]; then
    echo "Expected smithplates $version, got $reported" >&2
    exit 1
fi
generate
grep -Fx 'API example#Inventory' "$summary"
cmp "$project/custom/data.bin" "$work/output/generated/tests/data.bin"
test -s "$work/output/generated/src/example/inventory/client/clientRegistry.ts"
cp -R "$work/output/generated" "$work/first"
generate
diff -ru "$work/first" "$work/output/generated"

# Keep the file length and modification time unchanged across an include edit.
touch -r "$leaf" "$work/time"
echo 'SDK {{ service.id }}' > "$leaf"
touch -r "$work/time" "$leaf"
generate
grep -Fx 'SDK example#Inventory' "$summary"
cp -R "$work/output/generated" "$work/edited"
echo '{% if false %}{{ service.typo }}{% endif %}' >> "$leaf"
if cli --settings settings.json --output /output/generated < "$project/model.json" \
    > "$work/stdout" 2> "$work/stderr"; then
    echo 'Invalid field in an inactive branch passed validation' >&2
    exit 1
fi
test ! -s "$work/stdout"
if ! grep -E 'name\.txt:2:[0-9]+: .*typo' "$work/stderr"; then
    cat "$work/stderr" >&2
    echo 'Expected the invalid field and include location' >&2
    exit 1
fi
diff -ru "$work/edited" "$work/output/generated"
echo 'API {{ service.id }}' > "$leaf"
generate
diff -ru "$work/first" "$work/output/generated"

# Use the actual source archive in an installation with no compiler or network.
cp -R "$pages" "$project/pages"
cat > "$project/python.json" <<'JSON'
{"python":{"http":{"server":{"webFramework":"fastapi"},"client":{"httpLibrary":"httpx"},
  "outputs":[{"sourceOutputDir":"src","testOutputDir":"tests"}]}}}
JSON
cat > "$project/typescript.json" <<'JSON'
{"typescript":{"http":{"client":{"httpLibrary":"fetch"},
  "outputs":[{"sourceOutputDir":"src","testOutputDir":"tests"}]}}}
JSON
cat > "$project/rust.json" <<'JSON'
{"rust":{"http":{"client":{"httpLibrary":"reqwest"},
  "outputs":[{"sourceOutputDir":"src","testOutputDir":"tests"}]}}}
JSON
check_pages() {
    local language=$1 page=$2 edit=$3 expected=$4
    sed "s/\"$language\":{/\"$language\":{\"enableExternalTemplates\":true,\"templateSourcesDirectory\":\"pages\",/" \
        "$project/$language.json" > "$project/runtime.json"
    cli --settings "$language.json" --output "/output/$language/bundled" < "$project/model.json"
    cli --settings runtime.json --output "/output/$language/runtime" < "$project/model.json"
    diff -ru "$work/output/$language/bundled" "$work/output/$language/runtime"
    printf '\n%s\n' "$edit" >> "$project/pages/$page"
    cli --settings runtime.json --output "/output/$language/changed" < "$project/model.json"
    grep -rFx "$expected" "$work/output/$language/changed"
}
check_pages python py_models/structure.py '# Runtime page: {{ class }}' '# Runtime page: Item'
check_pages typescript ts_models/structure.ts '// Runtime page: {{ class }}' '// Runtime page: Item'
check_pages rust reqwest/client.rs.askama '// Runtime client' '// Runtime client'
test -z "$(find "$work/home" -mindepth 1 -print -quit)"
echo 'Offline CLI and Rust host outputs match. Template edits, diagnostics and recovery passed.'
