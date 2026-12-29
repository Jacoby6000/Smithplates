# Roadmap

Check [supported targets](../usage/support.md), [limits](../usage/limitations.md)
and the [changelog](../../CHANGELOG.md) before proposing work. For example,
[forward migrations](../usage/sql-plugin.md#forward-migrations) and
[Java entities](../usage/java-jpa.md) already exist. A proposal should name
the missing operation or mapping.

## Current focus

Keep existing projects working as generated APIs change. For an intentional
difference, show the old and new output, identify affected callers and give
the smallest settings, template or application change needed to upgrade.
Check the [compatibility fixtures](rust-parity.md) and
[upgrade and rollback procedure](rust-upgrade.md).

## Known future work

These are possible contributions, not scheduled releases:

| Proposal | First design question | Evidence to include |
| --- | --- | --- |
| Another SQL dialect | Which schema and query rules differ from [existing dialects](sql-architecture.md)? | Compare DDL and run a repository lifecycle on the database. |
| Another HTTP server framework or TypeScript server | Which [bindings](http-architecture.md) can the framework implement? | Run a generated client against a route and reject an unsupported binding. |
| TypeScript SQL output | Which row and transaction types belong in the [language renderer](template-authoring.md)? | Compile a generated repository and verify commit and rollback. |
| Broader client coverage | Which wire behavior is only checked as generated text? | Add a failing [transport test](integration-tests.md) and show it passing with the fix. |

## Roadmap hygiene

When a feature ships, move its contract and limitations into the usage
guides. Update the relevant example and [verification steps](testing.md),
then remove or narrow the proposal here.
