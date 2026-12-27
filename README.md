# Smithplates

Pulling the AI Slop Machine lever to non-deterministically generate deterministic code-generators.

Smithplates generates Python SQL repositories, PostgreSQL and SQLite migrations,
FastAPI servers and HTTP clients for Python, TypeScript and Rust from Smithy models.

**This checkout uses the Rust generator.** It hasn't been released yet.
See the [support matrix](docs/usage/support.md) for bundled targets and limits.
Using the Scala plugin? Follow the [v0.12.1 docs](https://github.com/Jacoby6000/Smithplates/tree/v0.12.1/docs/usage)
or [compare your build and migrate](docs/usage/rust-migration.md).

> **Heavy construction.** Smithplates is early and actively evolving. APIs, generator settings, generated output, module layout, and documentation are all subject to frequent change — sometimes without a long deprecation window. If you try it today, expect churn: breaking changes, moving docs, and shifting golden-test expectations are normal for now. Pin versions if you experiment, and treat anything outside the documented quick-start paths as provisional.

## Quick start

On x86-64 Linux with glibc, [download and verify the CLI](docs/usage/rust-install.md)
from a trusted build. The executable includes the generator and bundled
templates. You can edit your own templates without installing Rust or rustup.

<details>
<summary>Build from a checkout and try the Rust embedding example</summary>

```sh
cd rust
cargo build --locked --release --bin smithplates
cargo run --locked --release -p smithplates --example embed
export PATH="$PWD/target/release:$PATH"
```

The [example](rust/generator/examples/embed.rs) prints the files it would
generate for a small catalog service. The CLI is at `target/release/smithplates`.

</details>

For your own model, import the [Smithplates traits](rust/traits/models/) into
your Smithy assembler. Pass the projected Smithy 2.0 JSON model to the CLI
with a [settings file](docs/usage/configuration.md). From your project directory:

```sh
smithplates --settings settings.json --output out < model.json
```

See [Getting started](docs/usage/getting-started.md) for a first project,
[Run with Java Smithy](docs/usage/rust-run.md#run-with-java-smithy) for
`run::` configuration or [Embed in Rust](docs/usage/rust-embedding.md) to
generate files in memory.

## AI Generated

AI Code in production is a recipe for disaster. Deterministically generated code is a huge boon, and this has been
demonstrably true for so long that code generation pipelines continue to be one of the best ways to produce client/server
interactions that are reliable. This project will test how far we can push the AI to generate generators that provide
higher quality output than the AI would output on its own.

## Architecture

You author a Smithy model. Your Smithy host assembles and projects it.
Smithplates checks the SQL and HTTP contracts, works out which files to
generate from `outputs.json`, then renders them. The CLI and Rust library
share the [same generator](docs/contributing/rust-generator.md).

Keep generated files separate from your application code. The database
access layer generates an interface and implements derived queries. You can
provide your own implementation without overwriting generated output.
There are no stubs you have to edit every time you regenerate.

## Where it is headed

- **Broader language coverage** — SQL and HTTP *server* templates beyond Python, and additional client libraries
- **More database backends and access patterns** (sync/async drivers, connection pooling conventions, alternate placeholder styles)
- **Diff-based incremental migrations** beyond the current generated initial schema files and runtime migration runners

## Documentation

| Audience | Index |
|----------|-------|
| **Users** (generate code in your Smithy project) | [`docs/usage/`](docs/usage/) |
| **Contributors** (develop Smithplates) | [`docs/contributing/`](docs/contributing/) |

**Usage:** [SQL](docs/usage/sql-plugin.md) · [HTTP](docs/usage/http-plugin.md) · [Custom templates](docs/usage/rust-custom-templates.md) · [Examples](docs/usage/examples.md)

**Contributing:** [Build and test](CONTRIBUTING.md) · [Compatibility checks](docs/contributing/rust-parity.md) · [Packaging](docs/contributing/rust-distribution.md)

**Release history:** [`CHANGELOG.md`](CHANGELOG.md) (notable changes since v0.2.5, including the v0.3.0 migration notes)

Conventions: [`AGENTS.md`](AGENTS.md)
