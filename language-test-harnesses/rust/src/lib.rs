// DESNOTE(jbarber, 2026-12-29): NotFound is 152 bytes on 64-bit targets.
// Boxing it would change the generated client's public error variants.
#[cfg_attr(target_pointer_width = "64", expect(clippy::result_large_err))]
#[path = "../../../templates/rust/tests/http-json-client-api/expected/src/generated/example/mod.rs"]
pub mod generated;
