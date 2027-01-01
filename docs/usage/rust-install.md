# Install the Smithplates CLI

Install the prebuilt **0.1.0 preview** and its five Smithy trait definitions
in your project. Pin the commit as well as the version: this generator is
unreleased. Don't mix these files with the [Scala 0.12.1 plugin](../tutorials/scala.md#1-use-the-released-plugin).

The binary reads projected JSON and includes the bundled templates. It runs
offline without Rust, a JVM or a checkout. If you're starting a new project
from `.smithy` files, [set up Java Smithy first](getting-started.md).

## Platform support

The preview archive is available only for **x86-64 Linux with glibc**
(`x86_64-unknown-linux-gnu`). Check the host:

```sh
uname -sm
getconf GNU_LIBC_VERSION
```

Expect `Linux x86_64` and `glibc` followed by a version. The binary needs
a compatible dynamic loader, glibc, `libgcc_s` and `/proc/self/fd`. Don't
use this archive on musl (including standard Alpine Linux). [Native tests](../contributing/rust-distribution.md#native-package-dry-runs)
on Linux ARM64, macOS and Windows don't provide downloads.

## Verify and unpack

1. Sign in to GitHub and open [Actions → Rust generator](https://github.com/Smithplates/Smithplates/actions/workflows/rust-generator.yml).
   Choose a successful run for a commit you trust. Verify the repository,
   branch and full commit SHA before using its code. Prefer a reviewed
   `main` build over an unfamiliar pull request.
2. Under **Artifacts**, download `smithplates-linux-x86_64-<commit SHA>`.
   Extract the ZIP into a new `download/` directory in your project. You
   need the **`-gnu.tar.gz`** archive and its `.sha256` file, not `-src.tar.gz`.
3. In the run's **verify** job, open **Run cargo xtask ci**. Find the
   digest beside the Linux archive's filename. From your **project root**, run:

```sh
dist=smithplates-0.1.0-x86_64-unknown-linux-gnu
sha256sum "download/$dist.tar.gz"
(cd download && sha256sum -c "$dist.tar.gz.sha256")
```

The first digest must match the log, **not** the ZIP digest. The second
check must print `smithplates-0.1.0-x86_64-unknown-linux-gnu.tar.gz: OK`.
Stop if either check fails. A checksum bundled with an untrusted download
doesn't establish its origin.

Check that `tools/smithplates` and `traits/` don't already exist. In the
same shell, install the binary and matching trait definitions:

```sh
tar -xzf "download/$dist.tar.gz" -C download
install -Dm755 "download/$dist/bin/smithplates" tools/smithplates
mkdir traits && cp "download/$dist/models/"*.smithy traits/
./tools/smithplates --version
ls traits/
```

Expect `smithplates 0.1.0` and these files directly under `traits/`:

```text
smithplates.codegen.http.client-bindings.smithy
smithplates.codegen.http.model-policies.smithy
smithplates.codegen.http.smithy
smithplates.codegen.sql.service.smithy
smithplates.codegen.sql.smithy
```

Replace the executable and five IDLs together on upgrade. If you use
[editable pages](rust-custom-templates.md#edit-renderer-sources), reapply
your changes to the matching source archive. Check a clean generation
before switching. To roll back, restore the previous executable, imports,
settings and edited pages together and regenerate in a fresh directory.
Keep `LICENSE` and `licenses/` from the archive when redistributing the binary.

If another guide uses `smithplates` without the `./tools/` prefix, run
`export PATH="$PWD/tools:$PATH"` from the project root for this shell.

## Standalone provider packages

The aggregate preview installation above provides one `smithplates` executable
and all five trait IDLs; bundled targets need no provider model package.
Standalone language provider packages are separate: they install only one
provider executable and declare only one feature-core model package
prerequisite:

| Standalone providers | Model package prerequisite |
| --- | --- |
| [smithplates-http-rust](https://github.com/Smithplates/smithplates-http-rust), [smithplates-http-python](https://github.com/Smithplates/smithplates-http-python), [smithplates-http-typescript](https://github.com/Smithplates/smithplates-http-typescript) | `Smithplates/smithplates-http-core:v0.1.0` (`smithplates-http-models` 0.1.0, three HTTP trait models) |
| [smithplates-sql-python](https://github.com/Smithplates/smithplates-sql-python), [smithplates-jpa-java](https://github.com/Smithplates/smithplates-jpa-java) | `Smithplates/smithplates-sql-core:v0.1.0` (`smithplates-sql-models` 0.1.0, two SQL trait models) |

Standalone packages do not depend on `Smithplates/Smithplates` and do not
install or run the aggregate CLI. Import the model package's IDLs in Java
Smithy before projection; each provider binary reads projected Smithy 2.0 JSON
on stdin. Runtime libraries stay separate application prerequisites documented
in each provider README (Pydantic/FastAPI or HTTPX/WebSockets for Python HTTP,
Pydantic and `aiosqlite`/`psycopg` for Python SQL, Node.js and axios for
TypeScript, ureq/reqwest and serde for Rust, Jakarta Persistence 3.2 and JDBC
for Java).

Keep the provider release version/tag, model package coordinate/version and
runtime pins aligned. To upgrade or roll back, replace the provider executable
and matching feature-core model package together, regenerate into a fresh
folder and compare before switching. Never mix model package versions or add
the aggregate package as a provider dependency. Standalone providers publish
and request registration only through their guarded `Release` workflows after
maintainer approval; local checkouts, fixtures and this guide do not create
tags, publish releases or enable deployment.

## Run the generator

- **Tutorial project:** [connect Java Smithy to the CLI](getting-started.md#connect-java-smithy-to-the-cli).
- **Existing Smithy project:** [configure Java Smithy](rust-run.md#run-with-java-smithy)
  to import `traits/` once, before projection.
- **Projected Smithy 2.0 JSON:** [run the CLI directly](rust-run.md#run-directly).

[Rust hosts](rust-embedding.md) and users editing bundled pages need the
matching `-src.tar.gz` workspace.
For a protected `rust-vX.Y.Z` release, [verify the public assets](../contributing/rust-distribution.md#approve-publication-and-registration)
against the tag run. The standalone CLI, five IDLs and `rusty-smithy.json`
accompany the archives. The verification inventory `smithplates-assets.json`
is available only in the [build evidence](../contributing/rust-distribution.md#download-and-verify).
