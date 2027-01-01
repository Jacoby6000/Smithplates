# Maintain the guides

Put settings, host setup and generated APIs in [usage](../usage/).
Keep implementation details and tests beside [architecture](architecture.md).
Link new guides from the [application docs](../README.md) or
[contributor guide](../../CONTRIBUTING.md) instead of copying the steps.

## Change checklist

| If you change | Check these together |
| --- | --- |
| A flag, setting or host contract | [CLI](../usage/rust-run.md), [configuration](../usage/configuration.md), [embedding](../usage/rust-embedding.md) and [Java Smithy](rust-java.md) |
| A trait, migration or generated interface | [Trait checks](rust-traits.md), the [SQL](sql-architecture.md) or [HTTP](http-architecture.md) implementation and the affected language guide |
| An artifact or template variable | [Deck and fixture](template-authoring.md), [external templates](../usage/rust-custom-templates.md) and [inspection](../usage/rust-inspect.md) |
| A build, example or test | [Contributing](../../CONTRIBUTING.md), [testing](testing.md), the relevant example or harness README and the script it describes |
| A package or supported target | [Distribution](rust-distribution.md), [installation](../usage/rust-install.md) and [support and limitations](../usage/support.md) |

Record user-visible differences and migration steps in the
[changelog](../../CHANGELOG.md).
Link to the [v0.12.1 guides](https://github.com/Jacoby6000/Smithplates/tree/v0.12.1/docs)
for historical plugin behavior.

## Reusable components

Edit the [Mermaid source](../reusable-components/architecture-pipeline.mmd),
not the [embedded diagram](architecture.md#codegen-pipeline). To add a copy
to another page, insert these lines once, outside a code fence. Replace
`NAME.mmd` in both lines with `architecture-pipeline.mmd`.

```html
<!-- NAME.mmd:start -->
<!-- NAME.mmd:end -->
```

Regenerate the copies from the repository root:

```bash
python3 scripts/docs/sync_reusable_components.py
python3 scripts/docs/sync_reusable_components.py --check
git diff -- docs
```

The [sync script](../../scripts/docs/sync_reusable_components.py) replaces the
first marked block for each component on each page, including untracked pages.
It skips a component on pages without its exact start marker. The pre-commit
hook runs `--check` even when you stage only a Mermaid source. Preview the
diagram at normal width: `--check` compares text but does not render Mermaid.

## Avoid drift

For prose and links, run from the repository root:

```bash
python3 scripts/docs/check-doc-links.py
python3 scripts/docs/sync_reusable_components.py --check
git diff --check
```

The [link checker](../../scripts/docs/check-doc-links.py) uses Git to find Markdown,
including hand-written READMEs under examples, templates and harnesses.
It reports the source line and missing local path or heading. Check inbound
links before renaming a heading. Open external links yourself. The sync
check should exit silently. Neither check executes snippets.

### Run the tutorials

Install the [tutorial tools](../../CONTRIBUTING.md#tools-by-target).
Use [Smithy CLI 1.71.0](../usage/getting-started.md) on `PATH` or set
`SMITHY_BIN` to its executable. Build the CLI below, or set
`SMITHPLATES_BIN` to the matching preview binary.

```bash
(cd rust && cargo build --locked --bin smithplates --target-dir target)
bash scripts/docs/check-docs.sh
```

After checking embeds and links, [tutorials.py](../../scripts/java/tutorials.py)
builds fresh projects from the [shared setup](../usage/getting-started.md),
[HTTP](../tutorials/http.md) and [SQLite](../tutorials/sqlite.md) examples.
Look for `GET /health: 200 ok` and `w1 created, read, renamed and deleted`.
The HTTP check sends a raw request and calls the generated HTTPX client.
The runner uses this checkout's traits and locked Python environment.
Test the public download and setup instructions separately when they change.
The [custom SQL template](../usage/custom-templates.md) check verifies that
the new file and the bundled repository both exist.

If extraction fails, compare the exact level-two or level-three heading
and fence language with `snippet` calls in the script. Keep one block of
each requested language under that heading. Preserve the two lines in the
build-and-list block and the Python wiring command. If the procedure changes,
change the extraction test too. Label incomplete snippets **Fragment**, name
the file or setting they extend and keep them outside extracted sections.
