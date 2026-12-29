# Python HTTP client bindings

Use these bindings when the peer sends a bare JSON value, accepts multipart
uploads or distinguishes missing fields from nulls. They affect the generated
HTTPX and HTTPX2 clients, not the routes a FastAPI server exposes.

[Load the trait models](rust-run.md#run-with-java-smithy), select
[`python.http.client`](configuration.md#http-settings) and
[create a client registry](http-plugin.md#generated-client-output).
For each Smithy fragment, put the `use` lines before your shapes, add the
operation to your `@httpService` and regenerate. Both sync and async methods
use the same wire format.

## JSON responses and empty success

Choose the Python result you want **before** you model the output:

| HTTP response body | Output structure | Python success value |
| --- | --- | --- |
| JSON object with named fields | Declare the fields directly. | Output model |
| Bare JSON structure | Bind it to `@httpPayload` without response headers. | Payload model |
| Bare structure plus bound headers | Use `@httpPayload` with `@httpHeader` siblings. | Output model containing the payload and headers |
| Root list, scalar, map or object | Mark one member `@jsonRoot`. Only header siblings are allowed. | Output model with the entire JSON value validated as that member |
| Empty 204 **instead of** the normal result | Add `@emptySuccess` to the operation. | `None` |

**Fragment — Smithy model** for a peer that returns either an array or 204:

```smithy
use smithplates.codegen.http#emptySuccess
use smithplates.codegen.http#jsonRoot

@readonly
@tags(["records"])
@emptySuccess
@http(method: "GET", uri: "/records", code: 200)
operation Browse {
    input := { @httpQuery("cursor") cursor: String }
    output: Page
}

structure Page {
    @required @jsonRoot records: Records
}
list Records { member: Record }
structure Record { @required label: String }
```

Call `browse()` without a cursor. For `200` and `[{"label":"one"}]`,
`page.records[0].label` is `"one"`. The peer must not wrap the array in
`{"records": ...}`. An element missing `label` fails validation. For 204
the result is `None`, not an empty `Page`.

Don't use `@jsonRoot` with `@httpHeader` or `@httpPayload` on the same
member. If **only** 204 is valid, declare it as the success status without
an output instead of adding an alternative.

## Handle errors at the call site

Check the method's return annotation before you use its result. For example,
a modeled 404 is a returned error model, not an exception. Check for it
before dereferencing a page or iterating a download.

| Response | What you see |
| --- | --- |
| Modeled service or operation error with a payload | Generated error value selected by status, including [problem details](http/payloads.md#problem-details) |
| Unmodeled HTTP error | The selected library's `HTTPStatusError`; inspect `exc.response`. Streaming downloads retain up to the first 1 MiB of the decoded error body. |
| Undeclared 204 | `KeyError` for JSON, `ValueError` for a binary download |
| Header-only response with no bound headers present | Pydantic still validates the model. Optional fields get defaults; a missing required header raises `ValidationError`. |
| Unknown model key in a response binding | `client_response.ClientResponseError`; check that your models and bindings came from the same build. |

## Repeated timestamp queries

Bind the **list** to a query name and the **element** to a timestamp format.
Smithy rejects `@timestampFormat` on an input member targeting a list.

**Fragment — Smithy model** for the input of a search operation:

```smithy
structure SearchInput {
    @httpQuery("at") dates: HttpDates
}

list HttpDates {
    @timestampFormat("http-date")
    member: Timestamp
}
```

Pass a list of non-null values. The client repeats `at` once per element
in order. A list member's format overrides the timestamp target's format.

| Effective format | Pass | Example decoded `at` value |
| --- | --- | --- |
| `http-date` | `datetime` values, converted to GMT | `Wed, 01 Jan 2025 00:00:00 GMT` |
| `date-time` or neither trait | `datetime` values | `2025-01-01T00:00:00+00:00` |
| `epoch-seconds` | `float` values | `0.5` |

Trailing optional query arguments default to `None`. If an optional
argument precedes a required one, supply a value or `None` to preserve
the positional order. Pass path labels unencoded. For example, a label
`first item` and repeated string values `second`, `third` produce
`/items/first%20item?item=second&item=third`; the repeated query values
don't replace the encoded label.

For [signed and binary requests](http/authentication.md#signed-request-payloads),
an explicit query value replaces the same key in the transport defaults.
`[]` clears that key, `None` inherits it and unrelated defaults remain.

## Multipart file upload

Use `@multipartFile` for a peer that expects **one file part**, not a
[raw blob](http/payloads.md#binary-and-streaming-payloads). Its argument is
the Smithy name of a required string sibling bound to a query, header or
path label. The payload must be a required, unsigned, non-streaming blob.

**Fragment — Smithy model** for a ZIP upload:

```smithy
use smithplates.codegen.http#multipartFile

@mediaType("application/zip")
blob Archive

@tags(["records"])
@http(method: "POST", uri: "/archives", code: 204)
operation Upload {
    input := {
        @required @httpQuery("name") filename: String
        @required @httpPayload @multipartFile("filename") archive: Archive
    }
}
```

`upload("data.zip", content)` sends `POST /archives?name=data.zip`.
The `archive` part has filename `data.zip`, type `application/zip` and
the bytes in `content`. To change the part name, add `@jsonName` to
`archive`. Without `@mediaType`, the part uses `application/octet-stream`.
Let the HTTP library set the boundary. Generated metrics use an available
`Content-Length` rather than reading the upload.

## JSON request presence

Use `@omitUnset` on the operation when a missing field means “leave it
unchanged.” Use [@explicitNull](python-model-policies.md) on a member
whose key must be present even when its value is null.

**Fragment — Smithy model** for a partial update:

```smithy
use smithplates.codegen.http#explicitNull
use smithplates.codegen.http#omitUnset

@tags(["records"])
@omitUnset
@http(method: "PATCH", uri: "/records")
operation Edit {
    input := {
        @explicitNull previous: String
        enabled: Boolean = true
        description: String
    }
}
```

| Input passed to `edit` | JSON request |
| --- | --- |
| `EditInput(previous=None)` | `{"previous":null}` |
| `EditInput(previous=None, enabled=True)` | `{"previous":null,"enabled":true}` |
| `EditInput(previous="one", description=None)` | `{"previous":"one"}` |

The same rules apply inside nested models. `@omitUnset` drops untouched
defaults, not defaults you assign explicitly. Ordinary optional model
fields set to `None` stay out of the request. Signed JSON instead preserves
explicit nulls and in-place edits to default collections without `@omitUnset`.

## Standalone type checking

Regenerate the whole client, shared models and runtime together. Apply the
[direct import changes](http-plugin.md#python-model-imports) before checking
your application. Install the [runtime dependencies](support.md#http-bindings-and-runtime-requirements)
for the generated library, plus mypy and any enabled
[telemetry dependencies](python-opentelemetry.md).

For a client generated under `src/generated`, run this from `src`:

```sh
mypy --strict --explicit-package-bases generated
```

Expect no type errors. Don't add namespace initializers or enable
experimental typing features. The shared validator supports Pydantic
2.13.4 and 2.14.4. If you compare builds with telemetry on and off, check
fresh trees with the same dependency lock.

- **Calling a known operation:** use the generated method. A method with
  only empty success returns `None` but still checks the status. Other
  methods retain the declared output, error alternatives and any allowed
  `None`. A buffered blob returns Python `bytes` even with a model named
  `bytes`. Streaming success gives you a byte iterator inside the context
  manager.
- **Parsing a response yourself:** `client_response.get_item_binding.parse(response)`
  selects the typed validator by status for `GetItem`. Sync and async
  methods share a `ResponseBinding`. Identical response contracts reuse
  the same object; a different status or static header can change the binding.
  For streaming downloads, the transport yields the success iterator.
  The binding parses only the modeled alternatives, not that iterator.
- **Selecting by name:** use
  `parse_client_response(response, OPERATION_HTTP_BINDINGS[name])` from
  `client_response` and `operation_bindings`, respectively. Pass
  `blob_status=200` for a buffered blob whose success status is 200.
  The return type is `object`; narrow it yourself. The service-level
  `model_validation.validate_api_model` likewise accepts a class or a
  union such as `Item | int` and returns `object`.

For annotations, `client.operation_bindings` exports
`ClientOperationHttpBinding` as an alias of the shared binding class.
Use a generated union module's `validate_<union>` helper when you need
the specific union type instead of `object`.

Keep the Smithy and Python operation names unique across route groups.
`GetItem` and `get_item` are keys for the same operation. If a second
operation claims either key, generation reports the conflict; rename one.

Import models called `ResponseBinding`, `parse_client_response` or
`ClientResponseError` from their own model modules, not the parser module.
The client uses a qualified ID such as `events#__empty__` for a model named
`__empty__`; the short key means an empty response. Use
`binding.operation.variant_for(value)` to distinguish a model instance
from `None` when both are valid.
