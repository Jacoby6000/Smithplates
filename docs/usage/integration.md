# Connect HTTP routes to SQL repositories

Generate FastAPI routes, HTTP clients and Python repositories from one
Smithy projection. You implement the service methods and translate between
HTTP and SQL types. Follow [Petstore](../../example/python/) for a complete
application, or start with the [single-feature examples](getting-started.md).

## HTTP and SQL model separation

Use separate namespaces **and separate shapes**. Don't reuse a table as a
request body or import a database enum into an API model. Otherwise a wire
change can require a data migration, or an internal column can become public.

| Contract | Petstore source | What belongs there |
| --- | --- | --- |
| HTTP | [`petstore.api`](../../example/petstore-smithy-spec/petstore/api/) | Requests, responses and errors. Mark the service `@httpService` (default `serialization: "json"`), and operations with `@http` and `@tags`. |
| SQL | [`petstore.db`](../../example/petstore-smithy-spec/petstore/db/) | `@sqlTable` structures, key and column traits, JSON storage, `@sqlService` and its derived operations. |
| Application | [`server/`](../../example/python/src/server/) | Domain decisions, mappings, transaction boundaries, startup and shutdown. Keep this code outside generated directories. |

For example, define `PetStatus` in both namespaces. A request carries a
text `category_id`; a repository expects `uuid.UUID`. The API can expose
a list of tags even if storage wraps it in `PetTags`. Keep HTTP-specific
[problem details, static headers, payloads and WebSockets](http-plugin.md)
on the API side.

## Prepare one application build

Use the [tutorial project and `smithy-build.json`](getting-started.md#connect-java-smithy-to-the-cli).
Put application sources under `model/api/` and `model/db/`. For Petstore,
copy the two directories from [the shared specification](../../example/petstore-smithy-spec/petstore/).

Save **`settings.json`** beside `smithy-build.json`. SQL and HTTP each
have `outputs`; the server and client share `http.outputs`. For a smaller
Python-only build, see [combined settings](configuration.md#sql-and-http-together).

```json
{
  "python": {
    "sql": {
      "sqlite": {"enable": true, "migrationLocation": "db/migrations/sqlite"},
      "postgres": {"enable": true, "migrationLocation": "db/migrations/postgres"},
      "outputs": [{"sourceOutputDir": "src/generated", "testOutputDir": "tests"}]
    },
    "http": {
      "server": {},
      "client": {},
      "outputs": [{"sourceOutputDir": "src/generated", "testOutputDir": "tests"}]
    }
  },
  "typescript": {
    "http": {
      "client": {"httpLibrary": "fetch"},
      "outputs": [
        {"sourceOutputDir": "typescript/src/generated", "testOutputDir": "typescript/tests"}
      ]
    }
  }
}
```

Run beside `smithy-build.json` with an empty build directory to avoid stale modules:

```sh
smithy build --projection source --plugin smithplates
```

If you already have the projected `model.json`, use
`./tools/smithplates --settings settings.json --output out < model.json`
instead.

### What this generates

For Petstore, look under `build/smithy/source/smithplates/` (or `out/`
for the direct command):

| Path | What to use |
| --- | --- |
| `db/migrations/{sqlite,postgres}/v1_initial_schema.sql` | A full snapshot for each database, not two scripts for one database |
| `src/generated/petstore/db/` | SQL dataclasses, protocols, driver implementations, transaction helpers and migration services |
| `tests/conftest.py`, `tests/petstore/db/` | Shared SQL fixtures and generated integration tests. Keep the root fixture; put HTTP fixtures in their own modules. |
| `src/generated/petstore/api/` | Pydantic models. `petstore/` beneath it holds the FastAPI app factory, protocols, routes, WebSocket handlers and HTTPX client. |
| `typescript/src/generated/petstore/api/` | TypeScript models and the service's Fetch client |

Put `src` on Python's import path, not `src/generated`. Preserve each
generated tree, including shared helpers such as `smithplates/codegen/http/`
for `HttpProblem`. Python `packageName` overrides change imports, not the
Smithy namespace directories. Check [configuration](configuration.md)
before splitting outputs. You can add [Java entities](java-jpa.md) with
matching dialect paths or a [Rust client](rust-http-client.md) for a
supported service. Don't list files individually; the bundled `outputs.json`
decks select them.

## Wire the application

1. **Open the database before accepting requests.** Choose one driver.
   [Initialize an empty database](sql/migrations.md#initialize-a-database)
   or [apply pending revisions](sql/migrations.md#apply-only-pending-revisions), then
   construct repositories on the connection. Close it on shutdown. See
   [Petstore's database setup](../../example/python/src/server/database.py).
   For multiple writes, [pass the same transaction](sql/repositories.md#group-calls-in-one-transaction).
2. **Translate at the repository boundary.** In
   [`repository_service.py`](../../example/python/src/server/repository_service.py),
   `create_pet` converts the status with `DbPetStatus(request.status.value)`,
   parses UUID references, wraps tags and returns `str(created.id)`.
   `get_pet` builds a `PetDetail`, not a database row. An invalid reference
   on create produces HTTP 422; an invalid lookup ID returns `None`.
3. **Implement the generated route protocols.** In
   [`api_adapters.py`](../../example/python/src/server/api_adapters.py),
   `PetsApiService.get_pet` maps `None` to `PetNotFound` and a hit to
   `GetPetOutput`. Supply those implementations and WebSocket handlers to
   the generated app as in [`app.py`](../../example/python/src/server/app.py).
   Don't edit generated routes to import repository classes.
4. **Verify both sides.** Run the [repository tests](sql/repositories.md#run-the-generated-tests)
   against disposable databases. Then use an HTTP client to create a pet,
   read it by its returned ID and check a missing ID returns 404. Compare
   the [API tests](../../example/python/tests/test_api.py) and
   [WebSocket tests](../../example/python/tests/test_websocket.py).

For upgrades, save the prior projection outside `model/` and configure
[`python.sql.migrationDiff`](sql-plugin.md#forward-migrations). Handle
unsafe changes with a [manual revision](sql/migrations.md#manual-revisions).
If you choose the [ordered runner](sql-plugin.md#ordered-migrations),
package the original snapshot and subsequent scripts in one flat directory
per dialect. Keep rebuilt snapshots separate.

## OpenAPI projection transforms

Keep this application build on the original model. For an [OpenAPI export](openapi.md),
stage **only the API sources** and their imports with `smithplates --openapi`.
Run Smithy's OpenAPI plugin in a second build against the staged `model.json`
alone. A sibling plugin in the first build can't see the child's edits.

### OpenAPI Generator coordination

Smithplates clients come directly from the Smithy service. They don't need
an OpenAPI document. To compare an independent client, run OpenAPI Generator
on the exported document in a separate package, as in
[the Python reference project](../../example/openapi-reference-python/).
Run both clients against the same server. Don't assume a retained HTTP
path describes WebSocket frames or reproduces Smithplates-specific bindings.
