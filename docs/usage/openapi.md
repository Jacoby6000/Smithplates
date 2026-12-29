# Export an HTTP service to OpenAPI

`smithplates --openapi` writes a **Smithy model**, not an OpenAPI document
or a client. Give that model to Java Smithy's `openapi` plugin in a second
build. For application code, run Smithplates on the original projection:
the staged copy loses traits that the server and clients need.

These instructions use the [unreleased Rust CLI](rust-run.md) and Java
Smithy CLI 1.71.0. If you still use the Scala plugin, follow the
[v0.12.1 transforms](https://github.com/Jacoby6000/Smithplates/blob/v0.12.1/docs/usage/openapi.md)
or [migrate to the preview](rust-migration.md).

<a id="source-separation"></a>

## 1. Stage only the HTTP API

Include your HTTP service, its shapes and required trait definitions.
Keep database sources out of the projection. Staging doesn't select a
service, remove SQL or filter operations. Exclude unwanted operations
**before** staging.

If you already have a projected Smithy 2.0 JSON AST with mixins flattened,
run this command and use `stage/model.json` in step 2:

```sh
smithplates --openapi --output stage < api-model.json
```

Otherwise, put the CLI at `tools/smithplates`, its matching trait models
in `traits/` and your HTTP sources in `model/api/`. Save this as `stage.json`:

```json
{
  "version": "1.0",
  "sources": ["model/api"],
  "imports": ["traits"],
  "projections": {
    "stage": {
      "transforms": [{"name": "flattenAndRemoveMixins"}],
      "plugins": {
        "run::project": {"command": ["./tools/smithplates", "--openapi"]}
      }
    }
  }
}
```

Run from the project root with fresh build directories:

```sh
smithy build -c stage.json --projection stage --output build/first
test -s build/first/stage/project/model.json
```

Stop if either command fails. Use **`stage/project/model.json`**, not
`stage/model/model.json`. The latter is the host's projection. Smithy's
`run` plugin sends a copy to the CLI; sibling plugins still see the
unchanged host model.

### Projection transforms

Check a service and an error structure in the staged copy:

- An `@httpService` gets `aws.protocols#restJson1` if absent. Existing
  protocol settings stay intact.
- A structure with `@httpProblem` and `code: 404` gets `@httpError(404)`
  unless it already has an explicit `@httpError`. No code means no inferred
  status.
- Smithplates then removes [twelve applied HTTP codegen traits](../contributing/rust-openapi.md#rust-boundary),
  including `@httpService`, `@httpProblem` and `@httpStaticHeader`. It keeps
  trait definitions, `@websocket`, `@httpCookieAuth` and unrelated traits.
  A stripped static header doesn't become an OpenAPI header automatically.

<a id="build-classpath-dependencies"></a>

## 2. Export the staged model

Save this as `export.json`. Replace `example.api#ExampleService` with your
absolute service ID, for example `petstore.api#Petstore`. Match the AWS
traits and OpenAPI plugin versions to the Java Smithy CLI. Resolve them
from Maven Central or a populated cache.

```json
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
      "service": "example.api#ExampleService",
      "protocol": "aws.protocols#restJson1"
    }
  }
}
```

Pass **only** the transformed file. Reimporting the original API can
restore the traits you removed. For direct staging, substitute
`stage/model.json` for the last argument.

```sh
smithy build -c export.json --plugin openapi --output build/second \
  build/first/stage/project/model.json
```

Look under `build/second/source/openapi/` for `<Service>.openapi.json`.
Check `paths`, response codes and `components.schemas` against your API.
In the [Petstore document](../../example/openapi-reference-python/openapi/openapi.json),
`GET /pets/{petId}` has `200` and `404`. `GET /pets/events` also appears:
the HTTP binding survives, but it doesn't describe WebSocket messages.
For a byte-for-byte check, run the [Petstore export](../contributing/rust-openapi.md).

## Coordinating with generated code

Choose the input by what you want to test:

| Goal | Input and tool |
| --- | --- |
| Use a FastAPI server or a Smithplates Python, TypeScript or Rust client | Give the original model to [Smithplates HTTP generation](http-plugin.md). No OpenAPI step is required. |
| Check what a consumer of the document sees | Give the exported `.openapi.json` to [OpenAPI Generator](https://openapi-generator.tech/), an independent tool. Keep its models and client in a separate package. |

The [Python reference project](../../example/openapi-reference-python/)
uses OpenAPI Generator 7.12.0 to produce the asyncio `petstore_client`
package. Compare it with the [Smithplates HTTPX client](../../example/python/)
against the same server and [HTTP test cases](../../example/tests/).
Neither client generates the other.
