# Smithplates

![A copper printing press turns a single engraved plate into matching prints.](docs/art/smithplates.png)

Smithplates generates HTTP and database code from [Smithy](https://smithy.io/) models.

For example, define `GET /health` once in Smithy. Smithplates generates the
FastAPI route, a Pydantic response model and a matching HTTPX client. You
decide what counts as healthy. Here's the method from the
[tutorial's `SystemApi` class](docs/tutorials/http.md):

```python
async def health_check(self) -> HealthCheckOutput:
    return HealthCheckOutput(status="ok")
```

Change the URL in Smithy and regenerate both sides. The method stays in
your application.

<a id="rust-preview-this-checkout"></a>

## Quick start

**Starting fresh?** [Set up a project](docs/usage/getting-started.md) on
x86-64 Linux with glibc. The prebuilt CLI is an unreleased preview.
Then choose one result:

- [Serve `GET /health`](docs/tutorials/http.md) and check for HTTP 200
  and `{"status": "ok"}` without starting a server.
- [Store a widget in SQLite](docs/tutorials/sqlite.md), rename it and delete it.

**Already have a model?** [Add Smithplates to your build](docs/usage/)
or [run the Petstore example](example/) with its checked-in code.

## What you can generate

- **[HTTP servers](docs/usage/http-plugin.md):** Python FastAPI routes and service protocols.
- **HTTP clients:** [Python](docs/usage/python-client-bindings.md) (HTTPX or HTTPX2),
  [TypeScript](docs/usage/typescript.md) (Fetch or axios) and
  [Rust](docs/usage/rust-http-client.md) (async reqwest, or request bindings
  and blocking ureq for a limited set of GET operations).
- **[Python SQL](docs/usage/sql-plugin.md):** SQLite and PostgreSQL migrations, async repositories and tests.
- **[Java SQL](docs/usage/java-jpa.md):** Jakarta Persistence entities for modeled tables.

The `smithplates` CLI and Rust library run the [bundled generators](docs/contributing/architecture.md#provider-boundaries)
in process. Combine targets in [one settings file](docs/usage/configuration.md#common-layouts);
you don't need to install a generator per language.

Keep service implementations, custom queries and application tests outside
the generated tree. Check the [supported targets and limits](docs/usage/support.md)
before choosing a library or database. You can
[edit type-checked templates](docs/usage/custom-templates.md) with
the prebuilt CLI, without installing Rust.

<a id="ai-generated"></a>

## Why I built this

I'm pulling the AI Slop Machine lever to see if it can write a deterministic
code generator. I'd rather test one generator than ask AI to write the same
client and server code every time I change an API.

<a id="architecture"></a>
<a id="where-it-is-headed"></a>

## Documentation

[Developer guides](docs/) · [Troubleshooting](docs/usage/troubleshooting.md) ·
[Contributing](CONTRIBUTING.md) ·
[Changelog](CHANGELOG.md) · [MIT license](LICENSE)

**Using the old Maven plugin?** The Scala plugin `0.12.1` has its own
[versioned documentation](https://github.com/Jacoby6000/Smithplates/tree/v0.12.1/docs/usage).
[Compare generated files before migrating](docs/usage/rust-migration.md).
