# Smithplates

Smithplates generates HTTP and database code from [Smithy](https://smithy.io/) models.
The Rust generator is an **unreleased preview**.

![A copper printing press turns a single engraved plate into matching prints.](docs/art/smithplates.png)

## Try the Petstore without installing Smithplates

The [Python Petstore](example/) includes generated code. From the repository
root with Bash 4+, `uv` and Python 3.12 with SQLite 3.35+, run:

```bash
./example/tests/run-tests.sh python python pet-crud-lifecycle
```

Expect `PASS pet-crud-lifecycle` and `failed: 0`. The last request checks
that reading the deleted pet returns HTTP 404.

## Generate your first project

[Set up a new project](docs/usage/getting-started.md) with Java Smithy 1.71.0
and Python 3.12+. The prebuilt CLI runs on x86-64 Linux with glibc 2.34+.
Sign in to GitHub to download it. Choose one check:

- [Call a FastAPI route with a generated HTTPX client](docs/tutorials/http.md):
  `GET /health: 200 ok`.
- [Use a generated repository with SQLite 3.35+](docs/tutorials/sqlite.md):
  `w1 created, read, renamed and deleted`.

In the HTTP example, Smithplates generates the route, response model and
client. You decide what counts as healthy in `check_http.py`:

```python
async def health_check(self) -> HealthCheckOutput:
    return HealthCheckOutput(status="ok")
```

To [change the route](docs/tutorials/http.md#change-the-response-or-route),
edit `model/api.smithy`, regenerate both sides and update the raw GET
and printed path in the test. Your method stays in the application.

Already have a model? [Add Smithplates to your build](docs/usage/).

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

## Why I built this

I'm pulling the AI Slop Machine lever to see if it can write a deterministic
code generator. I'd rather test one generator than ask AI to write the same
client and server code every time I change an API.

## Documentation

[Developer guides](docs/) · [Troubleshooting](docs/usage/troubleshooting.md) ·
[Contributing](CONTRIBUTING.md) ·
[Changelog](CHANGELOG.md) · [MIT license](LICENSE)
