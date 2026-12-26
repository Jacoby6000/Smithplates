# Embed the generator in Rust

The `smithplates` library consumes a projected Smithy 2.0 AST and returns a
sorted map of relative paths to bytes. The host owns assembly, projection,
warnings and publication. No JVM, subprocess or intermediate model file is
required.

From the `rust/` directory, run the [in-memory example](../../rust/generator/examples/embed.rs):

```sh
cargo run --locked -p smithplates --example embed
```

For a host beside a source checkout, add these dependencies:

```toml
[dependencies]
smithplates = { path = "../Smithplates/rust/generator" }
smithplates-traits = { path = "../Smithplates/rust/traits" }
serde_json = { version = "1", features = ["preserve_order", "arbitrary_precision"] }
```

1. Add every `(filename, source)` pair from `smithplates_traits::MODELS` to
   the host's Smithy assembler before loading application sources.
2. Pass the contents of `plugins.smithplates` and the project's absolute
   resource directory to `smithplates::Generator::new`. The generator checks
   settings and retains a private copy. Use a separate instance for each
   configuration.
3. Pass the assembled projection as a `serde_json::Value` to `generate`.
   Keep member order, effective traits, absolute shape IDs and JSON numbers
   intact. Avoid converting decimals through `f64`.
4. Publish `Generation::artifacts` relative to the host's output directory.
   Each value is a byte buffer; static files can contain arbitrary bytes.
   Forward `Generation::warnings` to the host's diagnostic reporter.

`generate_into` accepts the same projection and a closure that receives the
whole generation. Return a manifest on success or a displayable error to
reject it. The closure runs only after all renderers succeed. The host must
roll back any partial writes it makes. `Diagnostic::stage` distinguishes
settings, model, generation and output failures. A failed invocation leaves
the generator reusable.

Use the [stdin command](rust-run.md) for Java Smithy. It calls the same API
and publishes files on behalf of the caller.
