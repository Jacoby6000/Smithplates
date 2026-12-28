use crate::{model::selector, resources, settings};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Deck {
    default_variant: Option<String>,
    #[serde(default)]
    shared: Vec<Output>,
    #[serde(default)]
    variants: BTreeMap<String, Vec<Output>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Output {
    id: String,
    artifact_kind: String,
    overrides: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
    template: Option<String>,
    binding: Option<Binding>,
    output_path: Option<String>,
    file_path: Option<String>,
    copy_to_path: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Binding {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub filters: Vec<Value>,
    pub group_by: Option<String>,
}

impl Binding {
    pub fn matches(&self, shape: &Value) -> bool {
        let tagged = crate::model::tags(shape).next().is_some();
        self.filters.iter().all(|f| match f.as_str() {
            Some("tagged") => tagged,
            Some("untagged") => !tagged,
            Some("all") => true,
            _ => {
                f["kind"] == shape["type"]
                    || (f["kind"] == "enum" && shape["type"] == "intEnum")
                    || (f["kind"] == "alias"
                        && !matches!(
                            shape["type"].as_str(),
                            Some("structure" | "union" | "enum" | "intEnum")
                        ))
            }
        })
    }
    fn validate(&self, id: &str) -> Result<(), String> {
        match self.kind.as_str() {
            "service" | "once" if self.filters.is_empty() && self.group_by.is_none() => {
                return Ok(());
            }
            "model" | "operation"
                if matches!(
                    self.group_by.as_deref(),
                    None | Some("none" | "all" | "tag")
                ) => {}
            _ => return Err(format!("{id}: invalid binding or grouping")),
        }
        for filter in &self.filters {
            if matches!(filter.as_str(), Some("tagged" | "untagged" | "all")) {
                continue;
            }
            if self.kind == "model"
                && filter.as_object().is_some_and(|m| m.len() == 1)
                && matches!(
                    filter["kind"].as_str(),
                    Some("structure" | "enum" | "union" | "alias")
                )
            {
                continue;
            }
            return Err(format!("{id}: invalid {} filter {filter}", self.kind));
        }
        Ok(())
    }
}

pub enum Source {
    Bundled,
    Template(PathBuf),
    Copy(Vec<u8>),
}

pub struct Artifact {
    pub id: String,
    pub role: String,
    pub variant: String,
    pub binding: Binding,
    pub path: String,
    pub template: String,
    pub source: Source,
    pub test: bool,
    owner: String,
    overrides: Option<String>,
}

pub fn relative(path: &str) -> Result<(), String> {
    if path.contains(['\\', ':', '\0']) || path.split('/').any(|p| matches!(p, "" | "." | "..")) {
        Err(format!("unsafe relative path: {path:?}"))
    } else {
        Ok(())
    }
}

enum Directory {
    Builtin(String),
    External(PathBuf),
}

impl Directory {
    fn locate(value: &str, root: &Path, enabled: bool) -> Result<Self, String> {
        let value = value.trim_end_matches('/');
        if value.trim().is_empty() {
            return Err("expected a nonempty template directory".into());
        }
        if let Some(key) = value.strip_prefix("classpath:") {
            relative(key)?;
            Ok(Self::Builtin(key.to_owned()))
        } else if enabled {
            let path = root.join(value);
            let canonical = path
                .canonicalize()
                .map_err(|e| format!("{}: {e}", path.display()))?;
            if !canonical.is_dir() {
                return Err(format!("expected a template directory: {value}"));
            }
            Ok(Self::External(canonical))
        } else {
            Err(format!("enableExternalTemplates required for {value}"))
        }
    }

    fn file(&self, file: &str) -> Result<Vec<u8>, String> {
        relative(file)?;
        match self {
            Self::Builtin(prefix) => {
                let dir = if file.starts_with("models/") && prefix.ends_with("/models") {
                    prefix.trim_end_matches("/models")
                } else {
                    prefix
                };
                let key = format!("{dir}/{file}");
                resources::asset(&key)
                    .map(<[u8]>::to_vec)
                    .ok_or_else(|| format!("missing resource: {key}"))
            }
            Self::External(root) => {
                let path = root.join(file);
                let canonical = path
                    .canonicalize()
                    .map_err(|e| format!("{}: {e}", path.display()))?;
                if !canonical.starts_with(root) || !canonical.is_file() {
                    return Err(format!("unsafe template file: {file}"));
                }
                fs::read(&canonical).map_err(|e| format!("{}: {e}", canonical.display()))
            }
        }
    }

    fn load(&self) -> Result<Deck, String> {
        let raw = self
            .file("outputs.json")
            .map_err(|e| format!("missing codegen output deck: {e}"))?;
        let deck: Deck = serde_json::from_slice(&raw).map_err(|e| format!("outputs.json: {e}"))?;
        if let Some(key) = &deck.default_variant
            && !deck.variants.contains_key(key)
        {
            return Err(format!("unknown defaultVariant {key}"));
        }
        Ok(deck)
    }

    fn artifact(&self, output: Output, role: &str, variant: &str) -> Result<Artifact, String> {
        let id = output.id;
        if id.trim().is_empty() {
            return Err("empty output id".into());
        }
        let test = match output.artifact_kind.as_str() {
            "test" => true,
            "src" => false,
            _ => return Err(format!("{id}: expected src or test")),
        };
        let (template, path, binding, copy) = match (
            output.kind.as_deref(),
            output.template,
            output.output_path,
            output.binding,
            output.file_path,
            output.copy_to_path,
        ) {
            (None | Some("template"), Some(t), Some(p), Some(b), None, None) => (t, p, b, false),
            (Some("static"), None, None, None, Some(t), Some(p)) => (
                t,
                p,
                Binding {
                    kind: "service".into(),
                    ..Default::default()
                },
                true,
            ),
            _ => return Err(format!("{id}: invalid template or static output fields")),
        };
        relative(&template)?;
        let owner = match binding.kind.as_str() {
            "once" => "runtime",
            "model" => "models",
            _ if template.starts_with("models/") => "models",
            _ => role,
        }
        .to_owned();
        let source = match self {
            Self::Builtin(_) if !copy && template.ends_with(".ssp") => Source::Bundled,
            Self::External(_) if !copy && template.ends_with(".ssp") => {
                return Err(format!(
                    "{id}: migrate {template} from Scala SSP to a typed Askama template"
                ));
            }
            Self::External(dir)
                if !copy
                    && [".txt", ".askama", ".j2"]
                        .iter()
                        .any(|ext| template.ends_with(ext)) =>
            {
                self.file(&template)?;
                Source::Template(dir.clone())
            }
            _ => Source::Copy(self.file(&template)?),
        };
        Ok(Artifact {
            id,
            role: role.into(),
            variant: variant.into(),
            test,
            template,
            path,
            binding,
            source,
            owner,
            overrides: output.overrides,
        })
    }
}

pub fn language_config(root: &Path, dir: &str) -> Result<Value, String> {
    let bytes = Directory::locate(dir, root, true)?.file("base_config.json")?;
    serde_json::from_slice(&bytes).map_err(|e| format!("{dir}/base_config.json: {e}"))
}

impl Deck {
    fn expand(
        mut self,
        dir: &Directory,
        role: &str,
        keys: &[String],
        strict: bool,
    ) -> Result<Vec<Artifact>, String> {
        let common = keys
            .first()
            .map_or("", String::as_str)
            .trim_end_matches(".sync");
        let mut result = self
            .shared
            .into_iter()
            .map(|o| dir.artifact(o, role, common))
            .collect::<Result<Vec<_>, _>>()?;
        let require_variant = strict && !self.variants.is_empty();
        for key in keys {
            if let Some(outputs) = self.variants.remove(key) {
                for output in outputs {
                    result.push(dir.artifact(output, role, key)?);
                }
            } else if require_variant {
                return Err(format!("unknown deck variant '{key}'"));
            }
        }
        Ok(result)
    }
}

fn resolve(
    mut outputs: Vec<Artifact>,
    entry: &Value,
    namespace_packages: bool,
) -> Result<Vec<Artifact>, String> {
    let mut ids = BTreeMap::new();
    let mut overridden = BTreeSet::new();
    for (index, a) in outputs.iter().enumerate() {
        if ids.insert(a.id.clone(), index).is_some() {
            return Err(format!("duplicate output id: {}", a.id));
        }
        if let Some(parent) = &a.overrides
            && !overridden.insert(parent.clone())
        {
            return Err(format!("multiple overrides of {parent}"));
        }
    }
    let targets = selector(entry, "targets");
    let mut keep = BTreeSet::new();
    for a in &outputs {
        let mut current = a;
        let mut seen = BTreeSet::new();
        while let Some(parent) = &current.overrides {
            if !seen.insert(parent) {
                return Err(format!("cyclic output override: {parent}"));
            }
            current = &outputs[*ids
                .get(parent)
                .ok_or_else(|| format!("{}: unknown output override {parent}", a.id))?];
        }
        if overridden.contains(&a.id) {
            continue;
        }
        if a.overrides.is_some()
            && current.id == "java.sql.entity"
            && matches!(current.source, Source::Bundled)
        {
            return Err(format!(
                "{}: overriding java.sql.entity is unsupported; entity jobs require a table context",
                a.id
            ));
        }
        a.binding.validate(&a.id)?;
        if (targets.is_empty() || targets.contains(current.owner.as_str()))
            && !(namespace_packages && current.id == "python.http.models.init")
        {
            keep.insert(a.id.clone());
        }
    }
    outputs.retain(|a| keep.contains(&a.id));
    Ok(outputs)
}

/// Auth capability checks cover all enabled variants, even when the selector
/// omits the output that replaces a bundled implementation.
pub fn has_overrides(
    settings: &Value,
    side: &Value,
    framework: &str,
    root: &Path,
) -> Result<bool, String> {
    let Some(dir) = side["additionalTemplatesDirectory"].as_str() else {
        return Ok(false);
    };
    let deck = Directory::locate(dir, root, settings["enableExternalTemplates"] == true)?.load()?;
    let overrides = |key: &str| {
        deck.variants
            .get(key)
            .into_iter()
            .flatten()
            .any(|o| o.overrides.is_some())
    };
    Ok(deck.shared.iter().any(|o| o.overrides.is_some())
        || (side["mode"] != "sync" && overrides(framework))
        || (matches!(side["mode"].as_str(), Some("sync" | "both"))
            && overrides(&format!("{framework}.sync"))))
}

pub fn compose(
    language: &str,
    settings: &Value,
    entry: &Value,
    role: &str,
    root: &Path,
    emit_models: bool,
) -> Result<Vec<Artifact>, String> {
    let sql = role == "sql";
    let target = if sql {
        &settings["sql"]
    } else {
        &settings["http"][role]
    };
    let external = settings["enableExternalTemplates"] == true;
    let feature = if sql {
        "db".into()
    } else {
        format!("http/{role}")
    };
    let default = format!("classpath:{language}/src/{feature}");
    let dir = Directory::locate(
        target["templateDirectory"].as_str().unwrap_or(&default),
        root,
        external,
    )?;
    let deck = dir.load()?;
    let mut keys = vec![];
    if sql {
        keys.extend(
            ["sqlite", "postgres"]
                .into_iter()
                .filter(|k| target[*k]["enable"] == true)
                .map(str::to_owned),
        );
    } else if let Some(key) = target[if role == "client" {
        "httpLibrary"
    } else {
        "webFramework"
    }]
    .as_str()
    .or(deck.default_variant.as_deref())
    .or_else(|| (deck.variants.len() == 1).then(|| deck.variants.keys().next().unwrap().as_str()))
    {
        if target["mode"] != "sync" {
            keys.push(key.to_owned())
        }
        if target["mode"] == "both" || target["mode"] == "sync" {
            keys.push(format!("{key}.sync"))
        }
    } else if !deck.variants.is_empty() {
        return Err(format!("ambiguous {role} deck variant"));
    }
    let mut outputs = deck.expand(&dir, role, &keys, true)?;
    if sql && target["migrationEngine"]["enabled"] == true {
        let engine = Directory::Builtin(format!("{language}/src/db/migrations"));
        outputs.extend(engine.load()?.expand(&engine, role, &keys, true)?);
    }
    if emit_models && !sql && matches!(dir, Directory::Builtin(_)) {
        let models = Directory::Builtin(format!("{language}/src/http/models"));
        outputs.extend(models.load()?.expand(&models, "models", &keys, false)?);
    }
    if let Some(path) = target["additionalTemplatesDirectory"].as_str() {
        let extra = Directory::locate(path, root, external)?;
        outputs.extend(extra.load()?.expand(&extra, role, &keys, false)?);
    }
    if settings::instrumented(settings, role) {
        let telemetry = Directory::Builtin("python/src/telemetry".into());
        let signals = match role {
            "server" => vec!["http".into(), "server".into()],
            "client" => vec!["http".into()],
            _ => vec!["sql".into()],
        };
        outputs.extend(telemetry.load()?.expand(&telemetry, role, &signals, true)?);
    }
    resolve(
        outputs,
        entry,
        settings["http"]["namespacePackages"] == true,
    )
}
