# Release

Follow [Build and release the Rust distribution](rust-distribution.md) for
version checks, protected `rust-vX.Y.Z` tags, archive verification and manual
publication. The [distribution workflow](../../.github/workflows/rust-distribution.yml)
uploads a GitHub Actions artifact. Maintainers publish the verified CLI,
source archive and both checksum files on GitHub Releases.

Before tagging:

1. Confirm the [support matrix](../usage/support.md) and [release notes](../../CHANGELOG.md).
2. Review [fixture differences](rust-parity.md) and [Java assembly results](rust-java.md).
   Stop on unexpected differences, missing targets or failing runtime tests.
3. Compare [time, memory and installed size](rust-benchmark.md) with the pinned baseline.
4. Run the [Petstore upgrade and rollback](rust-upgrade.md) with the unpacked
   executable from the matching revision. Check the [consumer migration guide](../usage/rust-migration.md).

## Maven Central

See the [v0.12.1 release guide](https://github.com/Jacoby6000/Smithplates/blob/v0.12.1/docs/contributing/release.md)
for the previous plugin's publishing process.
