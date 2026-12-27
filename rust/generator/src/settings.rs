//! Decode the unwrapped `plugins.smithplates` object before model or resource lookup.

use serde_json::{Value, json};
use std::path::Path;

mod outputs;
#[cfg(test)]
mod tests;

const DIALECTS: [&str; 2] = ["sqlite", "postgres"];

/// Java was previously a custom language. Filesystem replacement decks
/// retain their own base configuration and namespace defaults.
pub(crate) fn java_entities(settings: &Value) -> bool {
    settings["sql"].is_object()
        && settings["sql"]["templateDirectory"]
            .as_str()
            .is_none_or(|dir| dir.starts_with("classpath:"))
}

/// Keep explicit package overrides at their original scope for the planner.
pub fn normalize(settings: &Value) -> Result<Value, String> {
    let mut normalized = settings.clone();
    let languages = normalized
        .as_object_mut()
        .ok_or("smithplates plugin settings must be a JSON object")?;
    if languages.is_empty() {
        return Err(
            "smithplates plugin requires at least one language with `sql` or `http`".into(),
        );
    }

    let mut errors = Vec::new();
    for (id, config) in languages.iter_mut() {
        if id == "openTelemetry" {
            errors.push("smithplates.openTelemetry must be under smithplates.python".into());
            continue;
        }
        Language {
            id,
            external: config["enableExternalTemplates"].as_bool().unwrap_or(false),
            defaults: Telemetry::defaults(config),
            errors: &mut errors,
        }
        .normalize(config);
    }

    let upgrades = languages
        .get("python")
        .and_then(|config| config["sql"]["migrationDiff"]["outputDirectory"].as_str())
        .map(Path::new);
    for dialect in DIALECTS {
        let locations: Vec<_> = languages
            .iter()
            .filter_map(|(id, config)| {
                let db = &config["sql"][dialect];
                let path = db["migrationLocation"].as_str()?;
                (db["enable"] == true).then_some((id, path))
            })
            .collect();
        if let Some(upgrades) = upgrades {
            for (language, dir) in &locations {
                let snapshot = Path::new(dir.trim_end_matches('\\'));
                if upgrades.starts_with(snapshot) || snapshot.starts_with(upgrades) {
                    errors.push(format!(
                        "smithplates.python.sql.migrationDiff.outputDirectory must be separate from {language}.sql.{dialect}.migrationLocation"
                    ));
                }
            }
        }
        if locations.windows(2).any(|pair| pair[0].1 != pair[1].1) {
            let details = locations
                .iter()
                .map(|(id, path)| format!("{id}={path}"))
                .collect::<Vec<_>>()
                .join(", ");
            errors.push(format!(
                "smithplates language SQL blocks configure conflicting {dialect} migrationLocation values: {details}"
            ));
        }
    }
    if errors.is_empty() {
        Ok(normalized)
    } else {
        Err(errors.join("\n"))
    }
}

/// `settings` is one language block. Missing targets never need helpers.
pub fn instrumented(settings: &Value, role: &str) -> bool {
    let target = match role {
        "sql" => &settings["sql"],
        "server" | "client" => &settings["http"][role],
        _ => return false,
    };
    target.is_object() && Telemetry::defaults(settings).overridden(target).active()
}

#[derive(Clone, Copy)]
struct Telemetry {
    enabled: bool,
    traces: bool,
    metrics: bool,
}

impl Telemetry {
    fn defaults(settings: &Value) -> Self {
        Self {
            enabled: false,
            traces: true,
            metrics: true,
        }
        .overridden(settings)
    }

    fn overridden(self, target: &Value) -> Self {
        let flags = &target["openTelemetry"];
        Self {
            enabled: flags["enabled"].as_bool().unwrap_or(self.enabled),
            traces: flags["traces"].as_bool().unwrap_or(self.traces),
            metrics: flags["metrics"].as_bool().unwrap_or(self.metrics),
        }
    }

    fn active(self) -> bool {
        self.enabled && (self.traces || self.metrics)
    }

    // Apply the switch only after each signal has inherited its own default.
    fn effective(self) -> Value {
        json!({
            "enabled": self.active(),
            "traces": self.enabled && self.traces,
            "metrics": self.enabled && self.metrics,
        })
    }
}

struct Language<'a> {
    id: &'a str,
    external: bool,
    defaults: Telemetry,
    errors: &'a mut Vec<String>,
}

#[derive(Clone, Copy)]
enum Field {
    Text,
    Flag,
    Block,
    Array,
    Selector,
    NamespacePackages,
    OpenTelemetry,
}
use Field::*;

enum ClientMode {
    Async,
    Sync,
    Both,
}

impl ClientMode {
    fn parse(mode: &str) -> Result<Self, String> {
        match mode {
            "async" => Ok(Self::Async),
            "sync" => Ok(Self::Sync),
            "both" => Ok(Self::Both),
            _ => Err(format!(
                "unsupported HTTP client mode '{mode}' (expected 'async', 'sync', or 'both')"
            )),
        }
    }
}

impl Language<'_> {
    fn normalize(&mut self, config: &mut Value) {
        let path = format!("smithplates.{}", self.id);
        let Some(fields) = config.as_object_mut() else {
            self.errors.push(format!("{path} must be an object"));
            return;
        };
        // The language dispatcher matches feature names case-insensitively.
        for key in fields.keys().cloned().collect::<Vec<_>>() {
            let name = key.to_ascii_lowercase();
            match name.as_str() {
                "sql" | "http" if name != key => {
                    if fields.contains_key(&name) {
                        self.errors.push(format!("{path} contains duplicate `{name}` entries"));
                    } else {
                        let value = fields.remove(&key).unwrap();
                        fields.insert(name, value);
                    }
                }
                "enableexternaltemplates" if key != "enableExternalTemplates" => {
                    fields.remove(&key);
                }
                "sql" | "http" | "enableexternaltemplates" => (),
                "sourceoutputdir" | "testoutputdir" => self.errors.push(format!(
                    "{path}.{key}: `sourceOutputDir` and `testOutputDir` have been removed; specify them per-entry in the target's `outputs` array instead"
                )),
                _ if key == "openTelemetry" => (),
                _ if key == "templateSourcesDirectory"
                    && matches!(self.id, "python" | "typescript" | "rust") => {
                    if !self.external {
                        self.errors.push(format!(
                            "{path}.{key} requires `enableExternalTemplates` to be true"
                        ));
                    }
                    if fields[&key].as_str().is_none_or(|s| s.trim().is_empty()) {
                        self.errors.push(format!("{path}.{key} requires a nonempty path"));
                    }
                }
                _ => self.errors.push(format!(
                    "{path} contains unknown key '{key}'; expected `sql`, `http`, `enableExternalTemplates`, `templateSourcesDirectory` for bundled languages, or Python-only `openTelemetry`"
                )),
            }
        }
        if !fields.contains_key("sql") && !fields.contains_key("http") {
            self.errors
                .push(format!("{path} requires at least one of `sql` or `http`"));
        }
        if fields.contains_key("enableExternalTemplates") {
            config["enableExternalTemplates"] = self.external.into();
        }
        self.telemetry(&path, config, false);
        for feature in ["sql", "http"] {
            let default_root = self.bundled()
                && (self.id != "java" || (feature == "sql" && java_entities(config)));
            if let Some(target) = config.get_mut(feature) {
                let path = format!("{path}.{feature}");
                if !target.is_object() {
                    self.errors.push(format!("{path} must be an object"));
                    continue;
                }
                if feature == "sql" {
                    self.sql(&path, target);
                } else {
                    self.http(&path, target);
                }
                if default_root && target["rootNamespace"].is_null() {
                    target["rootNamespace"] = "generated".into();
                }
            }
        }
    }

    fn bundled(&self) -> bool {
        self.id == "java"
            || matches!(
                self.id.to_ascii_lowercase().as_str(),
                "python" | "typescript" | "rust"
            )
    }

    // Legacy strict decoding checks allowed keys without case, then reads exact
    // spellings. Split-output fields additionally reject wrong case and null.
    fn fields(&mut self, path: &str, value: &mut Value, schema: &[(&str, Field)]) {
        let mut unknown = Vec::new();
        value.as_object_mut().unwrap().retain(|key, field| {
            let Some(&(name, kind)) = schema.iter().find(|(name, _)| name.eq_ignore_ascii_case(key)) else {
                if key == "openTelemetry" {
                    self.errors.push(format!(
                        "{path}.openTelemetry is unsupported; use python, python.http.server, python.http.client or python.sql"
                    ));
                } else {
                    unknown.push(key.clone());
                }
                return false;
            };
            if matches!(kind, Selector | NamespacePackages) && (key != name || field.is_null()) {
                self.errors.push(format!("{path}.{key}: HTTP field '{key}' must use exact case and be non-null"));
                return false;
            }
            if matches!(name, "migrationDiff" | "migrationEngine") && (key != name || field.is_null()) {
                self.errors.push(format!("{path}.{key}: use `{name}` with a non-null object"));
                return false;
            }
            if matches!(kind, OpenTelemetry) {
                if key != name {
                    unknown.push(key.clone());
                }
                return key == name;
            }
            if key != name || field.is_null() {
                return false;
            }
            let expected = match kind {
                Text if !field.is_string() => "a string",
                Flag | NamespacePackages if !field.is_boolean() => "a boolean",
                Block if !field.is_object() => "an object",
                Array | Selector if !field.is_array() => "an array",
                _ => return true,
            };
            self.errors.push(format!("{path}.{key} must be {expected}"));
            false
        });
        if !unknown.is_empty() {
            unknown.sort();
            let mut keys: Vec<_> = schema.iter().map(|(key, _)| *key).collect();
            keys.sort_unstable();
            self.errors.push(format!(
                "{path} contains unknown key(s) '{}'; expected {}",
                unknown.join("', '"),
                keys.join(", ")
            ));
        }
    }

    fn telemetry(&mut self, path: &str, value: &mut Value, target: bool) {
        if let Some(flags) = value.get("openTelemetry") {
            let path = format!("{path}.openTelemetry");
            if self.id != "python" {
                self.errors
                    .push(format!("{path} is supported only for python"));
            } else if let Some(fields) = flags.as_object() {
                for (key, field) in fields {
                    if !matches!(key.as_str(), "enabled" | "traces" | "metrics") {
                        self.errors.push(format!(
                            "{path}.{key} is unknown; expected enabled, traces or metrics"
                        ));
                    } else if !field.is_boolean() {
                        self.errors.push(format!("{path}.{key} must be a boolean"));
                    }
                }
            } else {
                self.errors.push(format!("{path} must be an object"));
            }
        }
        if target && self.id == "python" {
            value["openTelemetry"] = self.defaults.overridden(value).effective();
        }
    }

    /// Validate the roots and report whether bundled variant rules apply.
    fn templates(&mut self, path: &str, target: &Value, feature: &str) -> bool {
        for key in ["templateDirectory", "additionalTemplatesDirectory"] {
            if let Some(root) = target[key].as_str()
                && !root.starts_with("classpath:")
                && !self.external
            {
                self.errors.push(format!(
                    "{path}.{key} '{root}' is not on the classpath; set `enableExternalTemplates` to true on smithplates.{}",
                    self.id
                ));
            }
        }
        let default = format!("classpath:{}/src/{feature}", self.id);
        let available = self.id == "python"
            || (feature == "db" && self.id == "java")
            || (feature == "http/client" && matches!(self.id, "typescript" | "rust"));
        if let Some(root) = target["templateDirectory"].as_str() {
            // Replacement decks supply their own defaults and variants.
            return available && root.trim_end_matches('/') == default;
        }
        if !self.bundled() {
            self.errors.push(format!(
                "{path} requires `templateDirectory` because bundled templates are not available for '{}'; supported bundled languages: java, python, rust, typescript",
                self.id
            ));
        } else if !available {
            self.errors.push(format!("{path}: missing codegen output deck: {default}/outputs.json; specify `templateDirectory`"));
        }
        available
    }

    fn sql(&mut self, path: &str, sql: &mut Value) {
        self.fields(
            path,
            sql,
            &[
                ("sqlite", Block),
                ("postgres", Block),
                ("migrationDiff", Block),
                ("migrationEngine", Block),
                ("templateDirectory", Text),
                ("additionalTemplatesDirectory", Text),
                ("rootNamespace", Text),
                ("packageName", Text),
                ("outputs", Array),
                ("openTelemetry", OpenTelemetry),
            ],
        );
        let bundled = self.templates(path, sql, "db");
        if let Some(fields) = sql["migrationEngine"].as_object() {
            let path = format!("{path}.migrationEngine");
            if self.id != "python" {
                self.errors
                    .push(format!("{path} is supported only for python"));
            } else {
                for (key, value) in fields {
                    if key != "enabled" {
                        self.errors
                            .push(format!("{path}.{key} is unknown; expected enabled"));
                    } else if !value.is_boolean() {
                        self.errors
                            .push(format!("{path}.enabled must be a boolean"));
                    }
                }
                if sql["migrationEngine"]["enabled"] == true {
                    if !bundled {
                        self.errors
                            .push(format!("{path} requires the bundled Python SQL deck"));
                    }
                    if !DIALECTS.iter().any(|key| sql[*key]["enable"] == true) {
                        self.errors
                            .push(format!("{path} requires an enabled SQL dialect"));
                    }
                }
            }
        }
        self.telemetry(path, sql, true);
        for key in DIALECTS {
            let Some(dialect) = sql.get_mut(key) else {
                continue;
            };
            let path = format!("{path}.{key}");
            self.fields(
                &path,
                dialect,
                &[("enable", Flag), ("migrationLocation", Text)],
            );
            if dialect["enable"] != true {
                dialect["enable"] = false.into();
                continue;
            }
            match dialect["migrationLocation"].as_str() {
                None => self.errors.push(format!("{path} requires `migrationLocation` when `enable` is true")),
                Some(dir) if dir.ends_with(".sql") => self.errors.push(format!(
                    "{path}.migrationLocation must be a directory path for versioned migrations, not a .sql file: {dir}"
                )),
                _ => (),
            }
        }
        if sql.get("migrationDiff").is_some() {
            if self.id != "python" {
                self.errors
                    .push(format!("{path}.migrationDiff is supported only for python"));
            } else if let Err(e) = crate::ddl::diff::Config::parse(sql) {
                self.errors.push(format!("{path}.migrationDiff: {e}"));
            }
        }
        self.outputs(path, sql, false);
    }

    fn http(&mut self, path: &str, http: &mut Value) {
        self.fields(
            path,
            http,
            &[
                ("server", Block),
                ("client", Block),
                ("rootNamespace", Text),
                ("modelsPackageName", Text),
                ("outputs", Array),
                ("namespacePackages", NamespacePackages),
            ],
        );
        if self.id == "python" {
            if http["namespacePackages"].is_null() {
                http["namespacePackages"] = false.into();
            }
        } else if http.get("namespacePackages").is_some() {
            self.errors.push(format!(
                "{path}.namespacePackages is supported only for python"
            ));
        }
        if http["server"].is_null() && http["client"].is_null() {
            self.errors
                .push(format!("{path} requires `server` and/or `client`"));
        }
        if let Some(server) = http.get_mut("server") {
            self.server(&format!("{path}.server"), server);
        }
        if let Some(client) = http.get_mut("client") {
            self.client(&format!("{path}.client"), client);
        }
        self.outputs(path, http, true);
    }

    fn server(&mut self, path: &str, server: &mut Value) {
        self.fields(
            path,
            server,
            &[
                ("webFramework", Text),
                ("validation", Block),
                ("templateDirectory", Text),
                ("additionalTemplatesDirectory", Text),
                ("packageName", Text),
                ("openTelemetry", OpenTelemetry),
            ],
        );
        self.telemetry(path, server, true);
        if self.templates(path, server, "http/server") {
            match server["webFramework"].as_str() {
                None => server["webFramework"] = "fastapi".into(),
                Some("" | "fastapi") => (),
                Some(key) => self.errors.push(format!(
                    "{path}.webFramework: unknown deck variant '{key}' (available: fastapi)"
                )),
            }
        }
        if self.id != "python" {
            if server.get("validation").is_some() {
                self.errors
                    .push(format!("{path}.validation is supported only for python"));
            }
            return;
        }
        if server["validation"].is_null() {
            server["validation"] = json!({});
        }
        let validation = &mut server["validation"];
        self.fields(
            &format!("{path}.validation"),
            validation,
            &[("strict", Flag), ("extra_fields", Text)],
        );
        if validation["strict"].is_null() {
            validation["strict"] = true.into();
        }
        match validation["extra_fields"].as_str() {
            None => validation["extra_fields"] = "ignore".into(),
            Some("ignore" | "allow" | "forbid") => (),
            _ => self.errors.push(format!(
                "{path}.validation.extra_fields must be ignore, allow or forbid"
            )),
        }
    }

    fn client(&mut self, path: &str, client: &mut Value) {
        self.fields(
            path,
            client,
            &[
                ("httpLibrary", Text),
                ("mode", Text),
                ("templateDirectory", Text),
                ("additionalTemplatesDirectory", Text),
                ("packageName", Text),
                ("openTelemetry", OpenTelemetry),
            ],
        );
        self.telemetry(path, client, true);
        if client["mode"].is_null() {
            client["mode"] = "async".into();
        }
        let mode = ClientMode::parse(client["mode"].as_str().unwrap());
        if let Err(error) = &mode {
            self.errors.push(format!("{path}.mode: {error}"));
        }
        if !self.templates(path, client, "http/client") {
            return;
        }
        let (default, variants): (_, &[&str]) = match self.id {
            "python" => (
                Some("httpx"),
                &["httpx", "httpx.sync", "httpx2", "httpx2.sync"],
            ),
            "rust" => (Some("reqwest"), &["reqwest"]),
            "typescript" => (None, &["axios", "fetch"]),
            _ => return,
        };
        if client["httpLibrary"].is_null() {
            let Some(default) = default else {
                self.errors.push(format!("{path}.httpLibrary requires an explicit selection but multiple variants are available: {}", variants.join(", ")));
                return;
            };
            client["httpLibrary"] = default.into();
        }
        let key = client["httpLibrary"].as_str().unwrap();
        if key.is_empty() {
            return;
        }
        let mut check = |field: &str, variant: &str| {
            if !variants.contains(&variant) {
                self.errors.push(format!(
                    "{path}.{field}: unknown deck variant '{variant}' (available: {})",
                    variants.join(", ")
                ));
            }
        };
        if matches!(mode, Ok(ClientMode::Async | ClientMode::Both)) {
            check("httpLibrary", key);
        }
        if matches!(mode, Ok(ClientMode::Sync | ClientMode::Both)) {
            check("mode", &format!("{key}.sync"));
        }
    }
}
