use serde_json::Value;
use std::{
    borrow::Cow,
    collections::BTreeMap,
    path::{Path, PathBuf},
};

mod ddl;
mod external;
pub(crate) use external::record::expose;
mod fastapi;
mod http_validate;
mod httpx;
mod jpa;
pub mod openapi;
mod planner;
mod py_bindings;
mod py_models;
mod reqwest;
pub mod sql_ir;
mod sql_models;
mod sql_repo;
mod sql_support;
mod ts_client;
mod ts_models;

mod deck;
pub mod model;
pub mod neutral;
pub mod providers;
pub mod settings;
pub mod strategy;
mod resources {
    include!(concat!(env!("OUT_DIR"), "/assets.rs"));
}
pub use strategy::Strategy;

/// Generation is side-effect free. Hosts publish the complete set after success.
#[derive(Default, Debug, PartialEq, Eq)]
pub struct Generation {
    pub artifacts: BTreeMap<PathBuf, Vec<u8>>,
    pub warnings: Vec<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub stage: &'static str,
    pub message: String,
}

impl std::fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.stage, self.message)
    }
}
impl std::error::Error for Diagnostic {}

/// Generate from a projected Smithy 2.0 JSON AST and unwrapped language settings.
/// `root` resolves the template directories explicitly enabled by the caller.
pub fn generate(model: &Value, settings: &Value, root: &Path) -> Result<Generation, Diagnostic> {
    Generator::new(settings, root)?.generate(model)
}

/// A validated configuration. No global registrations or environment lookups.
pub struct Generator {
    settings: Value,
    root: PathBuf,
}

impl Generator {
    pub fn new(settings: &Value, root: impl Into<PathBuf>) -> Result<Self, Diagnostic> {
        let settings = settings::normalize(settings).map_err(|message| Diagnostic {
            stage: "settings",
            message,
        })?;
        Ok(Self {
            settings,
            root: root.into(),
        })
    }

    pub fn generate(&self, projection: &Value) -> Result<Generation, Diagnostic> {
        self.plan(Cow::Borrowed(projection), None, |_| Ok(()))
    }

    /// Like [`Self::generate`], consuming the projection to normalize it in place.
    pub fn generate_owned(&self, projection: Value) -> Result<Generation, Diagnostic> {
        self.plan(Cow::Owned(projection), None, |_| Ok(()))
    }

    /// An incremental migration can intentionally produce no artifacts.
    pub fn migration_diff_enabled(&self) -> bool {
        self.settings["python"]["sql"]["migrationDiff"].is_object()
    }

    /// Show the checked template bindings for a planned relative output path.
    /// The source may still contain errors. No template is evaluated.
    pub fn inspect(&self, projection: &Value, path: &str) -> Result<Value, Diagnostic> {
        self.contexts(Cow::Borrowed(projection), path)
    }

    /// Like [`Self::inspect`], consuming the projection to normalize it in place.
    pub fn inspect_owned(&self, projection: Value, path: &str) -> Result<Value, Diagnostic> {
        self.contexts(Cow::Owned(projection), path)
    }

    fn contexts(&self, projection: Cow<'_, Value>, path: &str) -> Result<Value, Diagnostic> {
        let mut contexts = vec![];
        self.plan(projection, Some((path, &mut contexts)), |_| Ok(()))?;
        if contexts.is_empty() {
            return Err(Diagnostic {
                stage: "inspection",
                message: format!("no template planned for {path:?}"),
            });
        }
        Ok(Value::Array(contexts))
    }

    fn plan(
        &self,
        projection: Cow<'_, Value>,
        inspect: planner::Inspection<'_>,
        include: impl FnOnce(&mut Generation) -> Result<(), String>,
    ) -> Result<Generation, Diagnostic> {
        let model = model::prepare(projection).map_err(|message| Diagnostic {
            stage: "model",
            message,
        })?;
        planner::generate(&model, &self.settings, &self.root, inspect, include).map_err(|message| {
            Diagnostic {
                stage: "generation",
                message,
            }
        })
    }

    /// Submit the complete tree to the host in one call. The sink owns atomic
    /// publication and can reject a destination without returning a manifest.
    pub fn generate_into<T, E: std::fmt::Display>(
        &self,
        projection: &Value,
        sink: impl FnOnce(Generation) -> Result<T, E>,
    ) -> Result<T, Diagnostic> {
        sink(self.generate(projection)?).map_err(|error| Diagnostic {
            stage: "output",
            message: error.to_string(),
        })
    }
}

/// One planned render. All IDs are absolute Smithy shape IDs.
#[derive(Clone, Copy)]
pub struct View<'a> {
    pub model: &'a Value,
    pub language: &'a str,
    pub settings: &'a Value,
    pub output: &'a Value,
    pub service: &'a str,
    pub operations: &'a [String],
    pub models: &'a [String],
    pub subject: Option<&'a str>,
    pub tag: Option<&'a str>,
    pub role: &'a str,
    pub variant: &'a str,
    pub template: &'a str,
    pub id: &'a str,
    pub package: &'a str,
    pub strategy: &'a Strategy,
    pub root: &'a Path,
}

impl View<'_> {
    pub fn shape(&self, id: &str) -> &Value {
        &self.model["shapes"][id]
    }
}

pub fn name(id: &str) -> &str {
    id.rsplit_once('#').map_or(id, |(_, name)| name)
}

pub fn namespace(id: &str) -> &str {
    id.split_once('#').map_or("", |(namespace, _)| namespace)
}
