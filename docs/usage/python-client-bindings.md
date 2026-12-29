# Python HTTP client bindings

These bindings apply to sync and async clients with `httpx` or `httpx2`.
Select the library under [`python.http.client`](http-plugin.md#configuration)
in `settings.json`. [Load the trait models](rust-run.md#run-with-java-smithy)
during assembly and import the [client traits](../../rust/traits/models/smithplates.codegen.http.client-bindings.smithy)
from `smithplates.codegen.http`.

## Standalone type checking

For a package emitted under `src/generated`, run
`mypy --strict --explicit-package-bases generated` from `src` with the
client dependencies installed. The namespace packages need no extra
`__init__.py` files. Methods with only an empty success return `None`.
Modeled responses retain their declared types, including any modeled errors.
The client still parses the response and checks its status in both cases.

Sync and async clients share a typed binding for each operation. Operations
with identical response contracts share the same binding object. For example,
`get_item_binding.parse(response)` selects the validator by HTTP status and
returns the declared output or modeled error. A streaming success yields a
byte iterator directly. Header-only responses go through model validation
even when all bound headers are absent: optional fields receive defaults and
missing required headers raise `ValidationError`.

Regenerate the client modules together. Code that selects operations by name
can still call `parse_client_response(response, OPERATION_HTTP_BINDINGS[name])`.
Its static return type is `object` because the operation is chosen at runtime.
Catch `client_response.ClientResponseError` for unknown model types. A model
with that name remains available from its own module. Client bindings use
the full shape ID for a model named `__empty__` because the short name
denotes an empty response. `binding.operation.variant_for(value)` distinguishes
the model from `None` even when the operation allows both.

For shapes named after implicit Python module attributes, use the `Model`
prefix in both the class and its snake-case module. For example, import
`from generated.events.model__name__ import Model__name__`. The response
key remains `__name__`.

Within each service, the Smithy operation names and generated Python method
names share one lookup table. If two operations claim the same key, generation
reports both IDs. Rename one operation even if the tags differ.

## JSON responses and empty success

Use `@httpPayload` for a structure returned directly as JSON. The client
returns that structure. If the output also binds response headers, the
client returns the output wrapper with the JSON value in the payload field.

Use `@jsonRoot` to keep a wrapper around a root list, scalar, map, or
object. Mark exactly one body member. Other members may bind headers.
The client validates the entire JSON value against the marked member,
including list elements. The field name is absent from the wire.

```smithy
@readonly
@tags(["records"])
@emptySuccess
@http(method: "GET", uri: "/records")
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

`browse()` returns `Page` for `[{"label":"one"}]`. `@emptySuccess` adds
HTTP 204 to the declared responses and `None` to the return type.
An undeclared 204 raises `KeyError` for JSON responses and `ValueError`
for binary downloads.
Trailing optional query arguments default to `None`, which omits the
parameter. A query argument before a required argument still needs an
explicit value or `None` to preserve positional calls.

## Repeated timestamp queries

Put `@httpQuery` on the input field. Put `@timestampFormat` on the list's
`member` or its timestamp target. Smithy rejects `@timestampFormat` on a
field targeting a list.

```smithy
structure SearchInput {
    @httpQuery("at")
    dates: HttpDates
}

list HttpDates {
    @timestampFormat("http-date")
    member: Timestamp
}
```

Pass a list of Python `datetime` values. The client sends one `at` parameter
per value, in order, as an HTTP date in GMT. The list member's format
overrides the timestamp target's format. With neither trait, the client
uses `date-time` (ISO 8601). For `epoch-seconds`, pass a list of floats.

## Multipart file upload

```smithy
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

`upload("data.zip", content)` sends one `archive` file part. The required
string sibling supplies the filename and retains its query, header, or
label binding. `@jsonName` overrides the part name. The blob's media type
defaults to `application/octet-stream`. Use a non-streaming, unsigned blob.
The HTTP library sets the multipart boundary. Telemetry uses `Content-Length`
when available without reading the upload.

## JSON request presence

Apply `@omitUnset` to an operation to omit fields left unset on request
models, including defaulted fields. Assigning the default explicitly sends
it. Use [@explicitNull](python-model-policies.md) on a member to require the
key even when its value is `None`. Other optional model fields set to
`None` remain omitted. The same rules apply to nested models.

Signed JSON requests always omit untouched defaults and preserve explicit
nulls, including optional fields and retained extras. They also send in-place
edits to default lists and maps. No `@omitUnset` annotation is needed.

```smithy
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

`EditInput(previous=None)` sends `{"previous":null}`.
