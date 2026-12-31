# Add Smithplates to an existing project

Choose the input your build already produces. For a new project, use the
[step-by-step setup](getting-started.md) instead.

| Starting point | What to do |
| --- | --- |
| `.smithy` files and `smithy-build.json` | [Install the CLI and five trait definitions](rust-install.md). Import the traits and add a [`run::` command](rust-run.md#run-with-java-smithy). |
| A projected Smithy 2.0 JSON model | [Pass the JSON on stdin](rust-run.md#run-directly) to `smithplates` or [one generator](rust-run.md#run-one-generator). Your build owns assembly and projection. |
| An application that already hosts a Rust build | [Call the library](rust-embedding.md) and decide how to publish the returned files. |
| `com.jacoby6000:smithplates-plugin:0.12.1` | [Keep the Maven build](../tutorials/scala.md) or [rehearse a migration](rust-migration.md) with separate output trees. |

## Generate one target first

1. Pick a [supported client, framework or database](support.md).
   Check the runtime dependencies before adding the generated files to your build.
2. Copy the relevant [HTTP](http-plugin.md) or [SQL](sql-plugin.md) settings.
   For the CLI, `settings.json` starts with the language key.
   Use a [service filter](configuration.md#output-entry-fields) to try one service.
3. Generate into an empty directory. Find the
   [output root](configuration.md#output-root) and check the package imports.
   Run a real request or database operation before adding another target.

## What stays in your application

Keep route implementations, custom queries, database connections and startup
code outside the generated tree. The [Petstore update](../../example/README.md#follow-an-update)
shows where an adapter translates API values to repository arguments.

When you change the model, [review a fresh build](regeneration.md) before
replacing any checked-in files. [Find a guide by task](../README.md).
