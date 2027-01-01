//! Aggregate constructors for language strategies.
use crate::neutral::{NeutralType, System};
use serde_json::Value;
pub use smithplates_codegen_core::strategy::{
    LANGUAGES, Strategy as CoreStrategy, base_config, fresh_avoiding, variant,
};
use smithplates_jpa_java::Generator as Java;
use smithplates_sql_core::Backend;
use smithplates_sql_python::Generator as Python;
use std::path::Path;

/// A core strategy with the aggregate's settings and Python HTTP constructors.
#[derive(Debug, serde::Deserialize)]
#[serde(from = "CoreStrategy")]
pub struct Strategy {
    pub comment_prefix: String,
    core: CoreStrategy,
}

impl Strategy {
    pub fn new(language: &str) -> Result<Self, String> {
        CoreStrategy::new(language).map(Self::from)
    }

    pub fn from_json(config: &str) -> Result<Self, String> {
        CoreStrategy::from_json(config).map(Self::from)
    }

    pub fn python_http(model: &Value) -> Result<Self, String> {
        smithplates_http_python::python_strategy(model).map(Self::from)
    }

    /// Resolve one language block against the project root.
    pub fn configured(language: &str, settings: &Value, root: &Path) -> Result<Self, String> {
        let bundled = match language {
            Python::LANGUAGE => Python::uses_bundled_strategy(settings),
            Java::LANGUAGE => Java::uses_bundled_strategy(settings),
            _ => matches!(language, "rust" | "typescript"),
        };
        CoreStrategy::configured(
            language,
            bundled,
            settings["enableExternalTemplates"] == true,
            &[
                &settings["http"]["server"],
                &settings["http"]["client"],
                &settings["sql"],
            ],
            root,
        )
        .map(Self::from)
    }

    pub fn class(&self, input: &str) -> String {
        self.core.class(input)
    }

    pub fn base_class(&self, input: &str) -> String {
        self.core.base_class(input)
    }

    pub fn member(&self, input: &str) -> String {
        self.core.member(input)
    }

    pub fn function(&self, input: &str) -> String {
        self.core.function(input)
    }

    pub fn constant(&self, input: &str) -> String {
        self.core.constant(input)
    }

    pub fn file(&self, input: &str) -> String {
        self.core.file(input)
    }

    pub fn base_file(&self, input: &str) -> String {
        self.core.base_file(input)
    }

    pub fn separator(&self) -> &str {
        self.core.separator()
    }

    pub fn package(&self, ns: &str) -> String {
        self.core.package(ns)
    }

    pub fn render_type(&self, model: &Value, id: &str, optional: bool) -> String {
        self.core.render_type(model, id, optional)
    }

    pub fn render_neutral<M, S, O>(
        &self,
        system: &System<M, S, O>,
        ty: &NeutralType,
    ) -> Result<String, String> {
        self.core.render_neutral(system, ty)
    }
}

impl From<Strategy> for CoreStrategy {
    fn from(mut value: Strategy) -> Self {
        value.core.comment_prefix = value.comment_prefix;
        value.core
    }
}

impl From<CoreStrategy> for Strategy {
    fn from(mut core: CoreStrategy) -> Self {
        // Callers can move or edit the public field. Keep only one copy.
        Self {
            comment_prefix: std::mem::take(&mut core.comment_prefix),
            core,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversions_preserve_prefix_edits_and_projection_names() {
        let mut core = CoreStrategy::new("python").unwrap();
        core.rename_class("Item", "Renamed".into());
        let mut strategy = Strategy::from(core);
        strategy.comment_prefix = "custom".into();
        let core: CoreStrategy = strategy.into();
        assert_eq!(core.comment_prefix, "custom");
        assert_eq!(core.class("Item"), "Renamed");
    }
}
