# Maintain the guides

Write the procedure where the reader will look for it. Put settings, host
setup and generated APIs in [usage](../usage/). Put implementation decisions,
source paths and checks in [contributing](README.md). Link to the procedure
from indexes and nearby READMEs instead of maintaining a second copy.

## Change checklist

| If you change | Check these together |
| --- | --- |
| A flag, setting or host contract | [CLI](../usage/rust-run.md), [configuration](../usage/configuration.md), [embedding](../usage/rust-embedding.md) and [Java Smithy](rust-java.md) |
| A trait, migration or generated interface | [Trait checks](rust-traits.md), the [SQL](sql-architecture.md) or [HTTP](http-architecture.md) implementation and the affected language guide |
| An artifact or template variable | [Deck and fixture](template-authoring.md), [external templates](../usage/rust-custom-templates.md) and [inspection](../usage/rust-inspect.md) |
| A build, example or test | [Contributing](../../CONTRIBUTING.md), [testing](testing.md), the relevant example or harness README and the script it describes |
| A package or supported target | [Distribution](rust-distribution.md), [installation](../usage/rust-install.md), [support](../usage/support.md) and [limits](../usage/limitations.md) |

Record user-visible differences and migration steps in the
[changelog](../../CHANGELOG.md). Keep proposals on the [roadmap](roadmap.md).
Link to the [v0.12.1 guides](https://github.com/Jacoby6000/Smithplates/tree/v0.12.1/docs)
for historical plugin behavior.

## Reusable components

For the pipeline figure, edit the [Mermaid source](../reusable-components/architecture-pipeline.mmd)
and run `python3 scripts/sync_reusable_components.py` from the repository
root. Review the [rendered copy](architecture.md#codegen-pipeline) at normal
width. See [marker syntax](../reusable-components/README.md) to add a copy.

## Avoid drift

For prose and links, run from the repository root:

```bash
python3 scripts/check-doc-links.py
python3 scripts/sync_reusable_components.py --check
git diff --check
```

The [link checker](../../scripts/check-doc-links.py) uses Git to find Markdown,
including hand-written READMEs under examples, templates and harnesses.
It reports the source line and missing local path or heading. Check inbound
links before renaming a heading. Open external links yourself. The sync
check should exit silently. Neither check executes snippets.

### Run the tutorials

Use Java Smithy CLI **1.71.0** on a full JDK 17, `uv` and the [generator tools](../../CONTRIBUTING.md#tools-by-target).
The published plugin needs Maven Central or a populated cache and
`sun.misc.Unsafe`. Use the [full JDK launcher](../usage/getting-started.md#1-use-the-released-plugin)
from a separate project or the [CI launcher](../../.github/workflows/rust-generator.yml).
Keep its environment variables set when you return to the checkout. Set
`SMITHY_BIN` or `SMITHPLATES_BIN` to select a different executable.

```bash
(cd rust && cargo build --locked --bin smithplates --target-dir target)
bash scripts/check-docs.sh
```

After checking embeds and links, [tutorials.py](../../scripts/rust-java/tutorials.py)
extracts inputs from [Getting started](../usage/getting-started.md) into
fresh projects. Expect four quickstart passes: SQL and HTTP with both the
released 0.12.1 plugin and Rust preview. A fifth pass checks that the
[custom SQL template](../usage/custom-templates.md) adds a file and retains
the bundled repository.

If extraction fails, compare the exact level-two or level-three heading
and fence language with `snippet` calls in the script. Keep one block of
each requested language under that heading. Preserve the two lines in the
build-and-list block and the Python wiring command. If the procedure changes,
change the extraction test too. Label incomplete snippets **Fragment**, name
the file or setting they extend and keep them outside extracted sections.
