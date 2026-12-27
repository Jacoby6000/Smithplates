# Smithplates

Smithplates generates database and HTTP code from Smithy models:

- **Python SQL:** initial SQLite and PostgreSQL migrations, async repositories
  with derived queries, transaction helpers and tests.
- **[Java SQL](docs/usage/java-jpa.md) (Rust preview):** Jakarta Persistence entities for modeled tables.
- **Python HTTP servers:** FastAPI routes, service protocols and Pydantic models.
- **HTTP clients:** Python (HTTPX or HTTPX2), TypeScript (Fetch or axios)
  and Rust (async reqwest for a subset of JSON APIs).

See the [support matrix](docs/usage/support.md) for runtime requirements and limits.
Keep your service implementations, custom queries and subsequent migrations
outside the generated tree so you can regenerate it safely.

## Quick start

**[Generate your first project with the released 0.12.1 plugin](docs/usage/getting-started.md#1-use-the-released-plugin).**
Java Smithy downloads `com.jacoby6000:smithplates-plugin:0.12.1` from Maven
Central. This is the historical Scala baseline. Try a
[SQLite insert and lookup](docs/usage/getting-started.md#sql-quickstart)
or a [FastAPI `GET /health` request](docs/usage/getting-started.md#http-quickstart).

### Rust preview (this checkout)

The current implementation is Rust and is unreleased. [Install the verified
Linux CLI](docs/usage/rust-install.md) to generate code and edit checked
templates without Rust, rustup or a JVM plugin.
[Run the same tutorials with the Rust CLI](docs/usage/getting-started.md#1-connect-java-smithy-to-the-cli)
using Java Smithy's `run::smithplates`, or [compare and migrate an existing build](docs/usage/rust-migration.md).

If you already have a projected Smithy 2.0 JSON model, [run the CLI directly](docs/usage/rust-run.md)
with a [settings file](docs/usage/configuration.md):

```sh
smithplates --settings settings.json --output out < model.json
```

Smithplates is evolving quickly. Pin your version and review generated changes
before upgrading.

## AI Generated

Pulling the AI Slop Machine lever to non-deterministically generate deterministic code-generators.

AI Code in production is a recipe for disaster. Deterministically generated code is a huge boon, and this has been
demonstrably true for so long that code generation pipelines continue to be one of the best ways to produce client/server
interactions that are reliable. This project will test how far we can push the AI to generate generators that provide
higher quality output than the AI would output on its own.

## Architecture

You author a Smithy model. Your Smithy host assembles and projects it.
Smithplates checks the SQL and HTTP contracts, works out which files to
generate from `outputs.json`, then renders them. The CLI and Rust library
share the [same generator](docs/contributing/rust-generator.md).

## Where it is headed

- **Broader language coverage** — SQL and HTTP *server* templates beyond Python, and additional client libraries
- **More database backends and access patterns** (sync/async drivers, connection pooling conventions, alternate placeholder styles)
- **Diff-based incremental migrations** beyond the current generated initial schema files and runtime migration runners

## Documentation

- **Tutorials:** [Getting started](docs/usage/getting-started.md) · [Example projects](docs/usage/examples.md)
- **Task guides:** [SQL](docs/usage/sql-plugin.md) · [HTTP](docs/usage/http-plugin.md) · [Custom templates](docs/usage/rust-custom-templates.md) · [Embed in Rust](docs/usage/rust-embedding.md)
- **Reference:** [Usage index](docs/usage/) · [Configuration](docs/usage/configuration.md) · [Release history](CHANGELOG.md) · [v0.12.1 docs](https://github.com/Jacoby6000/Smithplates/tree/v0.12.1/docs/usage)
- **Contributors:** [Build and test](CONTRIBUTING.md) · [Architecture](docs/contributing/rust-generator.md) · [Contributor guides](docs/contributing/) · [Conventions](AGENTS.md)
