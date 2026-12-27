# Roadmap

Use the [support matrix](../usage/support.md) and [limitations](../usage/limitations.md)
to check current behavior. See the [changelog](../../CHANGELOG.md) for shipped
changes and the [v0.12.1 roadmap](https://github.com/Jacoby6000/Smithplates/blob/v0.12.1/docs/contributing/roadmap.md)
for earlier plans.

## Current focus

When changing generated APIs, check the [compatibility fixtures](rust-parity.md)
and [consumer migration](rust-upgrade.md). Document intentional differences
and how consumers can update their settings, templates or application code.

## Known future work

Possible extensions include incremental schema migrations, additional SQL
dialects, more HTTP server frameworks, TypeScript server or SQL output,
and broader execution tests for generated clients. These are proposals.

## Roadmap hygiene

For each proposal, describe the user-visible behavior, identify the generator
stage that owns it, and specify which [tests](testing.md) prove it works.
Update the usage guide and examples when the feature ships.
