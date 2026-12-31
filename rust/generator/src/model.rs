//! Model preparation with both feature-specific trait checks.
use serde_json::Value;
use smithplates_codegen_core::model::prepare_with;
pub use smithplates_codegen_core::model::{Service, select, selector, tags};
pub use smithplates_http_core::model::{HTTP, services};
pub use smithplates_sql_core::model::SQL;
use std::borrow::Cow;

pub fn reachable(model: &Value, services: &[Service], sql: bool) -> Result<Vec<String>, String> {
    if sql {
        smithplates_sql_core::model::reachable(model, services)
    } else {
        smithplates_http_core::model::reachable(model, services)
    }
}

pub fn normalize(input: &Value) -> Result<Value, String> {
    prepare(Cow::Borrowed(input)).map(Cow::into_owned)
}

pub(crate) fn prepare(input: Cow<'_, Value>) -> Result<Cow<'_, Value>, String> {
    prepare_with(input, |id, shape, key, value| {
        smithplates_sql_core::model::validate(id, shape, key, value)?;
        smithplates_http_core::traits::validate_trait(key, value)
    })
}
