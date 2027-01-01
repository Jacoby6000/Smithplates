//! Aggregate constructors for language strategies.
use crate::neutral::{NeutralType, System};
use serde_json::Value;
pub use smithplates_codegen_core::strategy::{
    LANGUAGES, Strategy as CoreStrategy, base_config, fresh_avoiding, variant,
};
use smithplates_jpa_java::Generator as Java;
use smithplates_sql_core::Backend;
use smithplates_sql_python::Generator as Python;
use std::{
    ops::{Deref, DerefMut},
    path::Path,
};

/// A core strategy with the aggregate's settings and Python HTTP constructors.
#[derive(Debug, serde::Deserialize)]
#[serde(transparent)]
pub struct Strategy(CoreStrategy);

impl Strategy {
    pub fn new(language: &str) -> Result<Self, String> {
        CoreStrategy::new(language).map(Self)
    }

    pub fn from_json(config: &str) -> Result<Self, String> {
        CoreStrategy::from_json(config).map(Self)
    }

    pub fn python_http(model: &Value) -> Result<Self, String> {
        smithplates_http_python::python_strategy(model).map(Self)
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
        .map(Self)
    }

    // Deref handles method calls, but callers can also pass Strategy::member
    // and the other original methods as function pointers.
    pub fn class(&self, input: &str) -> String {
        self.0.class(input)
    }

    pub fn base_class(&self, input: &str) -> String {
        self.0.base_class(input)
    }

    pub fn member(&self, input: &str) -> String {
        self.0.member(input)
    }

    pub fn function(&self, input: &str) -> String {
        self.0.function(input)
    }

    pub fn constant(&self, input: &str) -> String {
        self.0.constant(input)
    }

    pub fn file(&self, input: &str) -> String {
        self.0.file(input)
    }

    pub fn base_file(&self, input: &str) -> String {
        self.0.base_file(input)
    }

    pub fn separator(&self) -> &str {
        self.0.separator()
    }

    pub fn package(&self, ns: &str) -> String {
        self.0.package(ns)
    }

    pub fn render_type(&self, model: &Value, id: &str, optional: bool) -> String {
        self.0.render_type(model, id, optional)
    }

    pub fn render_neutral<M, S, O>(
        &self,
        system: &System<M, S, O>,
        ty: &NeutralType,
    ) -> Result<String, String> {
        self.0.render_neutral(system, ty)
    }
}

impl Deref for Strategy {
    type Target = CoreStrategy;

    fn deref(&self) -> &CoreStrategy {
        &self.0
    }
}

impl DerefMut for Strategy {
    fn deref_mut(&mut self) -> &mut CoreStrategy {
        &mut self.0
    }
}

impl From<Strategy> for CoreStrategy {
    fn from(value: Strategy) -> Self {
        value.0
    }
}

impl From<CoreStrategy> for Strategy {
    fn from(value: CoreStrategy) -> Self {
        Self(value)
    }
}
