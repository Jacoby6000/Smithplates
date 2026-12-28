# Configuration

The unreleased Rust CLI and library take the same JSON object. Save it as
`settings.json` for the CLI. Start with a language, then choose `sql`,
`http` or both. For example, to generate a Python client for your `@httpService` services:

```json
{
  "python": {
    "http": {
      "client": {},
      "outputs": [{ "sourceOutputDir": "src/generated", "testOutputDir": "tests" }]
    }
  }
}
```

```sh
smithplates --settings settings.json --output out < model.json
```

`model.json` is the projected Smithy 2.0 JSON model. Import the
[trait definitions](../../rust/traits/models/) when assembling your sources.
See the [support matrix](support.md) before choosing targets.

[Language options](#language-level-fields) · [Output entries and filters](#output-entry-fields) ·
[SQL](#sql-settings) · [HTTP](#http-settings) · [Output paths](#output-root)

- **[Rust host](rust-embedding.md):** register `smithplates_traits::MODELS`
  as imports. Pass the settings value and project root to `Generator::new`,
  then call `generate` with the projected model.
- **[Java Smithy](rust-run.md#run-with-java-smithy):** keep sources, imports
  and the `run::` command in `smithy-build.json`. The command reads the
  settings file and receives the projection on stdin.
- **[Migrating from v0.12.1](rust-migration.md):** copy the **value** of
  `plugins.smithplates` from your [old build](https://github.com/Jacoby6000/Smithplates/blob/v0.12.1/docs/usage/configuration.md).
  Omit both wrappers. Diagnostics still use paths such as `smithplates.python.http`.

For example, with the CLI at `tools/smithplates` and the contents of the
distribution's `models/` directory in `traits/`, use this **`smithy-build.json`**:

```json
{
  "version": "1.0",
  "sources": ["model"],
  "imports": ["traits"],
  "plugins": {
    "run::smithplates": {
      "command": ["./tools/smithplates", "--settings", "settings.json"]
    }
  }
}
```

```sh
smithy build --projection source --plugin smithplates --output out
```

The Java example writes under `out/source/smithplates/`. See [Output root](#output-root).

## Common layouts

The examples below are **`settings.json`** files. Each configured language
needs at least one target. Each `sql` or `http` target needs a nonempty
`outputs` array. Configure directories **per output entry**.

### SQL only

Use this when a project only wants database schema, repository protocols, dialect implementations, migration services, and generated DB tests:

```json
{
  "python": {
    "sql": {
      "sqlite": { "enable": true, "migrationLocation": "db/migrations/sqlite" },
      "outputs": [{ "sourceOutputDir": "src/generated", "testOutputDir": "tests" }]
    }
  }
}
```

### HTTP only

Use this when a project only wants generated FastAPI wiring and/or HTTP clients from `@httpService` models:

```json
{
  "python": {
    "http": {
      "server": { "webFramework": "fastapi" },
      "client": { "httpLibrary": "httpx" },
      "outputs": [{ "sourceOutputDir": "python/src/generated", "testOutputDir": "python/tests" }]
    }
  },
  "typescript": {
    "http": {
      "client": { "httpLibrary": "fetch" },
      "outputs": [{ "sourceOutputDir": "typescript/src/generated", "testOutputDir": "typescript/tests" }]
    }
  }
}
```

### SQL and HTTP together

Use the same language entry with both `sql` and `http`. Keep SQL and HTTP Smithy namespaces separate, then bridge them in hand-written application code. A combined copy/paste example:

```json
{
  "python": {
    "sql": {
      "sqlite": { "enable": true, "migrationLocation": "db/migrations/sqlite" },
      "rootNamespace": "generated",
      "outputs": [{ "sourceOutputDir": "src/generated", "testOutputDir": "tests" }]
    },
    "http": {
      "rootNamespace": "generated",
      "server": { "webFramework": "fastapi" },
      "outputs": [{ "sourceOutputDir": "src/generated", "testOutputDir": "tests" }]
    }
  }
}
```

## Language-level fields

The language entry carries shared options plus the `sql` and `http` target
configs. Use the field names as shown. The generator reports settings errors
together before loading templates.

| Field | Required | Meaning |
|-------|----------|---------|
| `enableExternalTemplates` | No; default `false` | Allow filesystem decks and template sources. Use trusted [custom outputs](#custom-codegen-outputs). |
| `templateSourcesDirectory` | Optional for Python, TypeScript and Rust | Load [renderer sources](rust-custom-templates.md#edit-renderer-sources) from this directory. Requires `enableExternalTemplates: true`. |
| `openTelemetry` | No; disabled by default | [Python instrumentation defaults](#python-opentelemetry) for SQL, HTTP server and HTTP client targets. |

Do not set `sourceOutputDir` or `testOutputDir` at the language level, under a dialect, or under `http.server`/`http.client`; configure them inside each target's `outputs` array.

## Python OpenTelemetry

Set `python.openTelemetry` for language defaults. Override individual fields
at `python.http.server.openTelemetry`, `python.http.client.openTelemetry`
or `python.sql.openTelemetry`.

```json
{
  "python": {
    "openTelemetry": { "enabled": true },
    "http": {
      "server": {},
      "client": { "openTelemetry": { "traces": false } },
      "outputs": [{ "sourceOutputDir": "src/generated", "testOutputDir": "tests" }]
    },
    "sql": {
      "openTelemetry": { "metrics": false },
      "sqlite": { "enable": true, "migrationLocation": "db/migrations/sqlite" },
      "outputs": [{ "sourceOutputDir": "src/generated", "testOutputDir": "tests" }]
    }
  }
}
```

All fields are booleans. Defaults: `enabled: false`, `traces: true`, `metrics: true`.
Each target inherits omitted fields. `enabled: false` or disabling both signals
generates the original code with no telemetry dependency. Metrics-only targets
do not extract or inject trace context.

Enabled targets require `opentelemetry-api>=1.30,<2`. Generated code looks up
application providers and never installs an SDK or exporter. With no providers,
no telemetry is exported; valid W3C trace context can still propagate, including
unsampled context. Disable overlapping automatic instrumentation to avoid duplicate
spans and metrics. See [Python OpenTelemetry](python-opentelemetry.md).

Helpers are shared under `smithplates/codegen/` relative to each `sourceOutputDir`.
Align that directory with `rootNamespace` for imports (for example `src/generated`
with the default `generated`, or `src` with `rootNamespace: ""`).

## Output entry fields

Set `<language>.sql.outputs` or `<language>.http.outputs` to a nonempty
array of objects. HTTP server and client share this array. Each entry
selects its own files and directories relative to the [output root](#output-root).

```json
{
  "python": {
    "http": {
      "client": {},
      "outputs": [{
        "sourceOutputDir": "src/generated",
        "testOutputDir": "tests",
        "services": ["com.example.inventory#InventoryService"],
        "packageName": "generated.com.example.inventory"
      }]
    }
  }
}
```

| Field | Required | Meaning |
|-------|----------|---------|
| `sourceOutputDir` | Yes; no default | Directory for generated source files. |
| `testOutputDir` | Unless HTTP `targets` is set | Defaults to `tests` with explicit `targets`. An entry with only `tags` still needs a test directory. |
| `services` | No; default all | Array of service IDs (`com.example#MyService`) or simple names (`MyService`). See [empty filters](#service-filter-behavior). |
| `packageName` | No | Overrides `sql.packageName`, `http.server.packageName` or `http.client.packageName` for this entry. Without either override, the package includes the service namespace. |
| `targets` | HTTP only; default all configured output | Choose `client`, `server`, `models`, `runtime` or a combination. `client` requires `http.client`; `server` requires `http.server`. |
| `tags` | HTTP only; default all groups | Include operations whose first Smithy tag matches any listed tag. |
| `namespaces` | HTTP only; default all reachable namespaces | Match exact model namespaces. Requires `"targets": ["models"]` with no other target. |

Use nonempty directory strings with `/` separators. `.` selects the output
root for source or test files. The generator rejects absolute paths, `..`,
internal `.` or empty components, backslashes and colons when resolving files.

`targets`, `tags` and `namespaces` require exact key casing and nonempty
arrays of nonblank strings. `null` and unknown targets fail. Duplicate
values count once. Filters preserve imports, so include every required
model namespace and runtime helper. See [Split HTTP output](http-plugin.md#split-http-output).

### Service filter behavior

- **`"services": [""]` selects all services.** Smithplates removes empty strings.
  An empty array, `null` or an omitted `services` field also selects all.
  Non-string array elements fail. Use full IDs to distinguish services with
  the same name. The [Rust client](rust-http-client.md) needs one service per entry.
- HTTP applies `tags` within the selected services. Models follow the
  remaining operations. `namespaces` limits which reachable models and
  service-level model helpers are written.
- If a `services` filter alone matches nothing, Smithplates warns and lists
  available services. A `tags` filter with no matches skips the entry.
  The CLI fails if the entire invocation produces no files.
- Service validation precedes filtering. SQL migrations include all modeled
  tables in the projection, regardless of `services`.

### Path collision detection

Within one merged deck, two active outputs resolving to the same path fail
generation. Across SQL, HTTP server and HTTP client passes and `outputs`
entries, Smithplates writes identical files once. Different bytes at the
same path or a file and directory sharing a path fail before publication.
Use distinct directories or non-overlapping filters. Paths depend on the
model, so the generator checks them after applying selectors and expanding
placeholders such as `{{smithyNamespaceDir}}`.

<a id="smithplateslanguagesql"></a>

## SQL settings

Use `<language>.sql` for Python repositories, [Java entities](java-jpa.md)
and migrations. Each dialect's
`migrationLocation` is relative to the [output root](#output-root) and
independent of `outputs[]`. Use distinct directories for SQLite and
PostgreSQL. All languages enabling the same dialect must agree on its location.

```json
{
  "python": {
    "sql": {
      "sqlite": {
        "enable": true,
        "migrationLocation": "db/migrations/sqlite"
      },
      "postgres": {
        "enable": true,
        "migrationLocation": "db/migrations/postgres"
      },
      "rootNamespace": "generated",
      "outputs": [
        { "sourceOutputDir": "src/generated", "testOutputDir": "tests" }
      ]
    }
  }
}
```

| Field | Required | Meaning |
|-------|----------|---------|
| `sqlite.enable` / `postgres.enable` | No; default `false` | Enables that dialect's DDL migration files and dialect-specific generated implementation artifacts. |
| `sqlite.migrationLocation` / `postgres.migrationLocation` | Required when enabled; no default | Relative directory string such as `db/migrations/sqlite`. An enabled dialect rejects paths ending in `.sql`. Disabled dialects emit no migration. |
| `migrationDiff` | Optional, Python only | [Generate forward migrations](sql-plugin.md#forward-migrations) for enabled dialects. Requires `baseline` (project-relative Smithy JSON AST), `version` (integer ≥ 2) and `outputDirectory` (output-relative directory separate from snapshot locations). |
| `migrationDiff.baselineStorage` | No; default `legacy` | Use `legacy` for snapshots that inherited foreign key storage from the immediate target. Use `current` for [transitive UUID inheritance](sql-plugin.md#forward-migrations). |
| `migrationEngine.enabled` | No; default `false` | With the bundled Python SQL deck and at least one enabled dialect, generate [ordered migration runners](sql-plugin.md#ordered-migrations) for each enabled dialect. Works with or without `migrationDiff`. |
| `rootNamespace` | No; default `generated` for Python and Java | Prefix for Python imports and Java packages. |
| `packageName` | No | Override the derived package exactly (for example `generated.db`). Defaults use the service namespace for Python and the table namespace for Java. |
| `templateDirectory` | Required without a bundled SQL deck | Directory containing a complete replacement `outputs.json` deck. See [Custom codegen outputs](#custom-codegen-outputs). |
| `additionalTemplatesDirectory` | No | Directory with an `outputs.json` deck to append to the SQL deck. |
| `outputs` | Yes | Array of output tree entries (`sourceOutputDir`, `testOutputDir`, optional `services`, optional `packageName`). See [Output entry fields](#output-entry-fields). |

Without enabled dialects, Python still generates shared artifacts such as
models and protocols. No migration location is needed. `outputs` is still
required. With modeled tables, each enabled dialect produces
`<migrationLocation>/v1_initial_schema.sql`. See [migration limits](limitations.md#migrations)
and [repository generation](sql-plugin.md).

<a id="smithplateslanguagehttp"></a>

## HTTP settings

Use `<language>.http` with `server`, `client` or both, and a shared
[`outputs` array](#output-entry-fields). An empty side object selects defaults
where available:

```json
{
  "python": {
    "http": {
      "server": {},
      "client": {
        "httpLibrary": "httpx",
        "mode": "both"
      },
      "outputs": [
        { "sourceOutputDir": "src/generated", "testOutputDir": "tests" }
      ]
    }
  }
}
```

| Field | Required | Meaning |
|-------|----------|---------|
| `server.webFramework` | No; default `fastapi` | Select the server deck variant. Python/FastAPI is the bundled server. |
| `server.validation.strict` | Python only; default `true` | Check JSON primitive and `intEnum` types. Set `false` to permit coercion. |
| `server.validation.extra_fields` | Python only; default `ignore` | `ignore`, `allow` or `forbid` unknown fields. See [model policies](python-model-policies.md). |
| `client.httpLibrary` | Required for TypeScript | `fetch` or `axios` for TypeScript; `httpx` (default) or `httpx2` for Python; `reqwest` (default) for [Rust](rust-http-client.md). |
| `client.mode` | No; default `async` | Python REST clients also accept `sync` or `both`. Generated WebSocket clients remain asynchronous. |
| `server.packageName` / `client.packageName` | No | Import package for that side. Overridden by `outputs[].packageName`. When both are omitted, packages include the Smithy service namespace. |
| `rootNamespace` | No; default `generated` for bundled languages | Prefix for Python imports. The Rust client uses it as a directory under `sourceOutputDir`. |
| `modelsPackageName` | No | Override the derived model import package for Python or TypeScript. By default, per-shape packages follow the Smithy namespace. |
| `namespacePackages` | No; default `false` | Python HTTP only. Use `true` to omit the shared namespace initializer for [split distributions](http-plugin.md#split-http-output). Wrong casing and `null` fail. |
| `server.templateDirectory` / `client.templateDirectory` | Required without a bundled deck for that side | Replace the server or client deck. |
| `server.additionalTemplatesDirectory` / `client.additionalTemplatesDirectory` | No | Append a deck to that side. See [Custom codegen outputs](#custom-codegen-outputs). |

## Custom codegen outputs

Set `enableExternalTemplates` to `true` on the language to load a filesystem
directory. Put `outputs.json` beside your templates. Relative paths use the
project root, just like the settings file. `classpath:` names refer to
resources embedded in the executable. Move any old classpath extensions
into your project.

### `additionalTemplatesDirectory` (append to bundled outputs)

Use `additionalTemplatesDirectory` on `sql`, `http.server` or `http.client`
to add files or override individual outputs. For example, to load
`my-templates/sql/outputs.json` alongside the Python SQL deck:

```json
{
  "python": {
    "enableExternalTemplates": true,
    "sql": {
      "sqlite": { "enable": true, "migrationLocation": "db/migrations/sqlite" },
      "additionalTemplatesDirectory": "my-templates/sql",
      "outputs": [
        { "sourceOutputDir": "src/generated", "testOutputDir": "tests" }
      ]
    }
  }
}
```

Give each deck entry a unique `id`. To replace the repository protocol, add
`"overrides": "python.sql.db.service_protocol"` to your entry. The
[example deck](../../rust/generator/templates/external/sql-additional-templates-override/outputs.json)
keeps the binding and destination. Unknown override targets, multiple overrides of
the same ID, cycles and [path collisions](#path-collision-detection) fail
generation. Check [authentication restrictions](http-plugin.md#authentication)
before replacing HTTP outputs.

The bundled `outputs.json` IDs are unchanged. Look them up under
[Python](../../templates/python/src/), [TypeScript](../../templates/typescript/src/)
or [Rust](../../templates/rust/src/). Bundled `.ssp` names identify Rust
renderers. There are no bundled SSP source files to edit.

External `.askama`, `.j2` and `.txt` templates use a checked subset of
Askama. [Port SSP expressions](rust-inspect.md) and update the `template`
filename in your deck. For verbatim bytes, use `"type": "static"` with
`filePath` and `copyToPath`. Static files can be binary.

### `templateDirectory` (full deck replacement)

For a new language or a complete replacement, set `templateDirectory` on
`sql`, `http.server` or `http.client`. Provide the whole `outputs.json` deck
for that block. For a new language, put the same `base_config.json` beside
each deck to define naming and type conventions. See [Custom templates](rust-custom-templates.md).

## Output root

All artifact paths, including `migrationLocation`, are relative to the
chosen output root. For `sourceOutputDir: "src/generated"`:

| Invocation | Generated source directory |
| --- | --- |
| `smithplates --settings settings.json --output out` | `out/src/generated/` |
| `smithy build --projection source --plugin smithplates --output out` with `run::smithplates` | `out/source/smithplates/src/generated/` |
| `smithplates::Generator::generate` | Paths starting with `src/generated/` in `Generation::artifacts`; the host writes the files. |

The CLI resolves a relative `--output` from the working directory. Omit it
with `run::` to use `SMITHY_PLUGIN_DIR` relative to `SMITHY_ROOT_DIR`. Without
a plugin directory the CLI defaults to the working directory. Relative
settings and template paths start at `SMITHY_ROOT_DIR` or, if unset, the
working directory. Use regular files and directories. The CLI rejects
symlinks along settings and output paths. Keep `..` out of artifact paths.

### Namespace-aware layout

Python SQL service artifacts follow the Smithy namespace:

```text
<sourceOutputDir>/<smithy namespace path>/<artifact file>
<testOutputDir>/<smithy namespace path>/<artifact file>
```

For `com.example.inventory#InventoryRepository`, bundled Python SQL output includes:

```text
src/generated/com/example/inventory/inventory_repository_protocol.py
src/generated/com/example/inventory/models/inventory_repository_models.py
src/generated/com/example/inventory/sqlite/inventory_repository_aiosqlite.py
```

Default Python import packages mirror the Smithy namespace (for example `generated.com.example.inventory`). Explicit `packageName` overrides use the configured value as-is; filesystem paths still follow the Smithy namespace.

Python HTTP service files get a service subdirectory under the namespace.
Shared models follow their own shape namespaces. Migration SQL files remain
under each dialect's `migrationLocation` without a namespace prefix.

## Generated output ownership

Generate into a clean directory. The CLI preserves unrelated files and
obsolete output in an existing directory. Check the exit status before
using any files there. Pick an ownership pattern:

- Copy or sync generated files into a committed source tree, as the Python Petstore example does. Include migrations, runtime helpers and the generated SQL `tests/conftest.py`.
- Leave generated files in the build tree and add the source directory to your tooling paths. For the standalone Python example above, add `out/src` to `PYTHONPATH`.
- Regenerate in CI and compare against committed output to catch drift.

Whichever pattern you choose, keep hand-written application code outside generated directories.

See [Integration](integration.md) for a combined SQL and HTTP configuration walkthrough.
