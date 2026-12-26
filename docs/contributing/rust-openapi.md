# Stage Petstore for Smithy OpenAPI

Keep code generation on the original Smithy model. Smithy's
[`run` plugin](https://smithy.io/2.0/guides/smithy-build-json.html#run-plugin)
sends a projection to a child process over stdin. Sibling plugins still see
the host's model. Run OpenAPI in a second build with the child's `model.json`
as its only source.

## Run the export

Run this Bash script from the repository root with the Rust workspace toolchain,
Java Smithy CLI 1.71.0 (`smithy` on `PATH`) and access to Maven Central or a
populated Maven cache. The first build loads the HTTP trait IDL directly.
Neither build needs a Smithplates JAR.

```bash
set -euo pipefail
test "$(smithy --version)" = 1.71.0
if [[ -z ${SMITHPLATES:-} ]]; then
  (cd rust && cargo build --locked --bin smithplates --target-dir target)
  SMITHPLATES="$PWD/rust/target/debug/smithplates"
fi
export SMITHPLATES
mkdir -p rust/target
work=$(mktemp -d rust/target/petstore.XXXXXXXX)

cat > "$work/stage.json" <<'JSON'
{
  "version": "1.0",
  "projections": {
    "stage": {
      "transforms": [{"name": "flattenAndRemoveMixins"}],
      "plugins": {
        "run::project": {"command": ["${SMITHPLATES}", "--openapi"]}
      }
    }
  }
}
JSON
smithy build -c "$work/stage.json" --projection stage --output "$work/first" \
  example/petstore-smithy-spec/petstore/api \
  rust/traits/models/smithplates.codegen.http*.smithy
model="$work/first/stage/project/model.json"
test -s "$model"

cat > "$work/export.json" <<'JSON'
{
  "version": "1.0",
  "maven": {
    "dependencies": [
      "software.amazon.smithy:smithy-aws-traits:1.71.0",
      "software.amazon.smithy:smithy-openapi:1.71.0"
    ]
  },
  "plugins": {
    "openapi": {
      "service": "petstore.api#Petstore",
      "protocol": "aws.protocols#restJson1"
    }
  }
}
JSON
smithy build -c "$work/export.json" --plugin openapi --output "$work/second" "$model"
spec="$work/second/source/openapi/Petstore.openapi.json"
cmp example/openapi-reference-python/openapi/openapi.json "$spec"
printf 'Verified %s\n' "$spec"
```

`cmp` checks the complete reference, including all eight paths, response
statuses and 37 schemas. Each run uses a fresh directory. A staging error or
missing output stops the script before export. To exercise that failure after
a successful run, rerun the script with `SMITHPLATES=/bin/false`.

## Rust boundary

`smithplates --openapi` reads the projected JSON AST on stdin and writes
`model.json` in the plugin working directory (`stage/project`). The host's
`stage/model/model.json` still carries the codegen traits. Reimporting the
original API into the second build would merge those traits back in.

For embedding, pass the validated model with mixins flattened and `{}` settings
to `openapi::transform`. It returns a copy and leaves file publication to the
caller. The stage adds missing `@httpError` values from `@httpProblem(code: …)`
on structures and missing `@restJson1` on `@httpService` services. It then
removes the twelve applied HTTP codegen traits listed in
[`openapi.rs`](../../rust/generator/src/openapi.rs). Trait definitions,
`@websocket`, `@httpCookieAuth` and unrelated traits remain available to Smithy.
