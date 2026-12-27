# Docs maintenance

Smithplates keeps user docs and contributor docs separate:

- `docs/usage/` is for CLI users, library hosts and users of generated code.
- `docs/contributing/` is for people changing Smithplates itself.

When behavior changes, update the docs that match the affected audience.

## User docs

Update `docs/usage/` when changing:

- CLI arguments, library APIs, settings or Smithy host configuration;
- generated output paths;
- SQL or HTTP modeling conventions;
- runtime behavior of generated artifacts;
- supported languages, frameworks, dialects, or templates;
- examples users are expected to copy.

## Contributor docs

Update `docs/contributing/` when changing:

- Rust workspace or module boundaries;
- renderer or extractor responsibilities;
- validation style;
- test commands or CI behavior;
- release or publish workflows;
- bundled renderers or external template evaluation;
- reusable docs components.

## Reusable components

Shared diagrams live under `docs/reusable-components/`. Edit the source component, then refresh embedded copies:

```bash
python3 scripts/sync_reusable_components.py
python3 scripts/sync_reusable_components.py --check
```

Review the Markdown changes. The [pre-commit hook](../../.pre-commit-config.yaml)
and [Rust generator workflow](../../.github/workflows/rust-generator.yml)
run the check.

## Avoid drift

After building the debug command in `rust/`, run these checks from the
repository root with Java Smithy 1.71.0 on `PATH` and `uv` installed:

```sh
bash scripts/check-docs.sh
```

This checks reusable components, relative links and headings. It extracts the SQL
and HTTP examples from [Getting started](../usage/getting-started.md) and
runs their Python scripts in fresh projects against the published `0.12.1`
plugin and the Rust preview. The published checks need Maven Central access
or a populated cache. The preview also runs the [custom SQL template](../usage/custom-templates.md#tutorial-append-a-custom-artifact)
and checks the added file and bundled repository. Set `SMITHY_BIN` or
`SMITHPLATES_BIN` to select a specific assembler or Rust generator.

Keep each runnable input under its own heading with one fenced block per
language. The checks extract these blocks by heading and language. Label
incomplete examples **Fragment** and say which file or setting they extend.
Keep fragments outside the sections extracted by the checks.

- Keep `README.md`, `docs/README.md`, and section indexes short and navigational.
- Prefer one canonical explanation for a behavior, then link to it.
- Link previous plugin instructions to the [v0.12.1 documentation](https://github.com/Jacoby6000/Smithplates/tree/v0.12.1/docs).
- Keep roadmap items out of current-behavior guides unless they are clearly labeled as limitations or future work.
- Treat `example/python/` as the canonical full-stack consumer reference.
- Treat `example/typescript/` as the canonical HTTP **client-only** (TypeScript) reference.

## Change checklist

Check the pages that cover the changed behavior:

| Change | Docs to check |
|--------|---------------|
| Settings or host integration | [Configuration](../usage/configuration.md), [CLI](../usage/rust-run.md), [embedding](../usage/rust-embedding.md) |
| SQL modeling or generated DB behavior | [SQL guide](../usage/sql-plugin.md), [SQL architecture](sql-architecture.md) |
| HTTP modeling or generated API behavior | [HTTP guide](../usage/http-plugin.md), [HTTP architecture](http-architecture.md), [OpenAPI](rust-openapi.md) |
| Template layout or bundled artifacts | [Template authoring](template-authoring.md), [external templates](../usage/rust-custom-templates.md) |
| Example workflow or generated config | [Examples](../usage/examples.md), example READMEs and configuration files |
| Test commands, CI or harness behavior | [Contributing](../../CONTRIBUTING.md), [testing](testing.md), harness READMEs |
| Packaging or release process | [Distribution](rust-distribution.md), [installation](../usage/rust-install.md) |
| Supported targets or planned work | [Support matrix](../usage/support.md), [limitations](../usage/limitations.md), [roadmap](roadmap.md) |
| User-visible changes | [Changelog](../../CHANGELOG.md), including migration steps for breaking changes |
