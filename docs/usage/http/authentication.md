# Authenticate HTTP requests and verify signed payloads

Use `@auth` to identify a caller. Use `@signedBy` to verify the exact
request body before decoding it. You can use both: FastAPI checks the
caller first. Your application decides what an identity may do.

Start with a [modeled HTTP service](../http-plugin.md#modeling). Put
`use` statements before your shapes and regenerate after changing the
model. Keep the bundled templates for authenticated or signed operations:
don't override their artifacts or replace the template root.

## Select authentication alternatives

Declare schemes on the service. Order them with `@auth`; an operation's
`@auth` **replaces** the inherited list. Use `@optionalAuth` on an
operation to allow missing credentials, or `@auth([])` to make it public.

**Fragment — Smithy service** with `Profile` and `PublicStats` already
defined as HTTP operations:

```smithy
use smithplates.codegen.http#httpService
use smithplates.codegen.http#httpCookieAuth

@httpService
@httpBearerAuth
@httpCookieAuth(name: "__Host-session")
@auth([httpBearerAuth, httpCookieAuth])
service DashboardApi {
    version: "1"
    operations: [Profile, PublicStats]
}

apply Profile @optionalAuth
apply PublicStats @auth([])
```

| Scheme on the service | Where the credential travels |
| --- | --- |
| `@httpBearerAuth` | `Authorization: Bearer …` |
| `@httpApiKeyAuth(name: "X-Key", in: "header", scheme: "Key")` | `X-Key: Key …`; omit `scheme` for a bare value |
| `@httpApiKeyAuth(name: "key", in: "query")` | Query parameter `key`; no prefix allowed |
| `@httpCookieAuth(name: "__Host-session")` | Named cookie. The scheme reserves the `Cookie` header. |

Generation rejects unsupported or unconfigured schemes and collisions
with modeled inputs. Two schemes can share a header only with distinct,
nonempty prefixes. For [WebSocket handshakes](websockets.md#python-handshake-authentication),
use bearer auth in Python or an anonymous connection.

## Verify callers on FastAPI

Pass `auth_verifier=` to `create_app` or `configure_services` when
[wiring the server](../http-plugin.md#application-wiring). Implement the
generated `AuthVerifier` protocol:
`async def verify(self, credential: AuthCredential) -> object | None`.
Inspect `credential.scheme_id` and `credential.value`. The ID is the
full trait ID, such as `smithy.api#httpBearerAuth` or
`smithplates.codegen.http#httpCookieAuth`. Return your identity on
success or `None` to reject that alternative.

Test the dispatch rules with local credentials. In the example, `Profile`
tries bearer before cookie. An operation without either `apply` statement
inherits required authentication.

| Test request | Expected dispatch |
| --- | --- |
| Valid credential | First verified alternative supplies `auth: AuthContext` with `scheme_id` and `identity`. |
| No credential on a protected route | 401; no handler call. |
| No credential on `Profile` | Handler receives `auth=None`. |
| Malformed or rejected credentials without a valid alternative | 401, even on `Profile`. Duplicate values for one credential are ambiguous and rejected. |
| Any call to `PublicStats` | No auth argument or verifier call. |

## Supply credentials on clients

- **[HTTPX or HTTPX2](../http-plugin.md#generated-client-output):** pass
  `auth_provider=` to `create_api_clients` or `create_sync_api_clients`.
  Implement `resolve_auth(scheme_id)` returning
  `AuthCredential(scheme_id, value)` or `None`. Supply the raw value,
  without `Bearer` or another prefix. Python can supply a cookie explicitly.
  It tries alternatives in order and raises `RuntimeError` before I/O if
  required auth has no usable credential.
- **[TypeScript Fetch](../typescript.md#authenticate-a-fetch-request):** call
  `createApiClients(baseUrl, fetch, provider)`. For bearer or API keys,
  implement `resolveAuth(schemeId)` returning `{ schemeId, value }`,
  `null` or `undefined`. Cookie auth sets `credentials: "include"` and
  leaves `HttpOnly` cookies to the browser. Without a usable alternative
  or a browser cookie scheme, required auth fails before sending.
  The bundled axios client doesn't support modeled auth.
- **[Rust reqwest](../rust-http-client.md#credentials):** supply a
  credential provider for the selected schemes.

## Signed request payloads

Use `@signedBy` only with bundled Python FastAPI and HTTPX or HTTPX2.
You own the algorithm, keys and replay policy. The signature covers
neither headers nor the URL.

**Fragment — Smithy REST input** for a `Receive` operation:

```smithy
use smithplates.codegen.http#signedBy

structure Notification {
    @required message: String
}

structure ReceiveInput {
    @required @httpHeader("X-Signature") proof: String
    @required @httpPayload @signedBy("proof") body: Notification
}
```

1. Reference the **Smithy member name**, `proof`, not `X-Signature`.
   Use a required string header, query or label sibling and one required,
   non-streaming payload. For a single path segment use a URL-safe proof
   such as Base64url; only a greedy label allows `/`. Check the
   [reserved headers and query rules](payloads.md#reserved-headers-and-queries).
   Don't reuse a signed input as a response, error or socket message.
2. Pass `signature_signer=` to the client registry or signed route-group
   client. Implement `def sign(self, payload: bytes) -> str`. The registry
   forwards the signer only to groups that need it. The signer receives
   the bytes the client sends and takes precedence over an explicit `proof`.
   Without a signer, supply `proof` yourself. A missing or blank proof
   raises `ValueError` before the client sends the request.
3. Pass `signature_verifier=` to `configure_services` or `create_app`.
   Implement `SignatureVerifier`:
   `async def verify(self, signature: str, payload: bytes) -> bool`.
   FastAPI documents the body and required proof in OpenAPI.
4. Send a signed `{"message":"ready"}`. Expect your handler to receive
   `proof` and a typed `Notification`. The server returns 401 for a
   missing verifier or a missing, blank, duplicate or rejected proof.
   A verified but invalid JSON body returns 422. A buffered request over the
   [size limit](payloads.md#binary-and-streaming-payloads) returns 413.

### Preserve signed values

| Input | Wire and validation behavior |
| --- | --- |
| JSON model | The client omits untouched defaults, sends explicitly supplied defaults (even empty collections), preserves explicit nulls and retained extras, and sends populated default lists or maps edited in place. An extra named like a Python field doesn't supply its wire alias. |
| Defaulted payload | Pass `None` to sign and send zero bytes, including for strings and enums. FastAPI verifies those bytes before validating the default. Non-null timestamp, document and blob defaults aren't supported. `@default(null)` clears an inherited default; the payload remains required. |
| `Document` | Top-level JSON `null` fails with 422, including for named documents. The OpenAPI schema excludes only root null. Nested nulls are allowed. |
| String | Clients send a JSON string. FastAPI also accepts UTF-8 `text/plain`; quotes are literal and an empty text body is an empty string. |
| Numbers | Modeled `BigDecimal` retains precision through nested range checks and dispatch, even outside float range. `Document` and retained extra numbers remain Python `int` or finite `float` and serialize as numbers. |

Clients raise `ValueError` before signing or sending non-finite JSON
numbers or unpaired Unicode surrogates, including keys, nested models and
extras. FastAPI returns 422 for invalid UTF-8, malformed JSON, bare `NaN`,
`Infinity` or `-Infinity` at any depth, unpaired surrogates (even in
overwritten values), overflow in `Float`, `Double` or `Document`, and
[constraint violations](../http-plugin.md#python-request-validation).
