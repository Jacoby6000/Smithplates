# Release

Smithplates publishes `com.jacoby6000:smithplates-plugin` as the consumer-facing coordinate. The plugin's transitive compile graph is also published so Maven resolves trait, renderer, and precompiled-template jars.

Release history and migration notes live in [`CHANGELOG.md`](../../CHANGELOG.md). Update that file in the same PR as user-visible behavior changes.

## Local publish

Use local Maven publishing when validating a consumer `smithy build` against local changes:

```bash
sbtn publishM2
```

Consumer `smithy-build.json` files should reference the version printed by:

```bash
sbtn print smithplatesPlugin/version
```

Build and publish require **JDK 17**.

Javadoc JARs keep API pages, navigation links, search indexes and configuration.
`sbt-salad-days` removes fonts and Inkuire scripts. `project/ScaladocAssets.scala`
rewrites shared asset links in packaged HTML to a pinned jsDelivr URL. Styling,
icons and interactive features need network access. Run `sbtn doc` for local
assets and type-signature search. Packaging never downloads assets.

### Refreshing shared Scaladoc assets

If the generated assets differ from the pinned set, packaging logs the new
fingerprint and keeps the local files after `sbt-salad-days` filtering.

1. Run `sbtn smithplatesPlugin/Compile/doc`. From `modules/smithplates-plugin/target/api/`,
   copy `favicon.ico`, `images/`, `fonts/`, `styles/`, `hljs/` and `scripts/`
   into a Scala-version directory on the `static-scaladoc-assets` branch.
   Exclude `scripts/inkuire*`, `scripts/data.js`, `scripts/searchData.js` and
   `scripts/scastieConfiguration.js`. Check upstream licenses and notices.
2. Commit and push the assets without rewriting history. Update `revision`,
   the version in `baseUrl`, and `fingerprint` in `project/ScaladocAssets.scala`.
   The fingerprint covers the shared paths and bytes after plugin filtering.
3. Run `sbtn publishM2`. Extract a Javadoc JAR and check a nested API page,
   its styles, navigation and search. Confirm `sbtn doc` still uses local files.

## Maven Central

Releases are automated with `sbt-ci-release`.

Before `sonaBundle` creates the upload ZIP, `trimSignatureChecksums` removes
only `.asc.md5` and `.asc.sha1` from staging. Central gets the signatures and
the MD5 and SHA-1 checksums for each original artifact.

- Stable releases are created from annotated tags beginning with `v`.
- Main-branch snapshots publish unique `-SNAPSHOT` versions derived from git history.
- Maintainers can trigger PR snapshots with the `!release` workflow when appropriate.

Only the plugin is the public coordinate users add manually. Renderer and IR modules are published because the plugin POM depends on them.

After tagging a stable release, ensure [`CHANGELOG.md`](../../CHANGELOG.md) has a dated section for that version (move items out of `Unreleased`) and that the compare links at the bottom of the file point at the new tags.

## Generated examples

The Python and TypeScript examples store rendered `smithy-build.json` files. When versions change or templates are updated, regenerate them with:

```bash
bash scripts/render-smithy-build.sh all
```

The render script filters `sbtn` output to avoid recording thin-client log lines as Maven versions. End-to-end example regeneration: `./scripts/run-example-build.sh all`.

Python example regeneration synchronizes the generated root `tests/conftest.py`
with the generated SQL tests. This fixture owns the disposable PostgreSQL test
database contract; keep example-specific HTTP setup in its test modules rather
than adding it to the generator-owned root fixture.

## Python OpenTelemetry release checks

1. Before publication, require `./validate` including the
   [Python telemetry harness](../../language-test-harnesses/python-otel/run-tests.sh)
   (API only, both signals, HTTPX2, metrics only and traces only). Verify
   sampled parent and fresh-root chains, concurrent
   isolation, unsampled metrics, failure counts, WebSocket cleanup and SQL
   outcomes against [the catalog](../usage/python-opentelemetry.md).
2. In a clean consumer environment with empty Smithy and Maven caches, no
   local plugin jars, resolver overrides or ignored dependency resolution,
   follow [the collector example](../../example/python-otel/) with the actual
   published version. Check `smithy-build.json` references only the public
   coordinate. Confirm both HTTP responses, parent IDs, repository spans
   and metric deltas in the pinned local collector.
3. In separate clean output trees regenerate the same consumer with
   `openTelemetry` omitted and with `{"enabled":false}`. Compare generated
   sources and tests byte for byte against each other and the disabled
   baseline. Run the disabled consumer without OpenTelemetry installed;
   check for stale imports or helpers. Use a plain application bootstrap,
   since the collector demo itself imports the SDK.
4. After verification, record the released version and link the release
   notes on [#80](https://github.com/Jacoby6000/Smithplates/issues/80).

## Secrets

Release workflows require Central Portal and PGP credentials configured in GitHub Actions. See [Getting started — GitHub Actions secrets](getting-started.md#github-actions-secrets) for the current secret names and operational details.
