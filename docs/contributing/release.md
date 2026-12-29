# Review a Rust release candidate

Record the reviewed commit SHA, version, target, workflow URLs and archive
hashes with the reports below. A green
[generator workflow](../../.github/workflows/rust-generator.yml) does not
run the paired Petstore benchmark or the upgrade and rollback drill.

## Before tagging

1. Check both crate versions, the [support matrix](../usage/support.md),
   [release notes](../../CHANGELOG.md) and [migration steps](../usage/rust-migration.md).
   Identify changes to generated APIs, storage and templates.
2. Run `./validate` from the root. Review the [full fixture comparison and
   execution logs](rust-parity.md) and [both Java Smithy matrices](rust-java.md).
   Account for every target, rejection and output difference. A focused
   run cannot establish full coverage.
3. [Build and verify the distribution](rust-distribution.md) on the reviewed
   branch. Check the installed CLI against the fixtures. Keep the verified
   archive for the next two checks.
4. Compare [generation time, memory and installed size](rust-benchmark.md)
   on equivalent inputs. Review the manifests before the timings.
5. Run the [Petstore upgrade and rollback](rust-upgrade.md) with that
   archive's executable and the matching checkout. Require application
   tests, the reviewed override and raw rollback equality.

**Stop** on a missing check, unexpected difference or failing test. The
paired benchmark requires the original trait bytes; the upgrade drill
allows only one changed initializer. Neither script accepts all current
changes. Resolve the comparison gaps before tagging. Historical results,
Scala-only runs and native smoke tests cannot clear these checks.

## Tag and publish

After approval, a release maintainer follows the
[protected tag and artifact checks](rust-distribution.md#start-a-build).
Verify the **tag run**, not a branch build. The read-only
[distribution workflow](../../.github/workflows/rust-distribution.yml)
uploads an Actions artifact. Manually attach only the CLI and source
archives and their checksum files to the GitHub release. Verify the public
downloads against the same run. Stop on a mismatch. Never move a release tag.

## Maven Central

The [v0.12.1 release guide](https://github.com/Jacoby6000/Smithplates/blob/v0.12.1/docs/contributing/release.md)
describes the retired Scala plugin process. Reserve `vX.Y.Z` for that line.
