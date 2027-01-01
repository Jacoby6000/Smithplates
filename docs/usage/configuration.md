# Generator settings reference

Start `settings.json` with the **output language**, not `plugins` or
`smithplates`. Pass this object to `--settings` or [the Rust library](rust-embedding.md).
Keep sources, imports and projections in the [host build](rust-run.md#run-with-java-smithy).
The projected Smithy 2.0 JSON goes to [CLI stdin](rust-run.md#run-directly).

[Example files](#common-layouts) · [Language fields](#language-level-fields) ·
[Output filters](#output-entry-fields) · [SQL](#sql-settings) ·
[HTTP](#http-settings) · [Python telemetry](#python-opentelemetry) ·
[Templates](#custom-codegen-outputs) · [Providers](#installed-providers) · [Paths](#output-root)

## Common layouts

Choose one complete **`settings.json`** below. From the project root, use
the [installed CLI](rust-install.md) and a matching `model.json`. Start
with a new `out/`: reusing it can leave obsolete files.

```sh
./tools/smithplates --settings settings.json --output out < model.json
```

### SQL only

For the [SQL tutorial model](../tutorials/sqlite.md#author-a-sql-model), this
writes `out/db/sqlite/v1_initial_schema.sql` and Python code under
`out/src/generated/example/db/`. Use the snapshot only on an **empty**
database. For existing data, [generate a forward migration](sql/migrations.md#forward-migrations).

```json
{
  "python": {
    "sql": {
      "sqlite": {"enable": true, "migrationLocation": "db/sqlite"},
      "outputs": [{"sourceOutputDir": "src/generated", "testOutputDir": "tests"}]
    }
  }
}
```

### HTTP only

For the [HTTP tutorial model](../tutorials/http.md#author-an-http-model),
the empty Python objects request FastAPI and async HTTPX under `out/python/`.
TypeScript requires `httpLibrary`. This example writes a [Fetch client](typescript.md)
under `out/typescript/`. Choose Fetch for [modeled REST authentication](typescript.md#authenticate-a-fetch-request).

```json
{
  "python": {
    "http": {
      "server": {},
      "client": {},
      "outputs": [{"sourceOutputDir": "python/src/generated", "testOutputDir": "python/tests"}]
    }
  },
  "typescript": {
    "http": {
      "client": {"httpLibrary": "fetch"},
      "outputs": [{"sourceOutputDir": "typescript/src/generated", "testOutputDir": "typescript/tests"}]
    }
  }
}
```

### SQL and HTTP together

Put both features under one language key. Each has its own `outputs`.
Use [separate SQL and HTTP shapes](integration.md#http-and-sql-model-separation)
and map between them in application code. With both tutorial models, check
`out/src/generated/example/` for `api/` and `db/`.

```json
{
  "python": {
    "sql": {
      "postgres": {"enable": true, "migrationLocation": "db/postgres"},
      "outputs": [{"sourceOutputDir": "src/generated", "testOutputDir": "tests"}]
    },
    "http": {
      "server": {},
      "outputs": [{"sourceOutputDir": "src/generated", "testOutputDir": "tests"}]
    }
  }
}
```

## Language-level fields

Configure at least one language or provider. Bundled keys are `python`, `java`,
`typescript` and `rust`. See [supported combinations](support.md). Use the
exact field names below: some miscapitalized options are ignored, others
fail validation. Errors use paths such as `smithplates.python.http` even
though the file starts with `python`.

| Field under the language | Default or requirement | Purpose |
| --- | --- | --- |
| `sql` | `sql`, `http` or both required | [Database output](#sql-settings). Bundled for Python and Java. |
| `http` | `sql`, `http` or both required | [Server and client output](#http-settings). Bundled for Python, TypeScript and Rust. |
| `enableExternalTemplates` | `false` | Set to `true` to load trusted filesystem decks or renderer sources. |
| `templateSourcesDirectory` | Omitted: embedded sources | Python, TypeScript and Rust only. Nonempty path to [edited renderer sources](rust-custom-templates.md#edit-renderer-sources). Requires `enableExternalTemplates: true`. |
| `openTelemetry` | Disabled | Python-only [instrumentation defaults](#python-opentelemetry). |

## Output entry fields

Every `sql` and `http` block requires a **nonempty `outputs` array**.
The HTTP server and client share `http.outputs`. Put directories on each
entry, not on the language, dialect, server or client.

| Field in `outputs[]` | Default or requirement | Meaning |
| --- | --- | --- |
| `sourceOutputDir` | Required string | Source directory relative to the [output root](#output-root). |
| `testOutputDir` | Required unless HTTP `targets` is explicit; then `tests` | Test directory. Required even for targets without tests, including Java entities. `tags` alone doesn't supply a default. |
| `services` | All services | Array of absolute service IDs or simple names. Use full IDs to avoid ambiguous names. [Empty values can select everything.](#service-filter-behavior) |
| `packageName` | Inherit from `sql`, `http.server` or `http.client` | Override the package for this entry. This isn't an output directory or a Rust crate name. |
| `targets` | All configured HTTP output | Array of `client`, `server`, `models` or `runtime`. `client` requires `http.client`; `server` requires `http.server`. |
| `tags` | All HTTP route groups | Array of tags. An operation matches if its **first** Smithy tag is listed. |
| `namespaces` | All reachable HTTP model namespaces | Array of exact namespaces. Requires `targets: ["models"]` with no other target. |

`targets`, `tags` and `namespaces` are HTTP-only. Each must be a nonempty
array of nonblank strings, with exact key casing. `null` fails. Duplicate
values count once.

Example **fragment inside `python.http`**: write reachable models and model
helpers in `example.api` for the tutorial's `system` group. The client is
configured, but this entry doesn't write the client itself.

```json
{
  "client": {},
  "outputs": [{
    "sourceOutputDir": "src/generated",
    "services": ["example.api#WidgetApi"],
    "tags": ["system"],
    "targets": ["models"],
    "namespaces": ["example.api"]
  }]
}
```

### Service filter behavior

| Value or condition | Result |
| --- | --- |
| Omitted `services`, `null`, `[]` or `[""]` | **All services.** Empty strings are removed. Non-string array items fail. |
| `["WidgetApi"]` | Every matching simple name, even in different namespaces. |
| `["example.api#WidgetApi"]` | Just that service. Select exactly one service per [Rust client](rust-http-client.md) entry. |
| No service matches and no `tags` filter | Warning listing available services. If no files remain, [fix the service filter](troubleshooting.md#no-files-generated). |
| No operations match `tags` | Skip the entry. Models follow the remaining operations, then `namespaces` limits model output. |

Filters don't bypass service validation or rewrite imports. When
[splitting HTTP output](http-plugin.md#split-http-output), provide the
required models and runtime helpers separately. SQL schema generation
covers **all projected tables**, regardless of `services`. For Java
entities, omit `services` on table-only models. A matching service enables
the full entity set, not a subset of tables.

### Path collision detection

Smithplates expands placeholders such as `{{smithyNamespaceDir}}` after
selection. Two active outputs in one merged deck can't resolve to the
same path. Across entries and generation passes, identical bytes at one
path are written once. Different bytes at that path, or a path used as
both a file and a directory, fail before publication. Separate the
directories or narrow the selectors.

## SQL settings

Use `python.sql` for [repositories](sql-plugin.md) and `java.sql` for
[JPA entities](java-jpa.md). Both can emit DDL. The dialect keys are
`sqlite` and `postgres`, **not** `postgresql`.

| Field under `sql` | Default or requirement | Meaning |
| --- | --- | --- |
| `outputs` | Required | [Output entries](#output-entry-fields), even for DDL alone. |
| `sqlite.enable`, `postgres.enable` | `false` each | Generate the dialect's full schema and, for Python services, driver-specific code. |
| `sqlite.migrationLocation`, `postgres.migrationLocation` | Required for each enabled dialect | Directory under the output root, independent of `outputs[]`. A path ending in `.sql` fails. |
| `rootNamespace` | `generated` for bundled Python and Java | Python import or Java package prefix. |
| `packageName` | Derived from root and namespace | Replace the package for Python services or Java entities. An entry override wins. |
| `migrationDiff` | Omitted: no forward SQL | Python only. Compare with a [previous projection](#forward-migration-settings). Requires an enabled dialect. |
| `migrationEngine.enabled` | `false` | Generate [ordered runners](sql-plugin.md#ordered-migrations). Requires bundled Python SQL and an enabled dialect. Independent of `migrationDiff`. |
| `openTelemetry` | Inherit from `python` | [Python SQL instrumentation](#python-opentelemetry). |
| `templateDirectory`, `additionalTemplatesDirectory` | Bundled deck, no additions | [Replace or extend SQL output](#custom-codegen-outputs). |

With no enabled dialect, Python can still generate protocols and models;
Java can generate entities. With tables, each enabled dialect writes
`<migrationLocation>/v1_initial_schema.sql`. Use different directories
for SQLite and PostgreSQL. Languages enabling the **same** dialect must
use the same location.

### Forward migration settings

**Fragment for `python.sql`** with `outputs` and an enabled dialect.
This example assumes a deployed snapshot with transitive UUID storage.
[Check the baseline](sql/migrations.md#identify-the-baseline-storage) before choosing a mode.

```json
{
  "migrationDiff": {
    "baseline": "schema/previous.json",
    "baselineStorage": "current",
    "version": 2,
    "outputDirectory": "upgrades"
  }
}
```

| Field under `migrationDiff` | Default or requirement | Meaning |
| --- | --- | --- |
| `baseline` | Required | Project-relative path to the old projected Smithy 2.0 JSON file. It must resolve to a regular file under the project root. |
| `baselineStorage` | `legacy` | `legacy` uses immediate foreign key targets. Choose `current` for a baseline with transitive UUID inheritance. Neither relaxes validation of the new model. |
| `version` | Required integer, `2`–`2147483647` | Next revision number. The generator doesn't read database history. |
| `outputDirectory` | Required | Relative to the output root. Can't equal, contain or be inside any enabled snapshot directory. |

For a supported change with SQLite enabled, the example writes
`upgrades/sqlite/v0000000002_model_diff.sql`. No schema change means no
delta. **Don't apply the rebuilt snapshot and the delta together.**
[Review the SQL on a copy](sql/migrations.md#forward-migrations) before deployment.

## HTTP settings

Configure `server`, `client` or both under `http`. Omit a side to disable
it. An empty object **enables** that side with its defaults where available.

| Field under `http` | Default or requirement | Meaning |
| --- | --- | --- |
| `outputs` | Required | Shared [output entries](#output-entry-fields). |
| `rootNamespace` | `generated` | Prefix for Python and TypeScript imports. For Rust, a directory under `sourceOutputDir`. |
| `modelsPackageName` | Derived per shape namespace | Override the model import package for Python or TypeScript. |
| `namespacePackages` | `false` | Python only. `true` omits the shared namespace initializer for [split distributions](http-plugin.md#split-http-output). Wrong casing and `null` fail. |

| Field under `http.server` | Default | Accepted values for bundled Python |
| --- | --- | --- |
| `webFramework` | `fastapi` | `fastapi` |
| `validation.strict` | `true` | Boolean. Check JSON primitive and `intEnum` types; `false` permits coercion. |
| `validation.extra_fields` | `ignore` | `ignore`, `allow` or `forbid` unknown fields. Check [per-model policies](python-model-policies.md) too. |

| Bundled `http.client` | `httpLibrary` | `mode` |
| --- | --- | --- |
| Python | `httpx` (default) or `httpx2` | `async` (default), `sync` or `both`. WebSockets stay async. |
| TypeScript | **Required:** `fetch` or `axios` | `async` only (default). Use [Fetch for modeled REST authentication](typescript.md#authenticate-a-fetch-request). |
| Rust | `reqwest` (default) | `async` only (default). See [binding limits](rust-http-client.md#supported-subset-and-explicit-exclusions). |
| Rust | `ureq` | **Required:** `sync`. [GET payloads only](rust-http-client.md#get-payloads). |
| Rust with `bindingsOnly: true` | Omit | Omit. Generate only `bindings.rs` for the same GET subset. |

For blocking Python calls, set `mode: "sync"` alongside `httpLibrary: "httpx"`
or `httpLibrary: "httpx2"`. The `.sync` suffix is reserved for deck keys.

`bindingsOnly` is a Boolean on `rust.http.client` (default `false`).
`true` requires the bundled client deck and excludes both `httpLibrary`
and `mode`, even their default values. Neither `bindings` nor `ureq.sync`
is a library name. No bundled Rust client accepts `mode: "both"`.

Both `http.server` and `http.client` also accept:

| Field on the side | Default | Meaning |
| --- | --- | --- |
| `packageName` | Derived from root and service namespace | Replace the service package. `outputs[].packageName` takes precedence. |
| `openTelemetry` | Inherit from `python` | [Python instrumentation](#python-opentelemetry) for this side only. |
| `templateDirectory`, `additionalTemplatesDirectory` | Bundled deck, no additions | [Replace or extend this side](#custom-codegen-outputs). |

## Python OpenTelemetry

Set defaults at `python.openTelemetry`. Override individual booleans at
`python.sql.openTelemetry`, `python.http.server.openTelemetry` or
`python.http.client.openTelemetry`, **not** `python.http.openTelemetry`.

| Field | Default | Meaning |
| --- | --- | --- |
| `enabled` | `false` | Master switch for the target. |
| `traces` | `true` | Emit tracing code when enabled. Metrics alone don't propagate trace context. |
| `metrics` | `true` | Emit metrics code when enabled. |

Omitted fields inherit independently. Disabling the target or both signals
removes its telemetry dependency. [Configure signals and package the helpers](python-opentelemetry.md).
Your application supplies the providers and exporters.

## Custom codegen outputs

A deck is an `outputs.json` file describing which files to generate. Set
`enableExternalTemplates: true` **on the language** for trusted filesystem
sources. Relative input paths start at the project root. `classpath:`
looks up resources embedded by linked providers. It doesn't search the
JVM classpath.

### `additionalTemplatesDirectory` (append to bundled outputs)

Set this directory on `sql`, `http.server` or `http.client` to add a deck.
For example, merge this **fragment under `python`** with your SQL settings,
keeping the existing `sql.outputs`:

```json
{
  "enableExternalTemplates": true,
  "sql": {"additionalTemplatesDirectory": "my-templates/sql"}
}
```

Put `outputs.json` and sources in `my-templates/sql/`. Give each entry a
unique `id`. Use `overrides` with an existing output ID to replace a file;
see the [protocol example](../../rust/generator/templates/external/sql-additional-templates-override/outputs.json).
Unknown IDs, repeated overrides, cycles and [path collisions](#path-collision-detection)
fail. You can't override `java.sql.entity` this way. Check [HTTP authentication
restrictions](http-plugin.md#authentication) before replacing HTTP outputs.

Find bundled IDs in the [Python](../../templates/python/src/),
[Java](../../templates/java/src/), [TypeScript](../../templates/typescript/src/)
and [Rust](../../templates/rust/src/) decks. Bundled `.ssp` names identify
renderers. Consumer `.askama`, `.j2` and `.txt` sources use the
[checked Askama subset](rust-custom-templates.md). Use a
[static entry](template-reference.md#output-objects) for literal bytes.

Use [`openTelemetry`](#python-opentelemetry) alone for Python instrumentation.
Appending the telemetry deck as well duplicates `python.telemetry.core`.

### `templateDirectory` (full deck replacement)

Set this directory on `sql`, `http.server` or `http.client` to supply
the entire deck for that block. It's required when there's no bundled
deck. A new language needs the same `base_config.json` beside each
replacement `outputs.json`. Filesystem Java SQL replacements also use
their own conventions and require a service. See [custom templates](custom-templates.md).

## Installed providers

[Bundled targets](support.md) and [standalone executables](rust-run.md#run-one-generator)
use language keys. Neither needs `providers`. Use that key only when a
host runs additional providers and supplies their files to Smithplates.

**Example settings for a host with two approved providers.** The IDs
illustrate the contract; this example doesn't require a public listing.

```json
{
  "providers": {
    "smithplates-cli-rust": {
      "output": "cli",
      "settings": {"service": "demo#Tools"}
    },
    "smithplates-capn-proto-rust": {
      "output": "wire",
      "settings": {"root": "demo#Record"}
    }
  }
}
```

- Put `providers` beside any language keys. Map each base plugin ID to
  `settings` (an object) and `output` (one portable directory name).
  Names must be distinct after lowercasing and Unicode normalization.
  Don't select Smithplates recursively or supply executable paths.
- The host installs and approves each provider and its model dependencies.
  It runs providers on the same projection and sets `SMITHY_PROVIDER_OUTPUTS`
  to an absolute staging directory with one subdirectory per **provider ID**.
  A [Rust host](rust-embedding.md#include-installed-providers) can supply files in memory.
- The CLI reads those files and combines `cli/` and `wire/` with any bundled
  output. Missing or empty results, unsafe names and conflicting files fail
  generation. `--inspect` covers only bundled templates.

## Output root

`sourceOutputDir`, `testOutputDir`, `migrationLocation` and
`migrationDiff.outputDirectory` start at the output root, **not** beside
the settings file. For `sourceOutputDir: "src/generated"`:

| Invocation | Source location |
| --- | --- |
| `./tools/smithplates --settings settings.json --output out < model.json` | `out/src/generated/` |
| `smithy build --projection source --plugin smithplates --output out` with `run::smithplates` | `out/source/smithplates/src/generated/` |
| Rust `Generator::generate` | Relative paths starting with `src/generated/` in `Generation::artifacts`. The host chooses where to write. |

The CLI resolves an explicit `--output` from the working directory. When
omitted, it uses `SMITHY_PLUGIN_DIR` relative to `SMITHY_ROOT_DIR`, or
the working directory if no plugin directory is set. The project root for
settings and template paths is `SMITHY_ROOT_DIR` or the working directory.

Use nonempty relative artifact paths with `/` separators. Don't use absolute
paths, `..`, internal `.` or empty components, backslashes or colons.
`sourceOutputDir` and `testOutputDir` can each be `.` for the output root.
Avoid symlinks in settings and output paths.

### Namespace-aware layout

Python service files follow their Smithy namespace. For the tutorial's
`example.db#WidgetRepository` and `example.api#WidgetApi`, using
`sourceOutputDir: "src/generated"` and `testOutputDir: "tests"`:

```text
src/generated/example/db/widget_repository_protocol.py
src/generated/example/api/widget_api/app_factory.py
src/generated/example/api/health_check_output.py
tests/conftest.py
```

HTTP services have a service subdirectory. Shared models follow their own
shape namespaces. Python `packageName` changes imports, not those directory
paths. Match the import prefix to the source tree: use `src/generated` with
the default `generated`, or `src` with `rootNamespace: ""`. Java entity
paths follow the Java package. Migration SQL has no namespace prefix.

## Generated output ownership

Check the [exit status](rust-run.md#output-and-errors) before using any files.
Keep application code separate. Point tooling at the successful build
(`out/src` on `PYTHONPATH` in the combined example) or [replace dedicated
trees](regeneration.md) including runtime helpers and SQL `tests/conftest.py`.
**Never replace applied migrations** with regenerated snapshots.
