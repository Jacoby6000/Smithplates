# Embed the generator in Rust

Use the library when your Rust application already assembles Smithy models
and needs generated files **in memory**. Your application supplies the
projection and publishes the result. For a prebuilt tool, use the
[CLI](rust-install.md) instead. To generate a Rust client, see
[Rust HTTP clients and request bindings](rust-http-client.md).

## Check the source workspace

Use `smithplates-0.1.0-src.tar.gz` and its `.sha256` file from the same
[trusted Rust generator run](rust-install.md#verify-and-unpack). This
example uses the two workspace crates by path, not a crates.io installation.
From the extracted Actions ZIP directory:

```sh
sha256sum smithplates-0.1.0-src.tar.gz
sha256sum -c smithplates-0.1.0-src.tar.gz.sha256
```

Match the first digest against the **source archive** in the job log.
Continue only if it matches and the second command reports `OK`.
Use the [pinned toolchain](../../rust/rust-toolchain.toml) and a native
linker. The archive includes the aggregate lockfile and resource mirrors.
The first build needs access to the locked Git and registry dependencies
unless they're already cached. You don't need adjacent provider checkouts.

```sh
tar -xzf smithplates-0.1.0-src.tar.gz
cd smithplates-0.1.0-src
cargo run --locked -p smithplates --example embed
```

From a checkout, run the same Cargo command in `rust/`. For an offline
build with the toolchain and dependencies cached, replace `--locked` with
`--frozen`. The [example](../../rust/generator/examples/embed.rs) prints
paths including `src/generated/example/catalog/client/catalog_client.py`
without writing those files.

## Connect your host

`smithplates::Strategy` keeps the aggregate constructors
`configured(language, settings, root)` and `python_http(model)`. Its
`comment_prefix` is an owned `String`. `smithplates::View::strategy` borrows
that same aggregate type.

If you also use `smithplates-codegen-core` directly, `Strategy` and `View`
are now distinct types in the two crates. Convert an owned strategy with
`let core: smithplates::strategy::CoreStrategy = strategy.into();` before
passing `&core` to a provider. Use `.into()` to convert it back. Construct
each view with the strategy type from the same crate.

Keep the two crates together. For a host beside the extracted workspace,
merge this **`Cargo.toml` fragment** into its dependencies. The host owns
its own lockfile.

```toml
[dependencies]
smithplates = { path = "../smithplates-0.1.0-src/generator" }
smithplates-traits = { path = "../smithplates-0.1.0-src/traits" }
serde_json = { version = "1", features = ["preserve_order", "arbitrary_precision"] }
```

1. Register all five `(filename, IDL)` pairs from `smithplates_traits::MODELS`
   as imports in your Smithy assembler. Don't also import the separate
   HTTP and SQL definitions. Load your sources, validate them and apply
   your projection **before** calling Smithplates.
2. Represent the projected Smithy 2.0 JSON and [language settings](configuration.md)
   as `serde_json::Value`. Preserve absolute shape IDs, effective traits,
   member order and exact numbers. Don't round decimals through `f64`.
3. Pass the unwrapped settings and an absolute project root to
   `Generator::new`. The root resolves external templates and migration
   baselines. Reuse the validated settings across projections.

This **Rust fragment** assumes `settings` and `projection` are values,
`project_root` is a `&Path` and the caller can propagate `smithplates::Diagnostic`:

```rust
let generator = smithplates::Generator::new(&settings, project_root)?;
let generation = generator.generate(&projection)?;
for warning in &generation.warnings {
    eprintln!("{warning}");
}
for (path, bytes) in &generation.artifacts {
    println!("{}: {} bytes", path.display(), bytes.len());
}
```

For one invocation, `smithplates::generate(&projection, &settings, project_root)`
returns the same `Generation`. No JVM, subprocess or model file is needed.
`Generator` calls the [five bundled libraries](rust-run.md#run-one-generator)
in process. Keep the language settings even when combining HTTP and SQL.

If your host can give up the projection, call `generator.generate_owned(projection)`
or `generator.inspect_owned(projection, path)`. Both reuse the JSON tree during
normalization. Use `generate` or `inspect` to keep the original projection.

## Include installed providers

Use [`smithplates::providers::Composition`](../../rust/generator/src/providers.rs)
instead of `Generator` for settings with an explicit
[`providers` map](configuration.md#installed-providers). Call
`Composition::new(&settings, project_root)`, then
`composition.generate(&projection, resolve)`. Your `resolve` callback
receives `&Request` with the requested ID, output name and settings.
Return `Result<Files, String>` for the same projection. `Files` is a
`Vec<(String, Vec<u8>)>` of `/`-separated relative paths and bytes,
**without** the output prefix. The library adds that directory and checks
the combined tree.
The host verifies and approves executables; Smithplates doesn't discover
or launch them. Inspect only bundled jobs via `composition.bundled()`.

## Publish a complete result

`artifacts` is a sorted `BTreeMap<PathBuf, Vec<u8>>` of relative paths.
Keep the raw bytes: static files can be binary. Check warnings and expected
paths before replacing output. Unlike the CLI, the library can return an
empty map for an unmatched selection.

To accept or reject the entire tree, call `generator.generate_into(&projection, sink)`.
The callback receives `Generation` once, after all rendering succeeds.
Return a result such as a manifest, or a displayable error. Your host must
stage writes and roll back partial publication.

`Diagnostic::stage` identifies `settings`, `model`, `generation` or `output`
(callback failure). Report `message` with the stage. A failed call leaves
the generator reusable. For [template inspection](rust-inspect.md),
`generator.inspect(&projection, path)` returns JSON bindings or an error
such as `inspection: no template planned for ...`.
