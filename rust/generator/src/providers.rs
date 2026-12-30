//! Compose bundled targets with results from separately installed providers.
//! The host owns executable selection, verification and execution approval.

use crate::{Generation, Generator, deck};
use serde_json::Value;
use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
use unicode_normalization::UnicodeNormalization;

/// Paths relative to one provider's isolated output directory and their contents.
pub type Files = Vec<(String, Vec<u8>)>;

/// A provider request from the unwrapped `plugins.smithplates` object.
#[derive(Debug)]
pub struct Request<'a> {
    pub id: &'a str,
    pub output: &'a str,
    pub settings: &'a Value,
}

/// A validated set of targets. An empty language selection is valid only
/// when the caller supplies at least one provider.
pub struct Composition<'a> {
    bundled: Option<Generator>,
    requests: Vec<Request<'a>>,
}

fn portable(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_lowercase();
    !name.is_empty()
        && !name.ends_with(['.', ' '])
        && !name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        && !name.chars().any(char::is_control)
        && !matches!(stem.as_str(), "con" | "prn" | "aux" | "nul")
        && !stem
            .strip_suffix(['1', '2', '3', '4', '5', '6', '7', '8', '9', '¹', '²', '³'])
            .is_some_and(|s| matches!(s, "com" | "lpt"))
}

// Compare names as on a normalization-insensitive filesystem. Keep the
// original UTF-8 spelling in the artifact map.
fn name_key(name: &str) -> String {
    name.trim_end_matches(['.', ' '])
        .to_lowercase()
        .nfc()
        .collect()
}

fn requests(value: &Value) -> Result<Vec<Request<'_>>, String> {
    let entries = value
        .as_object()
        .filter(|map| !map.is_empty())
        .ok_or("providers must be a nonempty object keyed by plugin ID")?;
    let mut outputs = BTreeSet::new();
    let mut ids = BTreeSet::new();
    let mut result = Vec::new();
    for (id, entry) in entries {
        if !id.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
            || !id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
            || !portable(id)
            || id.eq_ignore_ascii_case("smithplates")
            || !ids.insert(id.to_ascii_lowercase())
        {
            return Err(format!(
                "invalid, duplicate or recursive provider ID {id:?}"
            ));
        }
        let output = entry["output"]
            .as_str()
            .filter(|name| portable(name))
            .ok_or_else(|| format!("providers.{id}.output must be a portable directory name"))?;
        if !outputs.insert(name_key(output)) {
            return Err(format!("duplicate provider output {output:?}"));
        }
        if !entry["settings"].is_object() || entry.as_object().is_none_or(|e| e.len() != 2) {
            return Err(format!(
                "providers.{id} requires only output and a settings object"
            ));
        }
        result.push(Request {
            id,
            output,
            settings: &entry["settings"],
        });
    }
    Ok(result)
}

// Custom language names predate the provider map. Feature keys in a
// language block are case-insensitive; provider IDs are case-sensitive.
fn is_language(entries: &Value) -> bool {
    entries.as_object().is_some_and(|entries| {
        entries.iter().any(|(name, block)| {
            (name.eq_ignore_ascii_case("http") || name.eq_ignore_ascii_case("sql"))
                && block.is_object()
                && block.get("output").is_none()
                && block.get("settings").is_none()
        })
    })
}

fn check_spelling(generation: &Generation) -> Result<(), String> {
    let mut names = BTreeMap::new();
    for path in generation.artifacts.keys() {
        for component in path.ancestors() {
            let Some(parent) = component.parent() else {
                break;
            };
            let name = component
                .file_name()
                .and_then(|n| n.to_str())
                .ok_or("invalid output component")?;
            let key = (parent, name_key(name));
            if let Some(previous) = names.insert(key, name) {
                if previous != name {
                    return Err(format!(
                        "provider path collision: {} and {previous:?}",
                        component.display()
                    ));
                }
                // The same spelling means we already checked this whole prefix.
                break;
            }
        }
    }
    Ok(())
}

impl<'a> Composition<'a> {
    /// Validate the full selection before requesting any additional files.
    pub fn new(settings: &'a Value, root: &Path) -> Result<Self, String> {
        let generator =
            |languages: &Value| Generator::new(languages, root).map_err(|e| e.to_string());
        let Some(entries) = settings.get("providers").filter(|v| !is_language(v)) else {
            return Ok(Self {
                bundled: Some(generator(settings)?),
                requests: Vec::new(),
            });
        };
        let requests = requests(entries)?;
        let languages: serde_json::Map<_, _> = settings
            .as_object()
            .unwrap()
            .iter()
            .filter(|(key, _)| key.as_str() != "providers")
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();
        let bundled = (!languages.is_empty())
            .then(|| generator(&Value::Object(languages)))
            .transpose()?;
        Ok(Self { bundled, requests })
    }

    /// Existing template inspection and migration settings apply to bundled targets.
    pub fn bundled(&self) -> Option<&Generator> {
        self.bundled.as_ref()
    }

    /// Return a single checked tree. Provider file names use `/` as a separator.
    /// The caller supplies each provider's files for this same projection.
    pub fn generate(
        &self,
        model: &Value,
        resolve: impl FnMut(&Request<'_>) -> Result<Files, String>,
    ) -> Result<Generation, String> {
        self.plan(Cow::Borrowed(model), resolve)
    }

    /// Like [`Self::generate`], consuming the projection to normalize it in place.
    pub fn generate_owned(
        &self,
        model: Value,
        resolve: impl FnMut(&Request<'_>) -> Result<Files, String>,
    ) -> Result<Generation, String> {
        self.plan(Cow::Owned(model), resolve)
    }

    fn plan(
        &self,
        model: Cow<'_, Value>,
        resolve: impl FnMut(&Request<'_>) -> Result<Files, String>,
    ) -> Result<Generation, String> {
        if let Some(generator) = &self.bundled {
            return generator
                .plan(model, None, |tree| self.merge(tree, resolve))
                .map_err(|e| e.to_string());
        }
        drop(crate::model::prepare(model).map_err(|e| format!("model: {e}"))?);
        let mut generation = Generation::default();
        self.merge(&mut generation, resolve)?;
        Ok(generation)
    }

    fn merge(
        &self,
        generation: &mut Generation,
        mut resolve: impl FnMut(&Request<'_>) -> Result<Files, String>,
    ) -> Result<(), String> {
        if self.requests.is_empty() {
            return Ok(());
        }
        for request in &self.requests {
            let files = resolve(request).map_err(|e| format!("provider {}: {e}", request.id))?;
            if files.is_empty() {
                return Err(format!("provider {} returned no files", request.id));
            }
            for (name, bytes) in files {
                deck::relative(&name)?;
                if !name.split('/').all(portable) {
                    return Err(format!(
                        "provider {}: nonportable file {name:?}",
                        request.id
                    ));
                }
                generation.insert(&format!("{}/{name}", request.output), bytes)?;
            }
        }
        check_spelling(generation)
    }
}
