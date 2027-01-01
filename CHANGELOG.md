# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Generate [Rust GET bindings](docs/usage/rust-http-client.md#get-payloads)
  with `rust.http.client.bindingsOnly: true` or a blocking client with
  `httpLibrary: "ureq"` and `mode: "sync"`. Async reqwest also supports
  these GETs with a required `Document` or `Blob` response payload.
- Combine [approved provider output](docs/usage/configuration.md#installed-providers)
  with bundled targets in one generation. Embedded callers supply provider
  results through `smithplates::providers::Composition`.
- Generate [forward SQLite and PostgreSQL migrations](docs/usage/sql-plugin.md#forward-migrations)
  from projected model changes with `python.sql.migrationDiff`. Use
  `@sqlManualMigration` to supply SQL or record completed work.
- Enable [ordered Python SQL migrations](docs/usage/sql-plugin.md#ordered-migrations)
  for SQLite and PostgreSQL to track file history and detect schema drift.
- Linux distribution builds stage the [standalone CLI and five trait IDLs](docs/contributing/rust-distribution.md#verify-standalone-files)
  with SHA-256 digests, byte sizes and a [verified executable manifest](docs/contributing/rust-distribution.md#inspect-the-executable-manifest)
  listing bundled languages, keywords and a link to the usage guides.
  [Protected tag runs](docs/contributing/rust-distribution.md#approve-publication-and-registration)
  can publish these files alongside the archives and request catalog review
  after separate approvals. Publication is disabled by default.
- Python SQL model modules expose [`validate_<union>`](docs/usage/sql-plugin.md#decoded-union-columns)
  for decoded JSON from custom queries.
- The Rust generator's [in-process API](docs/usage/rust-embedding.md)
  and [Java Smithy `run::` invocations](docs/usage/rust-run.md) share one
  projected-model API. The linked crates supply bundled resources. The
  generator checks consumer Askama sources in process. Existing Scala SSP
  sources need porting.
- [Inspect template bindings](docs/usage/rust-inspect.md) with `--inspect`.
  The Linux command works offline with no Rust installation.
- Edit [Python, TypeScript and Rust renderer sources](docs/usage/rust-custom-templates.md#edit-renderer-sources)
  with `templateSourcesDirectory`. The generator checks them at runtime,
  including protected HTTP models supplied by a SQL deck.
- Generate [Jakarta Persistence entities](docs/usage/java-jpa.md) from
  `@sqlTable` structures with `java.sql`, including models without a service.

### Changed

- The CLI and `Generator` now link [separate HTTP, SQL and JPA generators](docs/contributing/architecture.md#provider-boundaries).
  Keep existing language settings, the five trait imports and editable page
  paths. Rust clients still default to async reqwest.
- Standalone Rust HTTP, TypeScript HTTP and Java JPA no longer resolve the
  [legacy Python telemetry deck](docs/usage/configuration.md#custom-codegen-outputs).
  To keep those files, run `smithplates` with the same language settings.
- Bundled HTTP targets reject unsupported [wire bindings](docs/usage/http-plugin.md#bind-path-query-headers-and-body).
  Fetch and axios check [response payloads and statuses](docs/usage/http/payloads.md#binary-and-streaming-payloads)
  before generation. For synchronous Python clients, use `mode: "sync"`
  with `httpLibrary: "httpx"` or `"httpx2"`.
- The generator and [Rust client test harness](docs/contributing/rust-http-client.md#tests)
  now use Rust 1.101.0.
- Python SQL repositories and models use [`uuid.UUID`](docs/usage/sql-plugin.md#python-uuid-values)
  for UUID columns, generated keys and their foreign keys. Convert text IDs
  with `UUID(text)` before calling a repository and use `str(value)` for HTTP.
  Typed JSON maps use UUID objects for UUID keys and raise `ValueError` when
  distinct keys decode to the same UUID. Nullable columns containing
  UUIDs require optional insert result fields. Concrete `@sqlUpdate` inputs
  inherit UUIDs from their table. Avoid UUID aliases that shadow Python
  keywords, builtins, repository methods or generated imports such as `Protocol`.
- The Python Petstore example converts empty `owner_id` values to SQL `NULL`
  on startup so existing ownerless pets remain readable.
- [Forward migrations](docs/usage/sql-plugin.md#forward-migrations) default to
  legacy one-hop foreign key storage for previous snapshots. Set
  `migrationDiff.baselineStorage` to `current` after upgrading to transitive
  UUID inheritance.
- Distribution packaging retains files only on x86-64 Linux with glibc.
  Use [native package dry runs](docs/contributing/rust-distribution.md#native-package-dry-runs)
  to test Linux ARM64, Intel and Apple silicon Macs, and Windows x64.
- Replaced the Scala build, Scalate runtime and Maven publishing workflows.
  Use the [migration guide](docs/usage/rust-migration.md) to import the
  standalone trait definitions and switch to `run::`.
- Parenthesized SQLite epoch timestamp defaults so generated DDL executes
  on SQLite.

### Fixed

- Python HTTP models use [safe import names](docs/usage/http-plugin.md#python-model-imports)
  for `__path__`, `__name__` and `__file__`. Regenerate into a clean directory
  and update direct imports. Smithy response keys are unchanged.
- Python HTTP model validation passes strict mypy with Pydantic 2.13.4 and
  2.14.4. Generated OpenTelemetry client helpers include type annotations
  for WebSocket frames and explicitly export the tracing API.
- Python HTTPX and HTTPX2 clients honor `@timestampFormat` on the list
  member or timestamp target for [repeated query parameters](docs/usage/python-client-bindings.md#repeated-timestamp-queries).
- HTTPX and HTTPX2 clients use [typed response bindings](docs/usage/python-client-bindings.md#standalone-type-checking)
  for sync and async methods. Missing headers on header-only responses now
  undergo model validation. Repeated query values preserve encoded path
  labels. Generation rejects ambiguous operation keys across route groups.
  Response models can share names with the parser, binding class, exception
  and `__empty__` marker. Identical response contracts share one typed binding.
- TypeScript fetch clients now use the global receiver for native fetch,
  including when callers pass `window.fetch` directly in Firefox.
- TypeScript generation for Fetch and axios now rejects [unsupported response payloads](docs/usage/http/payloads.md#binary-and-streaming-payloads):
  blobs on modeled errors and sole explicit success payloads without
  dynamic headers when the target has no generated parser.

## [0.12.1] - 2026-12-24

### Added

- Python clients reject undeclared HTTP 204 responses. Declare `@emptySuccess` to allow an alternate empty result.
- Python HTTP models support per-structure validation and required nullable keys. FastAPI services can mount selected route groups and return native responses. HTTPX and HTTPX2 clients support root JSON values, multipart files, omitted fields and alternate HTTP 204 responses.
- FastAPI routes preserve modeled `request` keywords when injecting a request for authentication.
- Bundled Python REST targets reject ambiguous flattened parameter names before generating invalid Python.
- Python signed JSON clients preserve explicit nulls, extras, explicit defaults and in-place edits to default lists and maps. Untouched defaults stay omitted even when an extra matches the Python field name.
- Signed JSON preserves `BigDecimal` precision through range validation and dispatch, keeps `Document` numbers numeric on round-trip and rejects floating-point overflow with 422.
- Python clients reject non-finite JSON numbers and unpaired Unicode surrogates in strings and keys before signing. FastAPI returns 422 for unpaired surrogates in signed JSON, even in values overwritten by duplicate keys.
- Streaming download status errors retain up to 1 MiB of unmodeled response bodies.
- Defaulted signed JSON payloads support omission with a zero-byte signature input. Unsupported non-null signed defaults fail generation. Signed `Document` schemas and runtime validation exclude top-level `null`. On signed and binary operations, tracing clients reject input headers and active API keys reserved for trace propagation.
- Python FastAPI and HTTPX/HTTPX2 support raw blob and streaming HTTP payloads. Optional blobs distinguish omitted bodies from explicitly empty bytes, even with client defaults. `@signedBy` binds a signature to a sibling header, query or label member and verifies bytes before decoding JSON or UTF-8 text. Python clients reject dot segments in all path labels. Only greedy label proofs allow slashes.
- Signed and raw blob operations reject URI query literals. Explicit query values override client defaults. Signed and raw blob inputs reject `Content-Type`, `Content-Length` and `Transfer-Encoding` bindings on input members and active auth schemes.
- Split HTTP output by `targets`, model `namespaces` and route `tags`. Python HTTP `namespacePackages` lets separate distributions share an import namespace.
- Generated Python WebSocket clients and FastAPI routers support required and optional `@httpBearerAuth` during the opening handshake. Sending credentials requires `websockets>=17.4` for safe cross-origin redirects.

### Changed

- Trailing optional query arguments default to `None` in Python HTTP clients.
- Generated HTTPX/HTTPX2 clients raise `HTTPStatusError` with the response attached for unmodeled HTTP errors.
- Upgraded to Scala 3.3.9. Published Scaladoc retains API pages but omits bundled fonts and type-signature search.
- Published Scaladoc loads shared styles, images and scripts from jsDelivr. Run `sbtn doc` for local assets.

### Fixed

- FastAPI service signatures reflect defaults applied before dispatch. HTTPX and HTTPX2 clients can forward validated member bodies with deferred serializers.
- The default FastAPI 422 problem no longer echoes rejected values. Invalid WebSocket messages close with 1008 instead of raising validation errors through ASGI.
- Python WebSocket member frames use `@jsonName` or the original Smithy name on the wire. Client and handler dictionaries keep Python keys.
- Python HTTP models honor `@jsonName` on structures and union variants, including nested WebSocket messages, mixed REST bodies, nested payload dispatch, and client response header decoding.
- SQL models and JSON codecs use the underlying type of named scalar shapes instead of referencing undefined classes.

## [0.12.0] - 2026-12-16

### Changed

- FastAPI validates Smithy `@length`, `@range`, `@pattern` and `@uniqueItems` on HTTP and WebSocket inputs, including nested collections. Responses skip request constraints. JSON primitives and `intEnum` inputs are strict by default; set `python.http.server.validation.strict` to `false` to allow coercion.
- Python models apply scalar, enum and empty collection defaults on omission. Explicit `null` does not trigger defaults.
- Python clients and servers preserve Smithy wire names, aliased response headers and sparse collection elements.
- For combined output, package `smithplates/codegen/http/request_validation.py` with models and `body_validation.py` with servers. See [Python request validation](docs/usage/http-plugin.md#python-request-validation).

## [0.11.1] - 2026-12-15

### Changed

- Python HTTP clients and servers share response and authentication helpers across services. Equivalent operations reuse immutable bindings. Regenerate models and targets together and package the new `smithplates/codegen/http` modules.

## [0.11.0] - 2026-12-15

### Changed

- **Breaking Python import change:** HTTPX, HTTPX2 and WebSocket clients now
  share the service's `client/` package with their registries. Regenerate into
  a clean output directory and replace `.clients.` with `.client.` in direct
  imports. Registry imports and factory names are unchanged.

## [0.10.0] - 2026-12-14

### Added

- Opt-in [Python OpenTelemetry](docs/usage/python-opentelemetry.md) for HTTP,
  WebSockets and SQL. Set `plugins.smithplates.python.openTelemetry.enabled`
  to `true`, regenerate and install `opentelemetry-api>=1.30,<2`. Applications
  configure providers and export. Existing builds remain disabled by default.
- W3C trace propagation across FastAPI routes, sync and async HTTPX/HTTPX2
  clients and WebSocket handshakes. SQLite and PostgreSQL repositories
  inherit the active context.
- Metrics independent of trace sampling, including `smithplates.http.failures.*`,
  WebSocket activity, row counts and transaction outcomes. See the
  [two-service collector example](example/python-otel/).

### Fixed

- PR snapshot publishing now verifies the plugin POM and JAR before reporting success.

## [0.9.0] - 2026-10-09

### Added

- Generated PostgreSQL integration tests accept `SMITHPLATES_TEST_POSTGRES_DSN`
  for an existing test server, with a disposable database per module and a
  Testcontainers fallback when omitted.
- Bundled Rust async reqwest JSON HTTP clients and serde models, with typed
  status-directed errors, credential providers, bounded responses, per-call
  timeouts, and a locked Rust compile/wire-test harness. This initial target is
  deliberately bounded; unsupported Smithy features fail generation. See
  [Rust usage and limitations](docs/usage/rust-http-client.md).

### Fixed

- Python SQL singleton unions round-trip through JSON collection columns using
  the same discriminator validation as multi-member unions.
- Example Python builds synchronize the generated root SQL test fixture, so
  generated PostgreSQL tests use the disposable `postgres_dsn` contract.
- Python SQL list/map JSON columns emit valid collection bind/read helpers,
  use native Psycopg JSONB adaptation, and serialize SQLite values as JSON text.
  Nullable collections preserve SQL NULL and collection element structures get
  their transitive dump/map helpers.
- Python SQL JSON helpers discover nested union/collection dependencies, preserve
  nullable nested members, and round-trip timestamp, decimal, and blob collections.
- Python SQL collection-only structure/union helpers retain their required JSON
  import, and protocol annotations import models reached only through maps or
  nested collections without adding unused JSON imports to scalar-only services.
- PostgreSQL date-time timestamps use `TIMESTAMPTZ` to preserve Smithy instant
  semantics across session time zones. Existing `TIMESTAMP` columns need an
  explicit migration using the time zone in which their old values were stored.
- Python SQL joined reads emit scalar decoders needed by nested records, even
  when no root field uses the same scalar type.
- Rust clients preserve static request headers when input/output structures are
  reused, and reject response payload wrappers even when response headers are present.
- Rust clients resolve service-error and aliased response headers, allow omitted
  optional nested JSON payloads, disambiguate runtime/operation error names, and
  reject shared problem wire-field collisions introduced by `@jsonName`.
- Rust clients require exactly one matching value for static response headers,
  rejecting duplicate headers even when the first value matches.
- HTTP decks now copy non-SSP template resources verbatim, matching SQL decks.
- Golden refresh no longer runs both the root delegate and its aggregated task
  concurrently against the same fixture directory.

## [0.8.1] - 2026-09-12

### Fixed

- Python SQL repository protocols and SQLite/PostgreSQL implementations now
  import custom `@sqlUuid` aliases used in generated method annotations.

## [0.8.0] - 2026-08-11

### Added

- Consumer SSP templates can inspect domain-neutral effective Smithy traits on
  represented services, operations, models, structure fields, union variants,
  and enum values through `AppliedTrait` and `SmithyNodeValue`.

## [0.7.1] - 2026-08-04

### Fixed

- Python HTTPX/HTTPX2 clients now import URL encoding helpers when authentication
  requires a query-parameter collection but the operation has no modeled query
  bindings, fixing bearer-, header-, and cookie-authenticated requests at runtime.

## [0.7.0] - 2026-08-04

### Added

- Smithy 2.0 `@auth` and `@optionalAuth` lowering with ordered bearer,
  header/query API-key, and Smithplates `@httpCookieAuth` alternatives.
- Generated FastAPI credential extraction, application-supplied identity
  verification, and typed auth context injection for protected and
  optional-auth handlers.
- Generated authentication providers for Python HTTPX/HTTPX2 sync and async
  REST clients and TypeScript fetch clients. Browser cookie auth uses
  `credentials: "include"` without exposing `HttpOnly` cookie values.

### Security

- Authentication extraction and generation fail closed for unsupported or
  unconfigured schemes, invalid API-key settings, conflicting HTTP bindings,
  authenticated WebSockets, and authenticated axios clients.

## [0.6.0] - 2026-08-03

### Added

- Python REST clients can target HTTPX2 with `httpLibrary: "httpx2"` in
  `async`, `sync`, or `both` mode. HTTPX remains the default for compatibility.
- Codegen output decks can declare `defaultVariant`, preserving implicit
  framework or client-library selection when a bundled deck offers multiple
  variants.

### Changed

- `CodegenOutputDeck` now exposes the optional `defaultVariant` field. This is
  a public case-class shape change for codegen-extension authors upgrading to
  the next minor release.

## [0.5.1] - 2026-08-03

### Added

- Python/httpx REST clients can now be generated in `async`, `sync`, or `both`
  modes. Async remains the default, while synchronous clients use
  `httpx.Client` and the same generated operation bindings and response parser.

### Fixed

- Python/httpx and TypeScript fetch/axios operation response bindings now merge
  service-level errors with operation-local errors and deduplicate repeated
  shapes, preserving modeled status, media type, and response headers.
- TypeScript WebSocket connections now expose native browser `error` events via
  a typed `onError` listener without imposing reconnect behavior.
- Python/httpx and TypeScript fetch/axios clients now serialize `@httpQuery`
  members, preserve wire names, omit absent optional values, and encode values
  using RFC 3986 percent encoding.
- REST and WebSocket clients now percent-encode URI labels, including each
  segment of greedy labels, and TypeScript WebSocket connect methods accept
  modeled path-label arguments without retaining path-only inputs as messages.
- TypeScript optional Smithy members are emitted as optional properties, fetch
  clients set JSON content types unless explicitly modeled, and WebSocket
  imports are deduplicated when operations share message types.

## [0.5.0] - 2026-07-30

### Added

- `{{serviceModuleName}}` placeholder now appears in all service-scoped output
  paths. A single output entry with no `services` filter produces a per-service
  subdirectory (e.g. `generated/example/http/stream_host/app_factory.py`)
  naturally — eliminating the need for per-service `packageName` overrides in
  `smithy-build.json` or post-generation directory merging.
- `servicePackageName(ctx)` and `serviceModuleDir(ctx)` template helpers for
  service-scoped package imports and module paths.
- `packageSeparator` added to the `Conventions` trait (delegates to
  `strategy.packageSeparator`).

### Changed

- All Python and TypeScript `outputs.json` files now include
  `{{serviceModuleName}}/` in `binding: { type: "service" }` and
  `binding: { type: "operation" }` output paths.
- All SSP templates use `servicePackageName` / `serviceModuleDir` instead of
  `packageName` / `namespaceModuleDir` for service-scoped artifacts. Model
  artifacts (shared across services) still use `packageName` / `namespaceModuleDir`.

## [0.4.2] - 2026-07-30

### Fixed

- TypeScript client import specifiers now use `ctx.conventions.memberName(tag)`
  to match the camelCase output path binding (`{{tagName}}Client.ts`). Previously
  the SSP helper `tsClientModuleName` returned `tag + "Client"` (raw snake_case
  from the Smithy tag, e.g. `v1_analyticsClient`), which did not match the
  generated filename (`v1AnalyticsClient.ts`). Consumers no longer need a
  post-generation snake_case→camelCase import-specifier fixup script. The
  `Client` suffix is now inline in the TypeScript templates, and the
  language-neutral `clientModuleName` helper is unchanged.

## [0.4.1] - 2026-07-30

### Fixed

- `route_group_protocol.ssp` now emits `...` for the Protocol body when a
  service tag has only `@websocket` operations (no REST handlers). Previously
  the generated Python `Protocol` class had an empty body, which is a syntax
  error in Python 3.

## [0.4.0] - 2026-07-26

### Added

- Per-service output scoping: the `outputs` array on `http` and `sql` targets
  specifies `sourceOutputDir`, `testOutputDir`, optional `services` filter,
  and optional `packageName` per codegen pass. Multiple entries produce
  independent output trees for multi-service models (e.g. separate API/runner
  packages from one Smithy model). The `services` filter accepts both full
  shape IDs (`com.example#MyService`) and bare shape names (`MyService`);
  an empty list is treated as omitted. A warning is logged when a `services`
  filter matches no service in the model. Shared `once`-bound artifacts
  (e.g. `conftest.py`) written identically by multiple entries are
  deduplicated; differing content at the same path fails with a collision
  error. See issue #57.
- `@sqlAutoIncrement` on integer primary-key members: SQLite
  `INTEGER PRIMARY KEY AUTOINCREMENT`, Postgres `GENERATED ALWAYS AS IDENTITY`.
  Auto-increment columns are omitted from derived inserts.
- HTTP `@nestedProperties` on a single `@httpPayload` member flattens the
  payload target as the wire body and reconstructs the outer operation input
  for service dispatch (Python FastAPI, Python/httpx, TypeScript axios/fetch).

### Changed

- **Breaking:** `sourceOutputDir` and `testOutputDir` are no longer set at the
  language level. They are now required fields in each `http.outputs[]` /
  `sql.outputs[]` entry. The `outputs` array itself is required — at least one
  entry must be specified. Existing configs must migrate by moving
  `sourceOutputDir`/`testOutputDir` into an `outputs` array inside each
  `http` and/or `sql` target block.
- Documentation refresh for post-`v0.3.0` behavior, namespace-aware SQL artifact
  paths, consumer decks, TypeScript clients, and WebSockets.
- Consumer usage docs: guide chooser, day-1 checklist, version discovery,
  wiring snippets, trait cheat sheets, common pitfalls, and a custom-templates
  append tutorial.
- Petstore reference now demonstrates `@sqlAutoIncrement` (`OrderLine.id`) and
  `@nestedProperties` on `UpdatePetInput.body`.
- Safer SQLite boolean column coercion with dialect-specific `_read_bool_col`
  helpers and a `sql-boolean-column` golden case.

## [0.3.0] - 2026-07-17

Language-neutral codegen cutover (`#34` / `#35`–`#42`), TypeScript HTTP clients,
WebSockets, and related generated-output fixes.

### Added

- **Language-neutral codegen core** (`#35`, PR `#43`): `NeutralType`, unified
  `Model` / `ModelSet`, services/operations, `TypeUsageAnalyzer`, and
  `SystemValidator`.
- **Smithy → neutral extraction** (`#36`, PR `#44`): `HttpCoreModelExtractor`
  and `SqlCoreModelExtractor` with holistic post-extraction validation.
- **Declarative naming / type strategies** (`#37`, PR `#45`):
  `base_config.json`-driven `NamingStrategy` → `Conventions` and
  `TypeRenderer`; plugin JSON decoding is strict Circe (unknown keys and
  unsupported values fail clearly).
- **`CodegenPlanner` and output bindings** (`#38`, PR `#46`): path templates,
  tag grouping, override-by-id, and duplicate-path detection.
- **SQL planner cutover** (`#39` / `#42`, PRs `#47`, `#50`): bundled SQL
  artifacts declared in `templates/python/src/db/outputs.json`; templates render
  through `SqlNeutralServiceTemplateAttributes` on neutral `TemplateView`.
- **HTTP planner cutover** (`#40` / `#42`, PRs `#48`, `#50`): server, client,
  and model decks under `templates/*/src/http/**/outputs.json`; shared RFC 9457
  `HttpProblem` under `smithplates.codegen.http`.
- **Consumer-declarable outputs** (`#41`, PR `#49`):
  `additionalTemplatesDirectory` appends a consumer `outputs.json` deck;
  `overrides` replaces bundled outputs by id; `enableExternalTemplates` gates
  filesystem SSP directories (emits a security warning).
- **TypeScript HTTP clients** (PR `#52`): bundled axios/fetch clients and models;
  petstore example under `example/typescript/`; cross-implementation tests
  (TypeScript client → Python server).
- **WebSockets** (PR `#53`): `@websocket` on `@httpService` operations generates
  FastAPI WebSocket routes, Python WebSocket clients, and TypeScript native
  WebSocket clients. REST generation skips `@websocket` operations.
- JDK **17** toolchain target (Scala and Java).

### Changed

- **Breaking — Python SQL models:** table/query structures and union variants
  use dataclasses with explicit JSON mapping instead of TypedDict-style shapes
  (`72c054c1`). HTTP models remain Pydantic.
- **Breaking — generated paths:** SQL and HTTP artifacts are namespace-aware
  (for example `{{smithyNamespaceDir}}/models/{{serviceModuleName}}_models.py`)
  rather than the older `db/model/...` layout. See
  [`docs/usage/configuration.md`](docs/usage/configuration.md#namespace-aware-layout)
  and [`templates/python/src/db/outputs.json`](templates/python/src/db/outputs.json).
- **Breaking — shared `HttpProblem`:** one framework-owned base model is emitted
  under `{rootNamespace}/smithplates/codegen/http/`. Consumer structures named
  `Problem` are allowed when unrelated to `@httpProblem`.
- **Breaking — plugin config:** unknown keys and incorrect types in
  `smithy-build.json` plugin settings are rejected. Key spelling/casing must
  match the documented schema.
- SQL/HTTP bundled artifact lists moved from Scala hardcoding into colocated
  `outputs.json` decks. Custom `templateDirectory` roots must ship their own
  deck.
- Python-specific Scala naming/import helpers removed; casing and imports live
  in SSP preambles (`#42`).
- Bug fixes for response-variant model emission/imports, transitive nested
  `@sqlJson` mapping, safer SQLite boolean conversion, generated SQL lifecycle
  tests, and generated test `conftest.py` (PR `#51`).

### Migration notes (from 0.2.x)

1. Pin / bump the `com.jacoby6000:smithplates-plugin` coordinate to `0.3.0`
   (or a matching snapshot) and re-run `smithy build`.
2. Expect regenerated Python SQL models to use dataclasses; update hand-written
   adapters that constructed TypedDict-like dicts.
3. Update import paths and sync scripts for namespace-prefixed output
   (`<sourceOutputDir>/<smithy namespace path>/...`).
4. Import `HttpProblem` from the generated `smithplates.codegen.http` package
   rather than a per-service problem base, if you previously depended on older
   problem-detail layout.
5. To extend bundled artifacts, prefer `additionalTemplatesDirectory` +
   `outputs.json` over forking the entire template tree. Full
   `templateDirectory` replacement still works and requires a complete deck.
6. Build with **JDK 17**.

### Known limitations retained in 0.3.x

- Consumer-deck `CodegenStaticOutput` / filesystem static copy from
  `additionalTemplatesDirectory` is not wired yet (`#41` residual).
- SQL string/int enum artifacts are still rendered via a Scala side path
  (`string_enum` / `int_enum` templates), not declared in `outputs.json`.
- Feature-specific SQL/HTTP IR remains for DDL, derived queries, and binding
  enrichment alongside the neutral model set.

## [0.2.5] - 2026-06-19

Previous stable release before the language-neutral codegen epic.
See git history `v0.2.5` for the full 0.2.x line.

[Unreleased]: https://github.com/Jacoby6000/Smithplates/compare/v0.12.1...HEAD
[0.12.1]: https://github.com/Jacoby6000/Smithplates/compare/v0.12.0...v0.12.1
[0.12.0]: https://github.com/Jacoby6000/Smithplates/compare/v0.11.1...v0.12.0
[0.11.1]: https://github.com/Jacoby6000/Smithplates/compare/v0.11.0...v0.11.1
[0.11.0]: https://github.com/Jacoby6000/Smithplates/compare/v0.10.0...v0.11.0
[0.10.0]: https://github.com/Jacoby6000/Smithplates/compare/v0.9.0...v0.10.0
[0.9.0]: https://github.com/Jacoby6000/Smithplates/compare/v0.8.1...v0.9.0
[0.8.1]: https://github.com/Jacoby6000/Smithplates/compare/v0.8.0...v0.8.1
[0.8.0]: https://github.com/Jacoby6000/Smithplates/compare/v0.7.1...v0.8.0
[0.7.1]: https://github.com/Jacoby6000/Smithplates/compare/v0.7.0...v0.7.1
[0.7.0]: https://github.com/Jacoby6000/Smithplates/compare/v0.6.0...v0.7.0
[0.6.0]: https://github.com/Jacoby6000/Smithplates/compare/v0.5.1...v0.6.0
[0.5.1]: https://github.com/Jacoby6000/Smithplates/compare/v0.5.0...v0.5.1
[0.5.0]: https://github.com/Jacoby6000/Smithplates/compare/v0.4.2...v0.5.0
[0.4.2]: https://github.com/Jacoby6000/Smithplates/compare/v0.4.1...v0.4.2
[0.4.1]: https://github.com/Jacoby6000/Smithplates/compare/v0.4.0...v0.4.1
[0.4.0]: https://github.com/Jacoby6000/Smithplates/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/Jacoby6000/Smithplates/compare/v0.2.5...v0.3.0
[0.2.5]: https://github.com/Jacoby6000/Smithplates/releases/tag/v0.2.5
