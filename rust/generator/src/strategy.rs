use crate::{
    name,
    neutral::{NeutralType, System, TimestampFormat},
};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Style {
    Unchanged,
    SnakeCase,
    ScreamingSnakeCase,
    CamelCase,
    PascalCase,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Convention {
    style: Style,
    #[serde(default)]
    suffix: String,
}

fn snake(input: &str) -> String {
    let mut out = String::new();
    let mut chars = input.chars().peekable();
    let mut prev = '_';
    while let Some(c) = chars.next() {
        if c.is_ascii_uppercase()
            && (prev.is_ascii_lowercase()
                || prev.is_ascii_digit()
                || (prev.is_ascii_uppercase()
                    && chars.peek().is_some_and(char::is_ascii_lowercase)))
        {
            out.push('_');
        }
        out.push(c.to_ascii_lowercase());
        prev = c;
    }
    out
}

impl Convention {
    fn apply(&self, input: &str) -> String {
        let mut out = match self.style {
            Style::Unchanged => input.to_owned(),
            Style::SnakeCase => snake(input),
            Style::ScreamingSnakeCase => snake(input).to_ascii_uppercase(),
            Style::CamelCase | Style::PascalCase => {
                let mut out = String::new();
                for part in snake(input).split('_').filter(|s| !s.is_empty()) {
                    let mut chars = part.chars();
                    let first = chars.next().unwrap();
                    out.push(
                        if out.is_empty() && matches!(self.style, Style::CamelCase) {
                            first
                        } else {
                            first.to_ascii_uppercase()
                        },
                    );
                    out.extend(chars);
                }
                out
            }
        };
        out.push_str(&self.suffix);
        out
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Naming {
    class_names: Convention,
    file_names: Convention,
    value_names: Convention,
    constant_names: Convention,
    function_names: Convention,
    package_names: Convention,
    package_separator: String,
    #[serde(default)]
    illegal_char_remaps: BTreeMap<String, String>,
    #[serde(default)]
    reserved_keyword_remaps: BTreeMap<String, String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Syntax {
    primitives: BTreeMap<String, String>,
    timestamp: BTreeMap<String, String>,
    optional: String,
    list: String,
    map: String,
    model_ref: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Strategy {
    pub comment_prefix: String,
    naming_strategy: Naming,
    type_syntax: Syntax,
    #[serde(skip)]
    model_classes: BTreeMap<String, String>,
    #[serde(skip)]
    path_module: Option<String>,
}

impl Strategy {
    /// New languages ship one base configuration beside each replacement deck.
    pub fn configured(
        language: &str,
        settings: &Value,
        root: &std::path::Path,
    ) -> Result<Self, String> {
        if matches!(language, "python" | "typescript" | "rust")
            || (language == "java" && crate::settings::java_entities(settings))
        {
            return Self::new(language);
        }
        if settings["enableExternalTemplates"] != true {
            return Err(format!(
                "{language}: custom languages require enableExternalTemplates"
            ));
        }
        let mut config = None;
        for target in [
            &settings["http"]["server"],
            &settings["http"]["client"],
            &settings["sql"],
        ] {
            if !target.is_object() {
                continue;
            }
            let dir = target["templateDirectory"]
                .as_str()
                .ok_or_else(|| format!("{language}: missing templateDirectory"))?;
            let value = crate::deck::language_config(root, dir)?;
            if config.as_ref().is_some_and(|v| v != &value) {
                return Err(format!(
                    "{language}: conflicting base_config.json definitions"
                ));
            }
            config = Some(value);
        }
        Self::from_json(&config.ok_or("no template directories")?.to_string())
    }

    pub fn new(language: &str) -> Result<Self, String> {
        let config = crate::resources::asset(&format!("{language}/base_config.json"))
            .ok_or_else(|| format!("unsupported language: {language}"))?;
        Self::from_json(std::str::from_utf8(config).map_err(|e| e.to_string())?)
    }

    pub(crate) fn python_http(model: &Value) -> Result<Self, String> {
        let mut strategy = Self::new("python")?;
        let shapes = model["shapes"].as_object().ok_or("missing shapes")?;
        if !shapes
            .keys()
            .map(|id| name(id))
            .any(|s| matches!(s, "__name__" | "__file__") || s.eq_ignore_ascii_case("__path__"))
        {
            return Ok(strategy);
        }
        // Reserve both classes and modules before applying service filters.
        let mut classes = BTreeSet::new();
        let mut files = BTreeSet::new();
        for (id, shape) in shapes {
            if matches!(
                shape["type"].as_str(),
                Some("structure" | "union" | "enum" | "intEnum")
            ) {
                classes.insert(strategy.base_class(name(id)));
                files.insert(strategy.base_file(name(id)));
            }
        }
        for key in ["__name__", "__file__"] {
            if classes.contains(key) {
                let class = crate::py_models::fresh_avoiding(format!("Model{key}"), |s| {
                    classes.contains(s)
                });
                strategy.model_classes.insert(key.into(), class);
            }
        }
        // Importing __path__.py replaces the package's search path.
        if files.contains("__path__.py") {
            let stem = crate::py_models::fresh_avoiding("model__path__".into(), |stem| {
                files.contains(&format!("{stem}.py"))
            });
            strategy.path_module = Some(format!("{stem}.py"));
        }
        Ok(strategy)
    }

    pub fn from_json(config: &str) -> Result<Self, String> {
        let strategy: Self = serde_json::from_str(config).map_err(|err| err.to_string())?;
        let syntax = &strategy.type_syntax;
        if syntax.primitives.len() != 10 || syntax.timestamp.len() != 2 {
            return Err("expected exactly ten primitive types and two timestamp formats".into());
        }
        for key in [
            "boolean",
            "integer",
            "long",
            "bigInteger",
            "float",
            "double",
            "bigDecimal",
            "string",
            "bytes",
            "document",
        ] {
            if !syntax.primitives.contains_key(key) {
                return Err(format!("missing primitive type syntax for {key}"));
            }
        }
        for key in ["epochSeconds", "dateTime"] {
            if !syntax.timestamp.contains_key(key) {
                return Err(format!("missing timestamp syntax for {key}"));
            }
        }
        for (pattern, key) in [
            (&syntax.optional, "{inner}"),
            (&syntax.list, "{element}"),
            (&syntax.map, "{key}"),
            (&syntax.map, "{value}"),
            (&syntax.model_ref, "{name}"),
        ] {
            if !pattern.contains(key) {
                return Err(format!("type pattern {pattern:?} must include {key}"));
            }
        }
        Ok(strategy)
    }

    fn format(&self, convention: &Convention, input: &str) -> String {
        let mut result = convention.apply(input);
        for (from, to) in &self.naming_strategy.illegal_char_remaps {
            result = result.replace(from, to);
        }
        self.naming_strategy
            .reserved_keyword_remaps
            .get(&result)
            .cloned()
            .unwrap_or(result)
    }

    /// Model class name, including any projection-specific collision resolution.
    pub fn class(&self, input: &str) -> String {
        self.model_classes
            .get(input)
            .cloned()
            .unwrap_or_else(|| self.base_class(input))
    }
    /// Services, operations and members use only the configured convention.
    pub(crate) fn base_class(&self, input: &str) -> String {
        self.format(&self.naming_strategy.class_names, input)
    }
    pub fn member(&self, input: &str) -> String {
        self.format(&self.naming_strategy.value_names, input)
    }
    pub fn function(&self, input: &str) -> String {
        self.format(&self.naming_strategy.function_names, input)
    }
    pub fn constant(&self, input: &str) -> String {
        self.format(&self.naming_strategy.constant_names, input)
    }
    pub fn file(&self, input: &str) -> String {
        let file = self.base_file(input);
        if file == "__path__.py"
            && let Some(module) = &self.path_module
        {
            return module.clone();
        }
        file
    }
    pub(crate) fn base_file(&self, input: &str) -> String {
        self.format(&self.naming_strategy.file_names, input)
    }
    pub fn separator(&self) -> &str {
        &self.naming_strategy.package_separator
    }
    pub fn package(&self, ns: &str) -> String {
        ns.split('.')
            .filter(|s| !s.is_empty())
            .map(|s| self.format(&self.naming_strategy.package_names, s))
            .collect::<Vec<_>>()
            .join(self.separator())
    }

    pub fn render_type(&self, model: &Value, id: &str, optional: bool) -> String {
        let resolved = self.resolve(model, id, &mut Vec::new());
        if optional {
            self.type_syntax.optional.replace("{inner}", &resolved)
        } else {
            resolved
        }
    }

    /// Render already lowered types, resolving named scalar aliases through the
    /// same system that supplied the template's models.
    pub fn render_neutral<M, S, O>(
        &self,
        system: &System<M, S, O>,
        ty: &NeutralType,
    ) -> Result<String, String> {
        use NeutralType as T;
        let syntax = &self.type_syntax;
        let nested = |inner| self.render_neutral(system, inner);
        let key = match system.underlying(ty)? {
            T::Boolean => "boolean",
            T::Integer => "integer",
            T::Long => "long",
            T::BigInteger => "bigInteger",
            T::Float => "float",
            T::Double => "double",
            T::BigDecimal => "bigDecimal",
            T::String => "string",
            T::Bytes => "bytes",
            T::Document => "document",
            T::Timestamp(format) => {
                return Ok(syntax.timestamp[match format {
                    TimestampFormat::EpochSeconds => "epochSeconds",
                    TimestampFormat::DateTime => "dateTime",
                }]
                .clone());
            }
            T::Optional(inner) => return Ok(syntax.optional.replace("{inner}", &nested(inner)?)),
            T::List(element) => return Ok(syntax.list.replace("{element}", &nested(element)?)),
            T::Map(key, value) => {
                return Ok(syntax
                    .map
                    .replace("{key}", &nested(key)?)
                    .replace("{value}", &nested(value)?));
            }
            T::ModelRef(id) => {
                return Ok(syntax.model_ref.replace("{name}", &self.class(id.name())));
            }
        };
        Ok(syntax.primitives[key].clone())
    }

    fn resolve<'a>(&self, model: &'a Value, id: &'a str, stack: &mut Vec<&'a str>) -> String {
        let shape = &model["shapes"][id];
        let syntax = &self.type_syntax;
        let kind = shape["type"].as_str().unwrap_or_default();
        let primitive = match kind {
            "blob" => "bytes",
            "short" | "byte" => "integer",
            other => other,
        };
        if let Some(ty) = syntax.primitives.get(primitive) {
            return ty.clone();
        }
        if kind == "timestamp" {
            let epoch = shape["traits"]["smithy.api#timestampFormat"] == "epoch-seconds";
            return syntax.timestamp[if epoch { "epochSeconds" } else { "dateTime" }].clone();
        }
        if !matches!(kind, "list" | "set" | "map") || stack.contains(&id) {
            return syntax.model_ref.replace("{name}", &self.class(name(id)));
        }
        stack.push(id);
        let mut nested = |slot: &str| {
            let ty = self.resolve(
                model,
                shape[slot]["target"].as_str().unwrap_or_default(),
                stack,
            );
            if slot != "key"
                && (shape["traits"].get("smithy.api#sparse").is_some()
                    || shape[slot]["traits"].get("smithy.api#sparse").is_some())
            {
                syntax.optional.replace("{inner}", &ty)
            } else {
                ty
            }
        };
        let ty = if kind == "map" {
            syntax
                .map
                .replace("{key}", &nested("key"))
                .replace("{value}", &nested("value"))
        } else {
            syntax.list.replace("{element}", &nested("member"))
        };
        stack.pop();
        ty
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn role_specific_remapping() {
        let py = Strategy::new("python").unwrap();
        assert_eq!(py.member("id"), "id_");
        assert_eq!(py.file("id"), "id.py");
        assert_eq!(py.function("_HTTP2Request"), "_http2_request");
        assert_eq!(
            Strategy::new("typescript").unwrap().file("HTTPAuth"),
            "httpAuth.ts"
        );
        assert_eq!(
            Strategy::new("rust").unwrap().package("foo.Type"),
            "foo::type_"
        );
    }

    #[test]
    fn only_python_http_escapes_the_resolved_package_path_filename() {
        let mut model = json!({"shapes":{"sample#__Path__":{"type":"structure"}}});
        let http = Strategy::python_http(&model).unwrap();
        assert_eq!(http.file("__Path__"), "model__path__.py");
        assert_eq!(http.class("__Path__"), "__Path__");
        assert_eq!(http.file("__other__"), "__other__.py");
        assert_eq!(
            Strategy::new("python").unwrap().file("__Path__"),
            "__path__.py"
        );

        model["shapes"]["sample#Model__Path__"] = json!({"type":"union"});
        model["shapes"]["other#Model__path___"] = json!({"type":"enum"});
        let http = Strategy::python_http(&model).unwrap();
        assert_eq!(http.file("__Path__"), "model__path____.py");
        assert_eq!(http.file("Model__Path__"), "model__path__.py");
    }

    #[test]
    fn alias_and_collection_types() {
        let model = json!({"shapes":{
            "n#Key":{"type":"string"},
            "n#Names":{"type":"list","member":{"target":"n#Key"}},
            "n#Map":{"type":"map","key":{"target":"n#Key"},"value":{"target":"n#Names"}}
        }});
        assert_eq!(
            Strategy::new("python")
                .unwrap()
                .render_type(&model, "n#Map", true),
            "dict[str, list[str]] | None"
        );
        let system = crate::neutral::lower(&model, &[], &["n#Key".into()]).unwrap();
        let ty = crate::neutral::resolve_type(&model, "n#Map")
            .unwrap()
            .optional();
        assert_eq!(
            Strategy::new("python")
                .unwrap()
                .render_neutral(&system, &ty)
                .unwrap(),
            "dict[str, list[str]] | None"
        );
    }
}
