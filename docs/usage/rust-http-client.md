# Rust HTTP clients and request bindings

Start with an existing crate and [Smithplates](rust-install.md).
Select **one service per output entry**. Choose `rust.http.client`
by the response the service sends:

| Goal | `client` | What to include |
| --- | --- | --- |
| Call a [JSON API](#configuration) from Tokio | `{}` (default: async reqwest) | `mod.rs` with serde models, async methods and typed errors |
| Build [GET requests](#get-payloads) for your own transport | `{"bindingsOnly": true}` | `bindings.rs` alone; standard library only |
| Make [blocking GET calls](#blocking-ureq) | `{"httpLibrary": "ureq", "mode": "sync"}` | `mod.rs` with bindings, client and runtime |

An ordinary JSON `GET` such as the [tutorial's `HealthCheck`](../tutorials/http.md#author-an-http-model)
needs **reqwest**. The other two choices require an unauthenticated GET
with one required `Document` or `Blob` payload. [Check all GET limits](#get-payloads)
before switching.

## Configuration

Use the [`example#Catalog` model](../../templates/rust/tests/http-json-client-api/smithy/smithy-files.smithy)
or an `@httpService` with at least one supported input, output or error
model. For another service, [add an entry](configuration.md#output-entry-fields)
with a different directory. Save **`settings.json`** for the catalog:

```json
{
  "rust": {
    "http": {
      "rootNamespace": "catalog",
      "client": {},
      "outputs": [{
        "services": ["example#Catalog"],
        "sourceOutputDir": "src/generated",
        "testOutputDir": "test"
      }]
    }
  }
}
```

[Generate into a new directory](rust-run.md) and copy `src/generated/catalog/`
from the output root to that relative path in your crate. Keep `mod.rs`,
`client.rs`, `models.rs`, `http_problem.rs` and `runtime.rs` together.
`rootNamespace` supplies the last directory. The generator doesn't create
a crate.

**`Cargo.toml` fragment under `[dependencies]`** for Rust 1.101.0, edition 2024:

```toml
reqwest = { version = "=0.13.5", default-features = false, features = ["json", "query", "rustls"] }
serde = { version = "=1.0.230", features = ["derive"] }
serde_json = "=1.0.151"
tokio = { version = "=1.53.1", features = ["rt-multi-thread", "macros", "time"] }
```

## Construction and calls

Include the module from `src/lib.rs` or `src/main.rs`. Here is a complete
`src/lib.rs` for the catalog example:

```rust
#[path = "generated/catalog/mod.rs"]
pub mod catalog;

use catalog::client::{Client, GetItemError};
use catalog::models::{GetItemInput, Item};
use std::time::Duration;

pub async fn lookup(client: &Client) -> Result<Item, GetItemError> {
    let input = GetItemInput {
        id: "a/b ?#é".into(),
        filters: Some(vec!["a & b".into(), "é".into()]),
        request_id: Some("request-1".into()),
    };
    client.get_item(&input, Some(Duration::from_secs(10))).await
}
```

Run `cargo check` from your crate root. It should resolve `catalog` and
type-check the method without making an HTTP request. Keep your application's
`Cargo.lock`. A missing module usually means the copy omitted the
`catalog/` directory or one of its files.

**Fragment — inside an async function** returning `Result` with an error
type that accepts the generated errors. Replace the URL with your test API.

```rust
let client = Client::new("https://api.example.com/base/")?;
let item = lookup(&client).await?;
```

The catalog's public `GetItem` retains `/base`, encodes the label as one
segment and repeats the query key. Check your test server for this request:

```http
GET /base/items/a%2Fb%20%3F%23%C3%A9?filter=a+%26+b&filter=%C3%A9 HTTP/1.1
X-Request-Id: request-1
X-Contract: catalog
```

Respond with 200 and `{"id":"item-1","wireName":"Book","state":"available"}`.
You should get `item.display_name == "Book"`.

### Reuse the client and bound each call

- Clone the client to share the connection pool. Use an HTTP or HTTPS base
  URL with a host, no embedded credentials, query or fragment. Supply raw
  label values; empty strings, `.` and `..` fail before sending.
- Pass a timeout as the final argument, or the only argument for an
  operation without input. `Some(duration)` covers transport preparation,
  network waits and reading the full body. It does not preempt synchronous
  code or time the final serde decode. `None` adds no generated timeout.
- Dropping the future, including a losing `tokio::select!` branch, stops
  local waiting. Check server state before retrying a mutation. Neither
  timeout nor cancellation proves rollback.
- The default transport disables redirects and automatic retries. If you
  replace the hidden `client.runtime.transport`, you own redirect, retry,
  proxy, TLS and logging policy. Use HTTPS for credentials and don't
  forward them across origins.

## Credentials

For a protected operation, implement `catalog::client::AuthProvider` and
set `client.auth_provider` before sharing the client. The hook receives
full operation and scheme IDs, not method names. Keep it nonblocking.

**Fragment — application credential adapter** for the example's `Secured`
operation. Supply a token from your application at runtime.

```rust
use catalog::client::{AuthProvider, TransportError};
use std::sync::Arc;

struct Bearer(String);

impl AuthProvider for Bearer {
    fn credential(&self, operation: &str, scheme: &str)
        -> Result<Option<String>, TransportError>
    {
        Ok(match (operation, scheme) {
            ("example#Secured", "smithy.api#httpBearerAuth") => Some(self.0.clone()),
            _ => None,
        })
    }
}

fn with_token(mut client: Client, token: String) -> Client {
    client.auth_provider = Some(Arc::new(Bearer(token)));
    client
}
```

`with_token(client, token).secured(None).await` sends `Authorization: Bearer …`.
Return a nonempty **unprefixed** value. The generated client supplies `Bearer`
or the modeled header API-key prefix. It also supports query API keys and
`@httpCookieAuth`. Use valid cookie octets: no spaces, controls, double
quotes, commas, semicolons or backslashes.

`Ok(None)` tries the next [modeled alternative](http-plugin.md#authentication).
The first available credential wins. With none, required auth fails with
`MissingCredentials` before I/O; `@optionalAuth` permits an anonymous call.
`@auth([])` skips the provider. A provider error stops the call. Credentials
cannot silently overwrite a conflicting header or modeled query parameter.

## Responses and diagnostics

Match the operation's `Result` rather than checking only for a 2xx status.
For `GetItem`, distinguish these cases:

| Result | Meaning |
| --- | --- |
| `Ok(item)` | The modeled success status and a valid `Item`. |
| `Err(GetItemError::NotFound(problem))` | Modeled 404. Inspect `problem.reason` from `X-Reason` and `problem.http_problem` from the flattened RFC 9457 fields. |
| `Err(GetItemError::Client(error))` | Transport or contract failure, including `UnexpectedStatus(code)` for an undeclared status, even another 2xx. |

Operation and service errors both become variants of `<Operation>Error`.
An operation named `Transport` uses `TransportOperationError` to avoid
`TransportError`. Status codes must identify variants unambiguously.

| Check | Rule |
| --- | --- |
| Body size | The runtime buffers successes and errors up to **1 MiB** by default. Set `client.runtime.max_response_bytes` before calling if needed. Oversize returns `ResponseTooLarge`. |
| Body shape | No output requires an empty body. Empty structures and header-only outputs can decode empty bodies. Other JSON needs valid syntax and required fields of the right types. |
| Dynamic headers | Headers replace same-named JSON fields. Missing required, malformed or repeated scalar headers fail decoding. Named scalar aliases work here, including on service errors. |
| Static headers | One exact value is required. Names ignore case, values do not. Missing, repeated (even identical) or conflicting comma-folded values return `InvalidBinding`. For a problem response, check `Content-Type: application/problem+json`. |

Generated error `Display` and `Debug` omit URLs, credentials, raw bodies
and typed payloads. Models don't derive `Debug`. If you log fields after
matching a variant, redact them yourself. `client::SERVICE_ID` and
`client::SERVICE_VERSION` identify the Smithy service, not your crate version.

## Supported subset and explicit exclusions

Check the whole service graph, including errors and nested collections.
Smithplates generates no Rust server, SQL code, blocking reqwest client
or WebSockets. These rules apply to ordinary reqwest JSON operations;
the only exception for raw response payloads is [GET payloads](#get-payloads).

| Area | Use | Generation rejects |
| --- | --- | --- |
| JSON values | Structures, optional members, string enums, externally tagged unions, lists, string-keyed maps, strings, booleans, integers, longs and documents | Recursion, sparse collections, sets, blobs, timestamps, byte, short, float, double, big numbers, `intEnum` and `@enum` |
| Members | Serde wire names, `@jsonName`, Rust keyword remapping, aliases resolved to underlying JSON types rather than newtypes | Defaults, `@length`, `@range`, `@pattern`, `@uniqueItems` |
| Requests | String, boolean, integer or long labels, headers and queries, repeated scalar queries, static headers, JSON documents, no body or a structure with `@httpPayload` and `@nestedProperties` | Enums as transport scalars, greedy labels, URI query literals, percent-escaped literal paths, query maps, prefix headers, raw or streaming payloads, signing, checksums and `@mediaType` |
| Responses | JSON structures, scalar and static headers, fixed status codes | Dynamic status codes, ambiguous statuses and response payload wrappers, even with header siblings |
| Names | One flat model set per service across Smithy namespaces | Duplicate or reserved names, colliding operation error names, and problem members redeclaring shared fields directly or via `@jsonName` |

Use the primitive types directly for request bindings rather than relying
on named aliases. Omitting an optional nested payload sends neither a body nor an implicit JSON
content type. Unknown JSON fields are ignored; unknown enum and union
variants fail decoding. Don't rely on this client as a general Smithy
constraint validator. If you need an excluded binding, compare the
[other HTTP targets](support.md#http-bindings-and-runtime-requirements).

## GET payloads

Use this checklist for [request-only bindings](#build-requests-without-a-transport)
and [blocking ureq](#blocking-ureq). Async reqwest also supports these
payloads, but returns the modeled structure and keeps typed errors.

| Check | Required contract |
| --- | --- |
| Operation | `@tags` and unauthenticated `GET`. No signing or WebSockets. Omit service and operation errors for bindings and ureq. |
| Request | Required string labels and string headers only. Optional headers can have string defaults. No body, queries, URI fragments or percent escapes. |
| Headers | Printable ASCII values. Leave `Host`, `Content-Length` and other transport headers unset. Avoid static header conflicts. |
| Status | One 2xx status with a body. No 204, 205 or extra empty success. |
| Response | One `@required @httpPayload` member targeting `Document` or `Blob`. No response headers, payload default, `@mediaType` or `@streaming`. |

If you see `expected a required document or blob @httpPayload without response headers`
for a JSON structure like `HealthCheckOutput`, use [async reqwest](#configuration)
with your service ID instead.

### Build requests without a transport

Save the raw [Files projection](https://github.com/Smithplates/smithplates-http-rust/blob/e77ea880ad9e08fd32d5b032ae6fd42f495e2c71/tests/fixtures/files.json)
as `model.json` and use this **`settings.json`**. Omit `httpLibrary` and
`mode`; `bindingsOnly` takes a Boolean, not a library name.

```json
{
  "rust": {
    "http": {
      "rootNamespace": "files",
      "client": {"bindingsOnly": true},
      "outputs": [{"sourceOutputDir": "src", "testOutputDir": "tests"}]
    }
  }
}
```

[Run the CLI](rust-run.md#run-directly) with a fresh output directory:

```sh
./tools/smithplates --settings settings.json --output out < model.json
```

Expect only `out/src/files/bindings.rs`. The `DownloadFile` ordering
warning is expected: the two routes reuse `FileInput` with different
label orders. Each constructor follows its own URI.

Copy `bindings.rs` to `src/files/` in a scratch crate. To check the request
without sending it, use this **`src/lib.rs`** and run `cargo test`:

```rust
#[path = "files/bindings.rs"]
pub mod bindings;

#[test]
fn check_request() {
    let input = bindings::FileInput {
        folder: "a/b".into(),
        file_key: "one/two+".into(),
        accept: None,
        request_id: None,
    };
    let request = bindings::describe_file("https://example.test/api", &input).unwrap();
    assert_eq!(request.method, "GET");
    assert_eq!(request.path(), "/api/folders/a%2Fb/files/one/two%2B");
    assert_eq!(request.headers[0].1, "application/json");
    assert_eq!((request.status, request.payload), (200, bindings::Payload::Document));
}
```

Use an HTTP or HTTPS base URL without credentials, a query or a fragment.
Pass raw label values. `{folder}` encodes `/`; `{fileKey+}` preserves
slashes between segments. The same field in a non-greedy label on another
operation encodes `/` again. `None` uses the modeled `Accept` default or
omits an optional header without a default. Invalid base URLs, empty or
dot segments and invalid header values return `BindingError`. Your transport
sends `method`, `url` and `headers`, checks `status`, limits reads and
decodes `payload` as JSON or raw bytes.

### Blocking ureq

For the same Files model, replace `rust.http.client` with
`{"httpLibrary": "ureq", "mode": "sync"}`. If you see `unknown deck variant 'ureq'`,
check `mode`. Don't put `ureq.sync` in `httpLibrary`. See
[Rust client options](configuration.md#http-settings).

Regenerate into a clean directory. Keep `bindings.rs`, `client.rs`,
`runtime.rs` and `mod.rs` together in `src/files/`. Add `ureq` and
`serde_json` to your crate as in the [blocking harness](https://github.com/Smithplates/smithplates-http-rust/blob/e77ea880ad9e08fd32d5b032ae6fd42f495e2c71/tests/sync/Cargo.toml).
You don't need Tokio or reqwest. Replace the scratch **`src/lib.rs`**
with this code and run `cargo check`:

```rust
pub mod files;

use files::{bindings::FileInput, client::{Client, TransportError}};

pub fn download(base: &str, input: &FileInput) -> Result<Vec<u8>, TransportError> {
    let client = Client::new(base)?;
    client.download_file(input)
}
```

`download_file` expects 206 and returns raw bytes. `describe_file` expects
200 and returns `serde_json::Value`. The client doesn't follow redirects.
Another status returns `TransportError::UnexpectedStatus(code)`. Set
`client.max_response_bytes` before calling to change the default **1 MiB**
limit. Oversize bodies return `ResponseTooLarge`; invalid JSON returns
`InvalidJson`.

Both GET clients check the status before reading the body. Undeclared
statuses return `UnexpectedStatus(code)` even for oversized or encoded
responses. Modeled reqwest errors retain the same limits as successes.

Keep automatic decompression off for both GET transports. For ureq, set
`default-features = false` and `features = ["rustls"]`. The clients request
`Accept-Encoding: identity` by default and return `Transport` for an
unexpected content encoding.

For the same service with async reqwest, use `client: {}` and the
[reqwest dependencies](#configuration). Pass `files::models::FileInput`
by reference and a timeout as in the [catalog example](#construction-and-calls).
Read `data` or `bytes` on the returned structure. The limit is on
`client.runtime.max_response_bytes`, not `client.max_response_bytes`.
