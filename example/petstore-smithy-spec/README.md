# Petstore Smithy model

Start with the [Petstore service](petstore/api/http-service.smithy) to find
an operation. The [Python](../python/) and [TypeScript](../typescript/)
builds read `petstore/`. The [OpenAPI export](../openapi-reference-python/)
reads just `petstore/api/` and the HTTP traits.

## Layout

| Namespace | File | What to inspect |
| --- | --- | --- |
| `petstore.api` | [api.smithy](petstore/api/api.smithy) | REST bindings, `UpdatePet`'s nested payload and the `PetEvents` WebSocket |
| `petstore.api` | [api-types.smithy](petstore/api/api-types.smithy) | Wire types, enums, errors and unions |
| `petstore.db` | [database.smithy](petstore/db/database.smithy) | Tables, `OrderLine.id` auto-increment, derived writes and joins |
| `petstore.db` | [db-types.smithy](petstore/db/db-types.smithy) | Stored enums, `PetTags`, `PetHighlight` and `FulfillmentState` |

The [Python adapter](../python/src/server/repository_service.py) translates
between namespaces. These five files are [pinned compatibility inputs](../../docs/contributing/rust-parity.md),
not generated output. Copy them to your own project to experiment. To check
the references without building, run `python3 scripts/rust-parity/audit-baseline.py`
from the repository root with Git and Python 3. Expect `Verified v0.12.1
references`; investigate any changed or missing tree before rebuilding.

## Regenerate the petstore examples

From a clean repository root with the [build tools](../README.md#build-tools),
run **one** of these commands. Both replace generated output:

```bash
# Build the generator in this checkout.
./scripts/run-example-build.sh all
```

```bash
# Use smithplates already installed on PATH instead of Cargo.
SMITHPLATES_BIN="$(command -v smithplates)" ./scripts/run-example-build.sh all
```

Use `python`, `typescript` or `openapi-reference-python` instead of `all`
to rebuild one consumer. `all` excludes [Python telemetry](../python-otel/).

For Python and TypeScript, the [renderer](../../scripts/render-smithy-build.sh)
extracts `plugins.smithplates` from each `smithy-build.json.template` into
`build/smithy/settings.json`. It adds the [trait imports](../../rust/traits/models/)
and `run::smithplates` to `smithy-build.json`. Java Smithy sends the model
to the Rust CLI. The build copies output from `build/smithy/source/smithplates/`
into the project. OpenAPI uses a [separate projection](../openapi-reference-python/README.md#regenerate).

Check `git diff -- example` for unexpected changes and rerun the reference
audit. A clean rebuild should leave the pinned trees unchanged. Next, run
the [shared HTTP scenarios](../tests/) or [full example checks](../README.md#check-all-petstore-projects).
