# Smithplates

Rust generator for Smithy SQL schema/migration and HTTP service/client output.
Bundled templates today: **Java** (JPA entities), **Python** (SQL + FastAPI server + HTTPX/HTTPX2 client),
**TypeScript** (HTTP client via axios or fetch), plus **Rust** async reqwest,
GET request bindings and blocking ureq clients.

## Conventions

Follow [`.cursor/rules/`](.cursor/rules/) — start with [`smithplates-build.mdc`](.cursor/rules/smithplates-build.mdc) and [`code-design.mdc`](.cursor/rules/code-design.mdc). Update user docs under [`docs/usage/`](docs/usage/) and contributor docs under [`docs/contributing/`](docs/contributing/) when behavior or integration steps change.

Keep Smithplates self-contained and domain-neutral. Do not reference downstream repositories, their names, or their issue/PR numbers in Smithplates code, tests, documentation, changelogs, commit messages, or pull requests; describe motivations and examples as generic consumer requirements instead.

## Reference docs (fetch on demand)

* [`module-layout.md`](.ai-doc-reference/module-layout.md) — Rust workspace responsibilities and template roots; read when adding or moving code
* [`golden-template-tests.md`](.ai-doc-reference/golden-template-tests.md) — golden fixture layout, variant registration, refresh commands; read when changing codegen output or template tests
* [`plugin-consumer-config.md`](.ai-doc-reference/plugin-consumer-config.md) — language-first settings and Java `run::` configuration; read when wiring consumers
* [`codegen-output-deck.md`](.ai-doc-reference/codegen-output-deck.md) — `outputs.json` artifact-deck JSON contract (schema, bindings, path placeholders, verbatim-copy rule); read when adding/editing bundled artifacts or a new language's deck
* [`codegen-core.md`](.ai-doc-reference/codegen-core.md) — neutral IR, planner, strategies and typed views; read when changing generator or renderer code
* [`cad-contract.md`](.ai-doc-reference/cad-contract.md) — Conceptual Architecture Document schema for architecture skills

## Human docs

* [`docs/usage/`](docs/usage/) — plugin configuration and generated-code usage
* [`docs/contributing/`](docs/contributing/) — validate commands, CI, architecture ([`CONTRIBUTING.md`](CONTRIBUTING.md) for `./validate` targets)
* [`CHANGELOG.md`](CHANGELOG.md) — release history and migration notes (keep current with user-visible changes)

## Rust cutover

* Run `./validate` at the repository root or `./validate --target generator`
  for the Rust workspace. Run Cargo commands from `rust/`.
* `Generator` links the [HTTP, SQL and JPA providers](docs/contributing/architecture.md#provider-boundaries).
  Keep `providers::Composition` explicit for host-supplied files. Change
  provider code and resources at the source, not in the aggregate mirrors.
  Update [pins, mirrors and locks together](docs/contributing/rust-distribution.md#update-provider-pins).
* `rust/traits/models` mirrors three HTTP and two SQL IDLs. Keep their names,
  bytes and `MODELS` order. Java Smithy imports them and sends JSON on stdin.
  Rust hosts register `MODELS` and call `Generator` directly.
* Keep effective applied traits and exact numeric values in the neutral model.
  Consumers interpret their own traits in templates.
* Bundled `.ssp` deck entries are stable dispatch keys. The Rust renderers
  use typed helpers and Askama derives. Check consumer `.askama`, `.j2`
  and `.txt` sources and includes in process, including unvisited branches.
  See [custom templates](docs/usage/rust-custom-templates.md).
* Check all output paths and validate before publishing. Preserve identical
  cross-pass artifacts, report conflicting writes and skip self-referential
  foreign keys in DDL dependency ordering.
* Use the [parity guide](docs/contributing/rust-parity.md) for the pinned
  Scala baseline and [distribution guide](docs/contributing/rust-distribution.md)
  for protected Rust tags and offline verification. Keep the inventory in
  build evidence only. Publication and registration run in separate protected
  jobs without a checkout. Manual runs are rehearsals.

## Decisions log

* **SQL baselines:** projected ASTs omit the generator version. `migrationDiff.baselineStorage` defaults to `legacy` (one-hop foreign key storage). Use `current` for transitive UUID snapshots. Keep the new projection strict in both modes. See [forward migrations](docs/usage/sql-plugin.md#forward-migrations).

* **Python OpenTelemetry:** resolve `openTelemetry` per signal before planning SQL, HTTP server and HTTP client output. Enabled targets append verbatim provider-owned helpers from `templates/python/src/http/telemetry/outputs.json` and `templates/python/src/db/telemetry/outputs.json` under `smithplates/codegen/` relative to the source output directory. Keep helper bytes independent of target settings; pass flags at generated call sites. Applications own providers. Verify enabled output with `language-test-harnesses/python-otel/run-tests.sh` and disabled compatibility with the existing goldens. See [the instrument catalog](docs/usage/python-opentelemetry.md).

* **Rust HTTP clients:** one selected service per output entry. Default to async reqwest with flat models. For the GET subset, `bindingsOnly: true` emits only `bindings.rs`; `httpLibrary: "ureq"` requires `mode: "sync"`. Keep transport-specific tests in the Rust provider and run `./validate --target rust` here for the reqwest fixture. See [usage](docs/usage/rust-http-client.md) and [development](docs/contributing/rust-http-client.md).

### Historical Scala implementation (through v0.12.1)

The following records describe the retired modules and SSP renderer at
[the reference tag](https://github.com/Jacoby6000/Smithplates/tree/v0.12.1).
Use the Rust guides above for current interfaces and commands.
* **Language-neutral codegen epic (`#34`, closed via `#35`–`#42`):** `smithplates-codegen-core` owns `NeutralType` / `Model` / `ModelSet` / `ServiceModel` / `OperationModel`, `TypeUsageAnalyzer`, declarative `NamingStrategy` → `Conventions`, `TypeRenderer`, and `CodegenPlanner` over `outputs.json` decks. Feature extractors (`HttpCoreModelExtractor`, `SqlCoreModelExtractor`) lower Smithy into parametric feature metadata; `SystemValidator` is the holistic post-extraction gate (model-set + service validators, duplicate ids, cyclic aliases, unresolved operation refs).
* **Domain-neutral applied traits:** neutral metadata carries every effective Smithy trait on represented services, operations, models, fields, union variants, and enum values as `AppliedTrait` / recursive `SmithyNodeValue`. Populate it with `Shape.getAllTraits`; consumer-specific trait interpretation stays in consumer SSP, never in Smithplates.
* **HTTP core extraction (`#36`):** `HttpCoreModelExtractor.extract` always runs `SystemValidator` (including `HttpCoreMetaValidator` for response status codes and `@websocket` shape rules). Operation-bound shapes get `HttpRequestMeta` / `HttpResponseMeta` from legacy HTTP binding IR via `HttpCoreMetaBuilder`; nested shapes get `HttpNestedField`.
* **SQL core extraction (`#36`):** `SqlCoreModelExtractor` lowers member types and `SqlTableMeta` (table name) for structural `SystemValidator` checks. DDL and derived-query rendering still read legacy `SqlSchema` / `SqlServiceIr` alongside the neutral model set.
* **SQL cutover (`#39` / `#42`):** SQL bundled output expansion uses `CodegenOutput` decks and `CodegenPlanner`; all db SSP templates render through `SqlNeutralServiceTemplateAttributes` (`TemplateView[ServiceModel[SqlServiceMeta, SqlOperationMeta], SqlMeta]` enriched at render time). Python-specific Scala helpers (`SqlCodegenPythonImports`, snake-case helpers, etc.) were removed; import formatting and casing live in SSP preambles. `SqlShapeIr` remains in context enrichment (for example `SqlCodegenUuidTypeNames`). **Exception:** Python SQL `enum` / `intEnum` artifacts are still rendered by a Scala side path (`string_enum` / `int_enum` in `SqlServiceCodegenRenderer.renderEnumArtifacts`), not by `outputs.json` model bindings.
* **HTTP cutover (`#40` / `#42`):** HTTP server/client/route-group expansion uses `CodegenOutput` decks and `CodegenPlanner`; all bundled HTTP SSP templates render through neutral `TemplateView` with `HttpNeutralModelTemplateAttributes`, `HttpNeutralServiceTemplateAttributes`, or `HttpNeutralRouteGroupTemplateAttributes`. `TemplateView` carries `typeRenderer: TypeRenderer` wired from `base_config.json` via `ConfigurableTypeRenderer`. The legacy HTTP bridge (`HttpCodegenTemplateView`, `HttpModelTypeNames`, package-name helpers) is removed.
* **Consumer-declarable outputs (`#41`, closed):** `additionalTemplatesDirectory` on `smithplates.<lang>.{sql,http.server,http.client}` loads a consumer `outputs.json` deck appended to bundled defaults; `overrides` replaces bundled outputs by id; `enableExternalTemplates` gates filesystem template directories. Consumer-deck static file copy (`CodegenStaticOutput`) and filesystem static copy are not wired yet. Duplicate resolved output paths are detected at codegen (plan/render) time.
* **Artifact decks are JSON, not Scala (HTTP and SQL service artifacts):** every bundled output deck is an `outputs.json` resource sitting beside that language's templates (`templates/python/src/http/{server,client,models}/outputs.json`, `templates/python/src/db/outputs.json`, `templates/typescript/src/http/**/outputs.json`), decoded by `planning/config/CodegenOutputDecoders` + `CodegenOutputDeck` in codegen-core. Deck composers load JSON rather than hardcoding per-language artifact tables; `CodegenOutputDeckLoader.load(templateDirectory, classLoader)` derives the resource path from the (language-encoding) template directory (`<dir>/outputs.json`), and the default template dir comes from `languageId`. A missing deck is a validation error ("missing codegen output deck: …"); a present deck whose referenced `.ssp` templates are absent is a separate "missing required templates" error. Copy-verbatim resources are identified language-neutrally by *not* ending in `.ssp`. A custom `templateDirectory` must ship its own `outputs.json` deck. **Caveat:** SQL string/int enum files remain outside the deck (see SQL cutover note above).

### Generated code contracts

* **HTTP `@httpProblem` base model:** smithplates emits one shared `HttpProblem` model under `{rootNamespace}/smithplates/codegen/http/` (Python `http_problem.py`, TypeScript `httpProblem.ts`; Smithy namespace `smithplates.codegen.http`, aligned with the trait). `@httpProblem` error structures extend it; consumer structures named `Problem` are allowed when unrelated.
* **TypeScript HTTP clients:** bundled under `templates/typescript/` with `httpLibrary` `fetch` or `axios`. Client-only — no bundled TypeScript SQL or HTTP server. See `example/typescript/` and golden cases under `templates/typescript/tests/`.
* **Python HTTP clients:** emit registries, route-group clients, WebSocket clients, and transport helpers together in each service's `client/` package. Bundled `httpLibrary` values are `httpx` (default) and `httpx2`; both support `async`, `sync`, and `both` modes. Templates render the selected package name directly, so client, response, exception, and transport objects must come from the same library.
* **WebSockets (`@websocket`):** bidirectional endpoints on `@httpService` operations (requires `@http` URI + `@tags`). Python FastAPI emits `websocket_routes.py`; Python and TypeScript clients emit websocket client modules. REST route/client generation skips `@websocket` operations.
* **`@sqlAutoIncrement`:** Integer table members map to SQLite `INTEGER PRIMARY KEY AUTOINCREMENT` / Postgres `GENERATED ALWAYS AS IDENTITY`; omitted from derived inserts; synthesized PRIMARY KEY clauses skip columns that already declare PK inline.
* **`@nestedProperties` body binding:** a single `@httpPayload` member with Smithy `@nestedProperties` becomes `HttpOperationBodyBinding.NestedDocument` — wire body is the payload target; the outer input shape is reconstructed for service dispatch.
* **Example SQL fixtures:** `sync_smithplates_output` copies the generated root
  `tests/conftest.py` along with generated namespace tests. The root SQL fixture
  is generator-owned; example HTTP fixtures belong in their own test modules.
* **`{{serviceModuleName}}` in service-scoped paths (v0.5.0):** service-scoped artifacts (`app_factory`, `app_services`, `apis/`, `clients/`, etc.) use `{{serviceModuleName}}/` in their output path, producing a per-service subdirectory under the namespace dir. This eliminates the need for per-service `packageName` overrides in `smithy-build.json` or post-generation directory merging — a single output entry with no `services` filter produces the correct layout naturally. Model artifacts (shared across services) stay at `{{smithyNamespaceDir}}` (no `serviceModuleName`) via `binding: { type: "model" }`. Template helpers `servicePackageName(ctx)` / `serviceModuleDir(ctx)` wrap the service-scoped package/module logic; `packageSeparator` on `Conventions` delegates to `strategy.packageSeparator`.
