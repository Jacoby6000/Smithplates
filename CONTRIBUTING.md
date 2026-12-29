# Contributing to Smithplates

Start with the smallest check that exercises your change. Run commands from
the repository root unless a section says otherwise. For a first build, see
[getting started](docs/contributing/getting-started.md).

## Find the change

| Change | Start here | First check |
| --- | --- | --- |
| Guide, link or diagram | [Docs maintenance](docs/contributing/docs-maintenance.md) | `python3 scripts/check-doc-links.py` |
| Smithy trait or selector | [Trait IDL](rust/traits/models/) and [assembly tests](docs/contributing/rust-traits.md) | `(cd rust && cargo test --locked -p smithplates-traits)` |
| CLI arguments, paths or publication | [main.rs](rust/generator/src/main.rs) | `(cd rust && cargo test --locked -p smithplates --test cli)` |
| Settings and defaults | [settings.rs](rust/generator/src/settings.rs) | `(cd rust && cargo test --locked -p smithplates --lib settings::)` |
| Model selection or file planning | [Generator stages](docs/contributing/rust-generator.md#stage-boundaries) | `(cd rust && cargo test --locked -p smithplates --test split)` |
| Tables, migrations or queries | [SQL architecture](docs/contributing/sql-architecture.md) | [SQL tests](docs/contributing/testing.md#unit-tests) |
| Java entities | [jpa.rs](rust/generator/src/jpa.rs) | `(cd rust && cargo test --locked -p smithplates --test jpa)` |
| Routes, wire formats or clients | [HTTP change map](docs/contributing/http-architecture.md#change-map) | [Binding tests](docs/contributing/http-architecture.md#test-coverage) |
| Generated file, helper or template | [Template authoring](docs/contributing/template-authoring.md) | [Compare one fixture](docs/contributing/testing.md#golden-render-tests) |
| OpenAPI export | [Transform](rust/generator/src/openapi.rs) | `(cd rust && cargo test --locked -p smithplates --lib openapi::)` |
| Petstore project | [Examples](example/) and [example harnesses](example-harnesses/) | [Try a request](example/README.md), then [rebuild the project](docs/contributing/testing.md#example-tests) |

## Validate a change

`./validate --target generator` checks the Rust **generator** without Java.
`./validate --target rust` exercises the **generated reqwest client**.
Use `./validate --help` for the current options.

| `--target` | What runs with the default actions |
| --- | --- |
| `generator` (alias `plugin`) | Workspace formatting, Clippy and locked Cargo tests |
| `templates` | Golden comparisons and Java, Python, telemetry, TypeScript and Rust harnesses |
| `python` | Python SQL and HTTP fixtures, plus OpenTelemetry |
| `python/db` | Python SQL fixtures and both database dialects |
| `python/db/sqlite`, `python/db/postgres` | All Python SQL comparisons, then one dialect on checked-in output |
| `typescript`, `rust` | The selected client fixtures and harness |
| `examples/python`, `examples/typescript` | One project; Python tests also use the OpenAPI reference client |
| `examples` | Both projects and the OpenAPI reference build |
| `all` (default) | Generator, templates and examples |

Pass `lint` (alias `build`) or `test` before `--target` to run one action.
For example, `./validate lint --target typescript` checks tracked fixtures;
`./validate test --target typescript` compares and exercises fresh output.
The default `lint,test` avoids repeating linters included in fresh-output
harnesses. [PowerShell](validate.ps1) forwards to Bash, for example
`.\validate.ps1 -Target generator`.

### Tools by target

Use local tools on `PATH`. For repository scripts use Bash 4+, Git and GNU
utilities including `find`, `tar`, `realpath` and `sha256sum`.

| Work | Additional tools |
| --- | --- |
| Generator and local CLI builds | [rustup](https://rustup.rs/) and a C linker. Run Cargo in `rust/` for the [pinned toolchain](rust/rust-toolchain.toml). |
| Golden comparisons, including one fixture | Generator tools, Python 3, JDK 17, `coursier` and `jq`. Projection covers all languages. |
| Python | `uv` for formatting and tests. Use Python 3.12+ for telemetry and tutorials. Use Docker for PostgreSQL and telemetry; SQLite alone needs no Docker. |
| TypeScript | Node.js (CI uses 22) and npm |
| Generated Rust | rustup with the [client harness toolchain](language-test-harnesses/rust/rust-toolchain.toml) |
| Examples | Generator and relevant language tools, Python 3, JDK 17 and Java Smithy CLI 1.71.0 (`SMITHY_BIN`, `smithy` or the Coursier fallback). The reference build downloads OpenAPI Generator with `curl` on first use. |
| Docs | Python 3 for [links and embeds](docs/contributing/docs-maintenance.md); runnable tutorials also need the CLI, Java Smithy and `uv`. |

## Before opening a pull request

1. Reproduce the problem with a small, domain-neutral case. Cover the
   expected result and the error or boundary condition. For output changes,
   review the [compatibility baseline](docs/contributing/rust-parity.md)
   before changing any expected files.
2. Update [usage](docs/usage/), [contributor guidance](docs/contributing/)
   and the [changelog](CHANGELOG.md) as appropriate. Explain any migration.
3. Save local example edits first. **`./validate` regenerates files under
   `example/`**, including generated sources and tests. Run it, then inspect
   `git status --short` and `git diff --check`. Run the
   [docs checks](docs/contributing/docs-maintenance.md#avoid-drift) separately.
4. Describe the behavior change, affected targets and any checks you could
   not run. Use `./validate` as the pull request test plan.
