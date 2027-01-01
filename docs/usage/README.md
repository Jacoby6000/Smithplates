# Add Smithplates to an existing project

Choose the input your build already produces. For a new project, use the
[step-by-step setup](getting-started.md). For a specific option or error,
see [settings](configuration.md) or [troubleshooting](troubleshooting.md).

| Starting point | What to do |
| --- | --- |
| `.smithy` files | [Install the preview CLI](rust-install.md) and [add a `run::` command to Java Smithy](rust-run.md#run-with-java-smithy). |
| Projected Smithy 2.0 JSON | [Pass the JSON on stdin](rust-run.md#run-directly). Your build handles assembly and projection. |
| A Rust host with an assembled model | [Call the library](rust-embedding.md) and publish the returned files. |
| Checked-in output | [Compare it with a fresh build](rust-migration.md) before changing imports. |

The preview CLI includes all [bundled targets](support.md). To run a
[standalone generator](rust-run.md#run-one-generator) instead, install its
[matching model package](rust-install.md#standalone-provider-packages).

## Generate one target first

1. Copy the [HTTP](http-plugin.md#configuration) or [SQL](sql-plugin.md#configuration)
   settings. Start `settings.json` with the **output language**.
2. [Select one service](configuration.md#service-filter-behavior) and generate
   into a new directory. Reusing an [output root](configuration.md#output-root)
   can leave obsolete modules behind. SQL snapshots include **all** projected tables.
3. [Make a request](http-plugin.md#generated-client-output) or
   [call a repository](sql/repositories.md) before adding another target.

## What stays in your application

Keep route implementations, custom queries, database connections and startup
code outside the generated tree. The [Petstore update](../../example/README.md#follow-an-update)
shows where an adapter translates API values to repository arguments.

When you change the model, [review a fresh build](regeneration.md) before
replacing any checked-in files. [Find a guide by task](../README.md).
