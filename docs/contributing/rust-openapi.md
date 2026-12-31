# Verify the Petstore OpenAPI export

Use a fresh export to tell a staging regression from a change in Smithy's
OpenAPI output. Compare the document **before** regenerating the reference
client. For your own service, use the [export instructions](../usage/openapi.md).

## Rust boundary

Trace one projection through these steps:

1. Java Smithy flattens mixins. Its [`run` plugin](https://smithy.io/2.0/guides/smithy-build-json.html#run-plugin)
   sends the projection on stdin. The host's `stage/model/model.json`
   remains unchanged; sibling plugins don't read the child process's files.
2. [The CLI](../../rust/generator/src/main.rs) checks for a Smithy 2.0 AST
   with a `shapes` object. `--openapi` calls `smithplates::openapi::transform`
   instead of generating application artifacts. It publishes the result as
   `model.json` in the plugin directory or under `--output`. You can't
   combine `--openapi` with `--inspect`.
3. [The HTTP core transform](https://github.com/Smithplates/smithplates-http-core/blob/main/src/openapi.rs)
   clones the model. The aggregate re-exports it as `smithplates::openapi`.
   If you're embedding it, pass a validated, flattened projection and `{}`.
   Settings must be an object. You own publication; service selection and
   export protocol settings belong to the second Smithy build.

On structures, copy an integer `@httpProblem.code` into a missing
`@httpError`. On `@httpService` services, supply missing `@restJson1`.
Keep explicit values, including protocol options. Only then remove these
applications from the `smithplates.codegen.http` namespace:

| Area | Traits removed |
| --- | --- |
| Services and responses | `httpService`, `httpProblem`, `httpStaticHeader`, `optionalRouteGroups`, `nativeResponses`, `emptySuccess` |
| Payloads and policies | `signedBy`, `modelPolicy`, `explicitNull`, `multipartFile`, `jsonRoot`, `omitUnset` |

Visit shapes, named members, list members and map keys and values. Remove
empty trait maps left by stripping and drop `apply` shapes that no longer
carry traits. Keep definitions, `websocket`, `httpCookieAuth`, other
namespaces and arbitrary documents intact. Don't recursively edit JSON
objects just because they contain a `traits` key.

Extend the [transform tests](https://github.com/Smithplates/smithplates-http-core/blob/main/src/openapi/tests.rs)
for changes to these rules. Check explicit status precedence, unchanged
input, repeat staging, numeric precision and malformed nodes. Run
`cargo test --locked --lib openapi::` in HTTP core. To check the aggregate
CLI from `rust/`:

```sh
cargo test --locked -p smithplates --test cli openapi
```

## Run the export

Run this Bash script from the repository root. Use Java Smithy CLI 1.71.0
on `PATH`, Maven Central access or a populated cache, and the workspace
Rust toolchain. To skip compilation, set `SMITHPLATES` to an absolute
preview executable path. You don't need a Smithplates JAR or OpenAPI
Generator for this comparison.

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
printf 'Export directory: %s\n' "$work"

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
test -s "$spec"
cmp example/openapi-reference-python/openapi/openapi.json "$spec"
printf 'Verified %s\n' "$spec"
```

`Verified` means every byte matches the [tracked document](../../example/openapi-reference-python/openapi/openapi.json):
eight paths and 37 schemas. Each run gets its own directory. To check that
a failed stage can't reuse an old model, repeat with `SMITHPLATES=/bin/false`.
The script must stop before export.

## Locate a difference

- **Missing protocol or unexpected traits:** compare `first/stage/model/model.json`
  with `first/stage/project/model.json` under the printed directory. Inspect
  applied traits on `petstore.api#Petstore`, not the trait definitions.
  Confirm the second build reads only the latter file.
- **Changed paths or statuses:** compare the [HTTP operations](../../example/petstore-smithy-spec/petstore/api/api.smithy)
  with the document. For example, `PetEvents` retains its `GET /pets/events`
  binding even though Smithplates generates a WebSocket endpoint rather
  than a REST handler. `DELETE /pets/{petId}` should include `204` and `404`.
- **Document matches but the comparison client differs:** inspect the
  [example build script](../../scripts/run-example-build.sh) and OpenAPI
  Generator version and options. This independent generator consumes the
  document, not the staged AST. The Smithplates HTTPX client uses neither.

Only regenerate after reviewing the difference. The [reference build](../../example/openapi-reference-python/)
replaces the example build tree, tracked document and `src/generated/client/`.
Save local edits first. Run the shared HTTP cases against the Python server
to check the new client independently of the document comparison.
