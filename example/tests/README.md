# Shared Petstore HTTP tests

Use one scenario to compare clients against the same server implementation.
The runner uses **existing generated code**. It doesn't rebuild the examples
or require a server on port 8080.

## Running tests

From `example/tests/` with Bash 4+, Python 3.12 and `uv`, run:

```bash
./run-tests.sh python python health-check
```

Arguments are **client, server, then optional case names**. Expect
`Server ready`, `PASS health-check` and `passed: 1  failed: 0`. Python is
the only server target. Each invocation starts it once on a free loopback
port with an isolated SQLite file, runs the selected cases and stops it.

To compare all ten cases, still from `example/tests/`:

```bash
./run-tests.sh python python
./run-tests.sh openapi-reference-python python
```

For TypeScript, add Node.js 22 and npm:

```bash
(cd ../typescript && npm install)
./run-tests.sh typescript python
```

If startup fails, [run the Python server directly](../python/README.md#run-the-server)
to see its logs. For a `FAIL`, rerun just the printed name. Filters match
exact filename stems, not globs. No matches or any failed case gives a
nonzero exit. After generator changes, [regenerate Petstore](../petstore-smithy-spec/README.md#regenerate-the-petstore-examples)
before comparing clients.

## Cases

| [Case name](cases/) | What to look for |
| --- | --- |
| `health-check` | `HealthCheck`: `GET /health` returns 200 and `{"status":"ok"}` |
| `http-response-bindings` | `Cache-Control` on health, `ETag` on `CreatePet`, raw `ResolvePetLocation` 302 with `Location` and missing-pet 404 |
| `category-lookup` | `GetCategory` reads the seeded category and store; a missing category returns 404 |
| `order-lifecycle` | `PlaceOrder`, capture the ID, `GetOrder`, then check a missing ID |
| `order-fulfillment-states` | `GetOrder` for seeded `pending`, `shipped` and `delivered` lines |
| `pet-crud-lifecycle` | `CreatePet`, `GetPet`, `UpdatePet`, `DeletePet`, then verify 404 |
| `pet-not-found` | Missing pet on read, update and delete |
| `pet-attribute-color`, `pet-attribute-weight`, `pet-attribute-vaccinated` | Round-trip `color`, `weight_kg` and `vaccinated` across creates and updates |

These scenarios touch all nine REST operations, not the `PetEvents`
WebSocket. See [the Python WebSocket test](../python/tests/test_websocket.py).
They don't establish coverage of validation errors, category/order error
bodies, every enum value, photo uploads, explicit adoption timestamps,
joined owner/profile data or multi-line orders. Sending `metadata` doesn't
check that the server stores it.

## Test case format (`smithystache.example.test-case/v1`)

The [case files](cases/) are [pinned compatibility references](../../docs/contributing/rust-parity.md).
Keep their historical schema ID. For new behavior, add a separate test,
for example in the [Python API suite](../python/tests/test_api.py), rather
than editing the baseline to match a client.

Read [pet-crud-lifecycle](cases/pet-crud-lifecycle.case.json) alongside
the [JSON Schema](schema/test-case.v1.schema.json):

- `schema`, `name` and ordered `steps` are required. The `name` matches
  the filename without `.case.json`. `description` and `variables` are optional.
- Each `request` supplies `operationId`, `method` and `path`. Keep
  `pathParameters` keyed by the OpenAPI name, such as `petId`, for the
  typed OpenAPI adapter. The schema also allows `headers`, `json` and
  `body`; the current adapters send JSON, not arbitrary raw request bodies.
- `transport` defaults to `client`. Use `raw` to inspect HTTP directly,
  as in the [redirect steps](cases/http-response-bindings.case.json).
- `expect` requires `status` and may check `headers`, `json` or `body`.
  `capture` maps names to response paths, for example `{"pet_id":"$.id"}`.
  Captures resolve before that step's expectations, so `${pet_id}` can
  appear in its `ETag` check and in later requests.

### Server context

The [Python launcher](targets/python/start_server.py) writes `base_url`
and a `variables` object containing `seed_category_id`, `order_pending_id`,
`order_shipped_id` and `order_delivered_id`. A case can bind
`"category_id": "${server.seed_category_id}"` and use `${category_id}` in
its steps. Captures belong to one case, not the shared server.

### Flexible JSON expectations

Objects match only the fields named in `expect.json`. Use `{"$exists":true}`
to require a key, `{"$type":"integer"}` or `{"$type":"boolean"}` for a
scalar type, and `{"$type":"string","$minLength":1}` for a nonempty string.
Omit `$minLength` to allow empty strings.

## Adding a language target

Implement the relevant executable under `targets/<name>/`. The
[target resolver](lib/targets.sh) checks each role separately.

- **Server:** `start-server.sh <context-file> <pid-file>` starts an isolated
  server, waits for health, writes the context JSON and PID, and prints
  the base URL to stdout. The runner uses the PID for cleanup.
- **Client:** `run-case.sh <case-file> <server-context-file>` executes the
  ordered steps, checks responses and exits nonzero on failure.

The [shared Python runner](lib/http_case.py) reads the case and server
context once, resolves variables, sends raw requests without following
redirects, applies captures and checks expectations. Each Python adapter
runs in its own `uv` project, reuses one session for the case's `client`
steps and converts responses and errors to `StepResult`.
The [Smithplates adapter](targets/python/run_case.py) uses generated
operation bindings and response parsing. The [OpenAPI adapter](targets/openapi-reference-python/run_case.py)
calls `DefaultApi` methods. [TypeScript](targets/typescript/run_case.ts)
implements the case format independently.

Start with `health-check`, then run the complete suite to exercise seeded
IDs, captures and redirects.
