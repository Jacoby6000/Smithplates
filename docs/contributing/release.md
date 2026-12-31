# Review a Rust release candidate

Record the reviewed commit SHA, version, target, workflow URLs and archive
hashes with the reports below. The [generator workflow](../../.github/workflows/rust-generator.yml)
tests benchmark eligibility rules and rehearses upgrade and rollback with
the debug executable. Run both checks against the verified candidate
archive before tagging.

## Before tagging

1. Check both crate versions, the [support matrix](../usage/support.md),
   [release notes](../../CHANGELOG.md) and [migration steps](../usage/rust-migration.md).
   Check [provider revisions, locks and resource mirrors](rust-distribution.md#update-provider-pins).
   Identify changes to generated APIs, storage and templates.
2. Run `./validate` from the root. Review the [full fixture comparison and
   execution logs](rust-parity.md) and [both Java Smithy matrices](rust-java.md).
   Account for every target, rejection and output difference. A focused
   run cannot establish full coverage.
3. [Build and verify the distribution](rust-distribution.md) on the reviewed
   branch. Check the installed CLI against the fixtures. Keep the verified
   archive for the next two checks.
4. Run the [paired Petstore benchmark](rust-benchmark.md) with the archive.
   Check the [import policy](rust-benchmark.md#which-imports-qualify),
   including the pinned exception for the unused `sqlManualMigration`
   extension. Require `eligible: true` for HTTP, SQL and combined builds
   before comparing timings. Inspect any output or diagnostic differences.
5. Run the [Petstore upgrade and rollback](rust-upgrade.md) with that
   archive's executable and the matching checkout. Require the application
   tests and all [107 formatted files with 27 reviewed changes](rust-upgrade.md#reviewed-files),
   including the custom initializer. Rollback must restore every original
   file byte for byte before formatting.
6. Check the catalog's default branch, `main`. Require passing trusted
   validation, an active registration workflow and enabled issue intake
   for registration requests. Record the catalog commit and validation run.

**Stop** on missing evidence, an ineligible benchmark case, an unexpected
difference or a failing test. Historical results, Scala-only runs and
native smoke tests cannot clear these checks.

## Tag and publish

Keep `SMITHPLATES_RELEASES_ENABLED` disabled and do not create a tag while
any check is outstanding.
After candidate approval, confirm [repository enrollment](rust-distribution.md#enroll-the-repository)
and authorize the [protected tag](rust-distribution.md#start-a-build)
separately. Use the original **tag run** for both
[environment approvals](rust-distribution.md#approve-publication-and-registration):
verify the package before approving draft creation and publication. Check
the immutable release against the `publish` job summary and verify all 11
public assets before requesting catalog review. If a draft remains or any
check fails, [stop and investigate](rust-distribution.md#recover-from-a-failure)
without rerunning the workflow. Never move a release tag.

## Maven Central

The [v0.12.1 release guide](https://github.com/Jacoby6000/Smithplates/blob/v0.12.1/docs/contributing/release.md)
describes the retired Scala plugin process. Reserve `vX.Y.Z` for that line.
