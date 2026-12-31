#!/usr/bin/env bash
# Run each executable with only its ELF dependencies, distribution and consumer files.
set -euo pipefail
install=$(realpath "${1:?pass the unpacked binary distribution directory}")
archive=$install/bin/smithplates
consumer=$(realpath "${2:?pass the separate Rust host executable}")
version=${3:?pass the distribution version}
pages=${4:?pass the source distribution template directory}
standalone=$(realpath "${5:?pass the standalone CLI}")
manifest=${6:-}
root=$(cd "$(dirname "$0")/../.." && pwd)
dist="$root/rust/target/dist"
mkdir -p "$dist"
work=$(mktemp -d "$dist/offline.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
project=$work/project
mkdir -p "$project/custom" "$work/home" "$work/output"

run() {
    local executable=$1 output=$2 file cwd=/project
    local -a mounts=()
    shift 2
    if [[ $executable != "$standalone" ]]; then
        mounts+=(--ro-bind "$install" "/opt/Smithplates CLI")
    elif [[ -n $manifest ]]; then
        cwd=/output
        mounts+=(--setenv SMITHY_ROOT_DIR /project --setenv SMITHY_PLUGIN_DIR /output
            --setenv SMITHY_PROJECTION_NAME source --setenv SMITHY_ARTIFACT_NAME smithplates
            --setenv SMITHY_INCLUDES_PRELUDE false)
    fi
    while IFS= read -r file; do
        mounts+=(--ro-bind "$file" "$file")
    done <<< "${libraries[$executable]}"
    bwrap --unshare-all --clearenv --dev /dev --proc /proc "${mounts[@]}" \
        --ro-bind "$executable" "/opt/test program" \
        --ro-bind "$project" /project --chdir "$cwd" \
        --bind "$output" /output --bind "$work/home" /home/user \
        --setenv HOME /home/user --setenv PATH /nonexistent \
        -- "/opt/test program" "$@"
}

cli() {
    run "$archive" "$work/output" "$@"
}

compare_standalone() {
    local settings=$1 expected=$2 flat
    local -a args
    flat=$(mktemp -d "$work/flat.XXXXXXXX")
    if [[ -n $manifest ]]; then
        # Only substitute whole arguments from the verified manifest. Never eval.
        jq -er --arg settings "/project/$settings" '
          .plugins[0].args[] |
          if . == "{settings}" then $settings elif . == "{output}" then "/output" else . end
        ' "$manifest" > "$work/args"
        mapfile -t args < "$work/args"
    else
        args=(--settings "$settings" --output /output)
    fi
    run "$standalone" "$flat" "${args[@]}" < "$project/model.json"
    diff -ru --no-dereference "$expected" "$flat"
}

generate() {
    cli --settings settings.json --output /output/generated < "$project/model.json"
    local embedded
    embedded=$(mktemp -d "$work/embedded.XXXXXXXX")
    run "$consumer" "$embedded" < "$project/model.json"
    diff -ru --no-dereference "$embedded" "$work/output/generated"
    compare_standalone settings.json "$work/output/generated"
}

cp "$root/scripts/distribution/smoke-model.json" "$project/model.json"
if [[ -n $manifest ]]; then
    directory=$(dirname "$manifest")
    executable=$(jq -er '.plugins[0].targets["x86_64-unknown-linux-gnu"].asset' "$manifest")
    standalone=$directory/$executable
    mkdir "$work/imports"
    jq -er '.models[].asset' "$manifest" > "$work/models"
    while read -r name; do
        cp "$directory/$name" "$work/imports/"
    done < "$work/models"
    # shellcheck source=scripts/lib/resolve-smithy-build-versions.sh
    source "$root/scripts/lib/resolve-smithy-build-versions.sh" "$root"
    resolve_smithy "$root"
    "${SMITHY[@]}" ast --no-config "$work/imports" "$project/model.json" > "$work/projected.json"
    jq -e '.shapes | has("smithplates.codegen.http#httpService") and
        has("smithplates.codegen.http#jsonRoot") and has("smithplates.codegen.http#modelPolicy") and
        has("smithplates.codegen.sql#sqlTable") and has("smithplates.codegen.sql#sqlService")' \
        "$work/projected.json" > /dev/null
    mv "$work/projected.json" "$project/model.json"
fi
declare -A libraries
for executable in "$archive" "$standalone" "$consumer"; do
    libraries["$executable"]=$(LC_ALL=C ldd "$executable" | awk -F ' => | [(]0x' '
        /=>[[:space:]]+not found/ { print > "/dev/stderr"; exit 1 }
        { sub(/^[[:space:]]+/, "") }
        $2 ~ /^\// { print $2 }
        $1 ~ /^\// { print $1 }
    ')
    : "${libraries[$executable]:?No libraries found for $executable}"
done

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
  "outputs":[{"sourceOutputDir":"src","testOutputDir":"tests"}]},
  "sql":{"outputs":[{"sourceOutputDir":"sql","testOutputDir":"tests"}]}},
 "java":{"sql":{"outputs":[{"sourceOutputDir":"jpa","testOutputDir":"tests"}]}}}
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
    compare_standalone "$language.json" "$work/output/$language/bundled"
    cli --settings runtime.json --output "/output/$language/runtime" < "$project/model.json"
    diff -ru "$work/output/$language/bundled" "$work/output/$language/runtime"
    printf '\n%s\n' "$edit" >> "$project/pages/$page"
    if [[ $language == python ]]; then
        printf '\n# Runtime SQL: {{ service }}\n' >> "$project/pages/sql_models/protocol.py.askama"
    fi
    cli --settings runtime.json --output "/output/$language/changed" < "$project/model.json"
    grep -rFx "$expected" "$work/output/$language/changed"
    compare_standalone runtime.json "$work/output/$language/changed"
}
check_pages python py_models/structure.py '# Runtime page: {{ class }}' '# Runtime page: Item'
grep -Fx '# Runtime SQL: Inventory' "$work/output/python/changed/sql/example/inventory_protocol.py"
test -s "$work/output/python/changed/jpa/generated/example/Item.java"
check_pages typescript ts_models/structure.ts '// Runtime page: {{ class }}' '// Runtime page: Item'
check_pages rust reqwest/client.rs.askama '// Runtime client' '// Runtime client'
test -z "$(find "$work/home" -mindepth 1 -print -quit)"
echo 'Offline standalone CLI, archived CLI and Rust host outputs match. Template edits, diagnostics and recovery passed.'
