//! Python HTTP model modules and the shared wire validation helpers.

use crate::{View, external::Programs, name, namespace};
use askama::Template;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[cfg(test)]
mod tests;
mod validation;
use validation::{Member, Validation};

type Names = BTreeSet<String>;

/// Request schemas and the export name depend on the complete model selection.
#[derive(Default)]
pub(crate) struct ValidationCache(Option<Validation>);

impl ValidationCache {
    fn get(&mut self, v: &View<'_>) -> Result<&Validation, String> {
        match &mut self.0 {
            Some(validation) => Ok(validation),
            slot => Ok(slot.insert(Validation::new(v)?)),
        }
    }
}

pub(crate) fn render(
    v: &View<'_>,
    cache: &mut ValidationCache,
    programs: &mut Programs,
) -> Result<String, String> {
    let template = v.template.strip_prefix("models/").unwrap_or(v.template);
    match template {
        // The static helpers are shared by both HTTP roles.
        "__init__.ssp" => programs.verbatim(
            v,
            "py_models/__init__.py",
            include_str!("../templates/py_models/__init__.py"),
        ),
        "http_problem.ssp" => programs.verbatim(
            v,
            "py_models/http_problem.py",
            include_str!("../templates/py_models/http_problem.py"),
        ),
        "model_validation.ssp" => programs.verbatim(
            v,
            "py_models/model_validation.py",
            include_str!("../templates/py_models/model_validation.py"),
        ),
        _ => {
            let id = v
                .subject
                .ok_or_else(|| format!("{} needs a model", v.template))?;
            match template {
                "enum.ssp" => enumeration(v, id, programs),
                "structure.ssp" => Module::new(v, id, false, cache)?.structure(programs),
                "union.ssp" => Module::new(v, id, true, cache)?.union(programs),
                _ => Err(format!("unknown Python model template: {}", v.template)),
            }
        }
    }
}

fn members(shape: &Value) -> impl Iterator<Item = (&str, &Value)> {
    shape["members"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(key, value)| (key.as_str(), value))
}

fn has(shape: &Value, id: &str) -> bool {
    !shape["traits"][id].is_null()
}

fn literal(s: &str) -> String {
    Value::String(s.replace("\r\n", "\n").replace('\r', "\n")).to_string()
}

fn root_prefix(v: &View<'_>) -> String {
    let root = v.settings["http"]["rootNamespace"]
        .as_str()
        .unwrap_or("generated");
    root.split('.')
        .filter(|s| !s.is_empty())
        .map(|s| format!("{s}."))
        .collect()
}

fn runtime(v: &View<'_>) -> String {
    format!("{}smithplates.codegen.http", root_prefix(v))
}

fn module_path(v: &View<'_>, id: &str) -> String {
    let package = v.settings["http"]["modelsPackageName"]
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| format!("{}{}", root_prefix(v), v.strategy.package(namespace(id))));
    format!(
        "{package}.{}",
        v.strategy.file(name(id)).trim_end_matches(".py")
    )
}

#[derive(Template)]
#[template(path = "py_models/enum.py", escape = "none")]
struct Enum<'a> {
    class: String,
    type_name: &'a str,
    base: &'static str,
    values: BTreeMap<&'a str, String>,
}
crate::expose!(Enum<'_> {class, type_name, base, values});

fn enumeration(v: &View<'_>, id: &str, programs: &mut Programs) -> Result<String, String> {
    let shape = v.shape(id);
    let int = shape["type"] == "intEnum";
    let mut values = BTreeMap::new();
    for (key, member) in members(shape) {
        let value = &member["traits"]["smithy.api#enumValue"];
        let rendered = if int {
            value
                .as_i64()
                .ok_or_else(|| format!("missing intEnum value: {id}${key}"))?
                .to_string()
        } else {
            literal(value.as_str().unwrap_or(key))
        };
        values.insert(key, rendered);
    }
    programs.page(
        v,
        "py_models/enum.py",
        &Enum {
            class: v.strategy.class(name(id)),
            type_name: name(id),
            base: if int { "IntEnum" } else { "StrEnum" },
            values,
        },
    )
}

pub(crate) fn variant(class: &str, field: &str) -> String {
    let mut chars = field.chars();
    format!(
        "{class}{}{}",
        chars.next().unwrap_or_default().to_ascii_uppercase(),
        chars.as_str()
    )
}

fn fresh(base: String, used: &Names) -> String {
    fresh_avoiding(base, |name| used.contains(name))
}

pub(crate) fn fresh_avoiding(mut base: String, taken: impl Fn(&str) -> bool) -> String {
    while taken(&base) {
        base.push('_');
    }
    base
}

/// Reserve local declarations before allocating imports and their request aliases.
struct Module<'a> {
    v: &'a View<'a>,
    id: &'a str,
    class: String,
    fields: Vec<(&'a str, Member<'a>)>,
    imports: Vec<(String, &'a str)>,
    aliases: BTreeMap<&'a str, String>,
    reserved: Names,
    request_aliases: BTreeMap<String, String>,
    validation: &'a Validation,
    validator: String,
}

impl<'a> Module<'a> {
    fn new(
        v: &'a View<'a>,
        id: &'a str,
        union: bool,
        cache: &'a mut ValidationCache,
    ) -> Result<Self, String> {
        let class = v.strategy.class(name(id));
        let mut reserved = Names::from([class.clone()]);
        let mut fields = Vec::new();
        let mut models = BTreeSet::new();
        for (key, member) in members(v.shape(id)) {
            reserved.insert(if union {
                variant(&class, key)
            } else {
                key.into()
            });
            let field = Member::new(v, member)?;
            field.visit(&mut |m| {
                if m.model() && m.id != id {
                    models.insert(m.id);
                }
            });
            fields.push((key, field));
        }
        let mut imports: Vec<_> = models.into_iter().map(|m| (module_path(v, m), m)).collect();
        imports.sort();
        let preferred: Names = imports
            .iter()
            .map(|(_, m)| v.strategy.class(name(m)))
            .collect();
        let mut aliases = BTreeMap::new();
        for (_, model) in &imports {
            let mut local = v.strategy.class(name(model));
            if reserved.contains(&local) {
                local.push_str("Shape");
                while reserved.contains(&local) || preferred.contains(&local) {
                    local.push_str("Shape");
                }
            }
            reserved.insert(local.clone());
            aliases.insert(*model, local);
        }
        let mut used = reserved.clone();
        let mut request_aliases = BTreeMap::new();
        for local in &reserved {
            let alias = fresh(format!("_Input{local}"), &used);
            used.insert(alias.clone());
            request_aliases.insert(local.clone(), alias);
        }
        let validator = fresh("_validation".into(), &reserved);
        Ok(Self {
            v,
            id,
            class,
            fields,
            imports,
            aliases,
            reserved,
            request_aliases,
            validator,
            validation: cache.get(v)?,
        })
    }

    fn fw(&self, symbol: &str) -> String {
        if self.reserved.contains(symbol) {
            fresh(format!("_{symbol}"), &self.reserved)
        } else {
            symbol.into()
        }
    }

    fn binding(&self, symbol: &str) -> String {
        let local = self.fw(symbol);
        if local == symbol {
            local
        } else {
            format!("{symbol} as {local}")
        }
    }

    fn input(&self) -> bool {
        self.validation.request.contains(self.id)
    }

    fn signed_extras(&self) -> bool {
        self.input() && self.validation.signed_extras(self.v, self.id)
    }

    fn imports(
        &self,
        union: bool,
        problem: bool,
        annotated: bool,
        overrides: &[String],
    ) -> Vec<String> {
        let uses = |symbol: &str| overrides.iter().any(|decl| decl.contains(symbol));
        let mut decimal = false;
        let mut datetime = false;
        for (_, field) in &self.fields {
            field.visit(&mut |m| {
                decimal |= m.kind == "bigDecimal";
                datetime |= m.datetime();
            });
        }
        let mut imports = vec![format!(
            "from pydantic import {}, {}",
            self.binding("BaseModel"),
            self.binding(if union { "TypeAdapter" } else { "Field" })
        )];
        if uses(&format!("{}(", self.fw("AfterValidator"))) {
            imports.push(format!(
                "from pydantic import {}",
                self.binding("AfterValidator")
            ));
        }
        let typing = format!("from typing import {}", self.binding("Annotated"));
        let needs_annotation = annotated || uses(&format!("{}[", self.fw("Annotated")));
        if !union && needs_annotation {
            imports.push(typing.clone());
        }
        if decimal {
            imports.push(format!("from decimal import {}", self.binding("Decimal")));
        }
        if union && needs_annotation {
            imports.push(typing);
        }
        if union && (annotated || uses(&format!("{}(", self.fw("Field")))) {
            imports.push(format!("from pydantic import {}", self.binding("Field")));
        }
        if datetime {
            imports.push(format!("from datetime import {}", self.binding("datetime")));
        }
        if problem {
            imports.push(format!(
                "from {}.http_problem import HttpProblem",
                runtime(self.v)
            ));
        }
        for (path, model) in &self.imports {
            let original = self.v.strategy.class(name(model));
            let local = &self.aliases[model];
            let alias = if *local == original {
                String::new()
            } else {
                format!(" as {local}")
            };
            imports.push(format!("from {path} import {original}{alias}"));
            if self.input() && self.validation.request.contains(*model) {
                imports.push(format!(
                    "from {path} import {} as {}",
                    self.validation.export, self.request_aliases[local]
                ));
            }
        }
        if self.signed_extras() || uses(&format!("{}.", self.validator)) {
            imports.push(format!(
                "from {} import request_validation as {}",
                runtime(self.v),
                self.validator
            ));
        }
        imports
    }

    fn attribute(&self, key: &str, member: &Value) -> (String, Option<String>) {
        let keyword = matches!(key, "True" | "False" | "None")
            || (key != "id" && self.v.strategy.member(key) == format!("{key}_"));
        let mut attr = key.to_owned();
        if keyword || key.starts_with('_') {
            attr = format!("field_{attr}");
            while self.v.shape(self.id)["members"].get(&attr).is_some() {
                attr = format!("field_{attr}");
            }
        }
        let wire = member["traits"]["smithy.api#jsonName"]
            .as_str()
            .unwrap_or(key);
        let alias = (attr != wire).then(|| format!("alias={}", Value::String(wire.into())));
        (attr, alias)
    }

    fn number(&self, kind: &str, value: &Value) -> String {
        if kind == "bigDecimal" {
            format!("{}(\"{value}\")", self.fw("Decimal"))
        } else {
            value.to_string()
        }
    }

    fn default(&self, key: &str, m: &Member<'_>) -> Result<Option<String>, String> {
        let value = &m.member["traits"]["smithy.api#default"];
        let default = match (m.kind, value) {
            (_, Value::Null) => return Ok(None),
            ("map", Value::Object(items)) if items.is_empty() => {
                return Ok(Some("default_factory=dict".into()));
            }
            ("list" | "set", Value::Array(items)) if items.is_empty() => {
                return Ok(Some("default_factory=list".into()));
            }
            ("boolean", Value::Bool(b)) => Some(if *b { "True" } else { "False" }.into()),
            ("string", Value::String(_)) => Some(value.to_string()),
            (
                "byte" | "short" | "integer" | "long" | "bigInteger" | "float" | "double"
                | "bigDecimal",
                Value::Number(_),
            ) => Some(self.number(m.kind, value)),
            ("enum" | "intEnum", _) => members(m.shape)
                .find(|(key, member)| {
                    let literal = &member["traits"]["smithy.api#enumValue"];
                    literal == value || (literal.is_null() && value.as_str() == Some(*key))
                })
                .map(|(variant, _)| format!("{}.{variant}", self.aliases[m.id])),
            _ => None,
        };
        if default.is_none() && has(m.member, "smithplates.codegen.http#signedBy") {
            return Err(format!(
                "Unsupported @default on @signedBy payload '{key}' of type {}",
                m.kind
            ));
        }
        Ok(default.map(|value| format!("default={value}, validate_default=True")))
    }

    fn annotated(&self, ty: &str, args: &str) -> String {
        format!(
            "{}[\n        {ty},\n        {}({args})\n    ]",
            self.fw("Annotated"),
            self.fw("Field")
        )
    }

    fn declaration(&self, attr: &str, ty: &str, args: &str, shadow: bool) -> String {
        let field = self.fw("Field");
        if shadow {
            if args == "..." {
                return format!("{attr}: {}[{ty}, {field}(...)]", self.fw("Annotated"));
            }
            return format!("{attr}: {}", self.annotated(ty, args));
        }
        let prefix = format!("{attr}: {ty} = {field}(");
        if prefix.len() + args.encode_utf16().count() <= 115 {
            format!("{prefix}{args})")
        } else {
            format!("{prefix}\n        {args}\n    )")
        }
    }

    fn structure(&self, programs: &mut Programs) -> Result<String, String> {
        let shape = self.v.shape(self.id);
        let problem = &shape["traits"]["smithplates.codegen.http#httpProblem"];
        let policy = &shape["traits"]["smithplates.codegen.http#modelPolicy"];
        let mut base = if problem.is_object() {
            "HttpProblem".into()
        } else {
            self.fw("BaseModel")
        };
        if policy["strictTypes"] == true {
            base.push_str(", strict=True");
        }
        if policy["finiteNumbers"] == true {
            base.push_str(", allow_inf_nan=False");
        }
        let extra = policy["unknownFields"].as_str();
        if let Some(value) = extra {
            base.push_str(&format!(", extra={}", literal(value)));
        }
        let mut declarations = Vec::new();
        for key in ["type", "title", "detail"] {
            if let Some(value) = problem[key].as_str()
                && (key != "detail" || !value.is_empty())
                && shape["members"].get(key).is_none()
            {
                declarations.push(format!(
                    "{key}: str | None = {}(default={})",
                    self.fw("Field"),
                    literal(value)
                ));
            }
        }
        let mut fields = Vec::new();
        let mut shadowed = Names::new();
        for (key, member) in &self.fields {
            let explicit = has(member.member, "smithplates.codegen.http#explicitNull");
            let default = self.default(key, member)?;
            let optional = explicit
                || (default.is_none()
                    && (!has(member.member, "smithy.api#required")
                        || member.member["traits"].get("smithy.api#default").is_some()));
            let (attr, alias) = self.attribute(key, member.member);
            let mut args = if explicit {
                "...".into()
            } else {
                default.unwrap_or_else(|| {
                    if optional {
                        "default=None".into()
                    } else {
                        "...".into()
                    }
                })
            };
            if let Some(alias) = alias {
                args.push_str(&format!(", {alias}"));
            }
            let (shared, request) = self.types(member, optional);
            for token in shared.split(|c: char| !c.is_alphanumeric() && c != '_') {
                if matches!(
                    token,
                    "bytes"
                        | "str"
                        | "int"
                        | "float"
                        | "bool"
                        | "list"
                        | "dict"
                        | "tuple"
                        | "object"
                ) && shape["members"].get(token).is_some()
                {
                    shadowed.insert(token.into());
                }
            }
            fields.push((attr, args, shared, request));
        }
        let mut overrides = Vec::new();
        for (attr, args, shared, request) in fields {
            let shadow = shadowed.contains(&attr);
            declarations.push(self.declaration(&attr, &shared, &args, shadow));
            if let Some(request) = request {
                overrides.push(self.declaration(&attr, &request, &args, shadow));
            }
        }
        if declarations.is_empty() {
            declarations.push("pass".into());
        }
        let mut request_base = self.class.clone();
        if self.signed_extras() {
            request_base.push_str(&format!(", {}.SignedExtras", self.validator));
        }
        if extra.is_none() {
            request_base.push_str(&format!(", extra={}", literal(&self.validation.extra)));
        }
        programs.page(
            self.v,
            "py_models/structure.py",
            &Structure {
                imports: self.imports(false, problem.is_object(), !shadowed.is_empty(), &overrides),
                class: &self.class,
                type_name: name(self.id),
                base,
                declarations,
                input: self.input(),
                request_name: &self.validation.export,
                request_base,
                overrides,
            },
        )
    }

    fn union(&self, programs: &mut Programs) -> Result<String, String> {
        let mut variants = Vec::new();
        let mut overrides = Vec::new();
        let mut names = Vec::new();
        let mut requests = Vec::new();
        let mut aliases = false;
        for (key, member) in &self.fields {
            let class = variant(&self.class, key);
            let (attr, alias) = self.attribute(key, member.member);
            aliases |= alias.is_some();
            let declaration = |ty: &str| {
                let ty = alias
                    .as_ref()
                    .map_or_else(|| ty.to_owned(), |arg| self.annotated(ty, arg));
                format!("{attr}: {ty}")
            };
            let (shared, request) = self.types(member, false);
            variants.push(Variant {
                class: class.clone(),
                base: self.fw("BaseModel"),
                field: declaration(&shared),
            });
            if self.input() && (request.is_some() || self.validation.extra != "ignore") {
                let alias = self.request_aliases[&class].clone();
                let signed = if self.signed_extras() {
                    format!("{}.SignedExtras, ", self.validator)
                } else {
                    String::new()
                };
                let base = format!(
                    "{class}, {signed}extra={}, defer_build=True",
                    literal(&self.validation.extra)
                );
                overrides.push(Variant {
                    class: alias.clone(),
                    base,
                    field: declaration(request.as_deref().unwrap_or(&shared)),
                });
                requests.push(alias);
            } else {
                requests.push(class.clone());
            }
            names.push(class);
        }
        if names.is_empty() {
            return Err(format!("union {} has no variants", self.id));
        }
        let fields = overrides
            .iter()
            .map(|v| v.field.clone())
            .collect::<Vec<_>>();
        programs
            .page(
                self.v,
                "py_models/union.py",
                &Union {
                    imports: self.imports(true, false, aliases, &fields),
                    class: &self.class,
                    type_name: name(self.id),
                    variants,
                    shared: union_alias(&names),
                    input: self.input(),
                    overrides,
                    request_name: &self.validation.export,
                    request: union_alias(&requests),
                    adapter: self.fw("TypeAdapter"),
                    suffix: &union_suffix(self.v, self.id),
                },
            )
            .map(|body| body + "\n")
    }
}

pub(crate) fn union_suffix(v: &View<'_>, id: &str) -> String {
    let mut suffix = v.strategy.member(name(id));
    if suffix.ends_with('_') {
        suffix.pop();
    }
    suffix
}

fn union_alias(names: &[String]) -> String {
    let inline = names.join(" | ");
    if inline.len() <= 95 {
        inline
    } else {
        format!("(\n    {}\n)", names.join("\n    | "))
    }
}

#[derive(Template)]
#[template(path = "py_models/structure.py", escape = "none")]
struct Structure<'a> {
    imports: Vec<String>,
    class: &'a str,
    type_name: &'a str,
    base: String,
    declarations: Vec<String>,
    input: bool,
    request_name: &'a str,
    request_base: String,
    overrides: Vec<String>,
}

struct Variant {
    class: String,
    base: String,
    field: String,
}
crate::expose!(Structure<'_> {imports, class, type_name, base, declarations, input, request_name, request_base, overrides});
crate::expose!(Variant { class, base, field });
crate::expose!(Union<'_> {imports, class, type_name, variants, shared, input, overrides, request_name, request, adapter, suffix});

#[derive(Template)]
#[template(path = "py_models/union.py", escape = "none")]
struct Union<'a> {
    imports: Vec<String>,
    class: &'a str,
    type_name: &'a str,
    variants: Vec<Variant>,
    shared: String,
    input: bool,
    overrides: Vec<Variant>,
    request_name: &'a str,
    request: String,
    adapter: String,
    suffix: &'a str,
}
