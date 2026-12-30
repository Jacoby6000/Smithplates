use super::*;

pub(super) fn fresh(base: &str, taken: &Names) -> String {
    let mut alias = base.to_owned();
    while taken.contains(&alias) {
        alias.push('_');
    }
    alias
}

pub(super) struct Framework {
    pub reserved: Names,
    pub builtins: Names,
    pub validation: String,
    pub inputs: BTreeMap<String, String>,
}

crate::expose!(Framework { builtins, validation } methods { alias, get, binding, request });

impl Framework {
    pub fn new(reserved: Names, route: bool) -> Self {
        let mut taken = reserved.clone();
        let inputs = reserved
            .iter()
            .map(|key| {
                let alias = fresh(&format!("_Input{key}"), &taken);
                taken.insert(alias.clone());
                (key.clone(), alias)
            })
            .collect();
        let builtins = [
            "bytes", "str", "int", "float", "bool", "list", "dict", "tuple", "object", "anext",
            "len",
        ]
        .into_iter()
        .filter(|name| route && reserved.contains(*name))
        .map(String::from)
        .collect();
        Self {
            validation: fresh("_validation", &reserved),
            reserved,
            builtins,
            inputs,
        }
    }
    pub fn alias(&self, key: &str) -> String {
        fresh(key, &self.reserved)
    }
    pub fn get(&self, key: &str) -> String {
        if self.reserved.contains(key) {
            self.alias(&format!("_{key}"))
        } else {
            key.into()
        }
    }
    pub fn binding(&self, key: &str) -> String {
        if self.reserved.contains(key) {
            format!("{key} as {}", self.get(key))
        } else {
            key.into()
        }
    }
    pub fn builtin(&self, key: &str) -> String {
        if self.builtins.contains(key) {
            self.get(key)
        } else {
            key.into()
        }
    }
    pub fn request(&self, key: &str) -> String {
        self.inputs
            .get(key)
            .cloned()
            .unwrap_or_else(|| self.alias(&format!("_Input{key}")))
    }
    fn number(&self, kind: &str, n: &Value) -> String {
        if kind == "bigDecimal" {
            format!("{}(\"{n}\")", self.get("Decimal"))
        } else {
            n.to_string()
        }
    }
    pub fn default(&self, v: &View<'_>, m: &Member<'_>) -> Option<String> {
        if m.binding == Binding::Path {
            return None;
        }
        let shape = v.shape(m.id());
        let value = &m.field["traits"]["smithy.api#default"];
        let kind = shape["type"].as_str()?;
        match (kind, value) {
            (_, Value::Null) => None,
            ("enum" | "intEnum", _) => members(shape)
                .find(|(_, f)| f["traits"]["smithy.api#enumValue"] == *value)
                .map(|(key, _)| format!("{}.{key}", v.strategy.class(name(m.id())))),
            ("boolean", Value::Bool(b)) => Some(boolean(*b).into()),
            ("string", Value::String(_)) => Some(value.to_string()),
            (
                "integer" | "short" | "byte" | "long" | "bigInteger" | "float" | "double"
                | "bigDecimal",
                Value::Number(_),
            ) => Some(self.number(kind, value)),
            ("list", Value::Array(a)) if a.is_empty() => Some("[]".into()),
            ("map", Value::Object(o)) if o.is_empty() => Some("{}".into()),
            _ => None,
        }
    }
    pub fn factory(&self, default: &str) -> Option<String> {
        let ctor = match default {
            "[]" => "list",
            "{}" => "dict",
            _ => return None,
        };
        Some(format!("default_factory={}", self.builtin(ctor)))
    }
    pub fn field_args(
        &self,
        m: &Member<'_>,
        local: &str,
        default: Option<&str>,
        ws: bool,
    ) -> String {
        let mut args = Vec::new();
        if let Some(value) = default {
            args.push(
                self.factory(value)
                    .unwrap_or_else(|| format!("default={value}, validate_default=True")),
            );
        } else if !ws {
            args.push(if m.required { "..." } else { "default=None" }.into());
        }
        if m.wire != local {
            args.push(format!("alias={}", Value::from(m.wire)));
        }
        args.join(", ")
    }
}

fn coercible(kind: &str) -> bool {
    matches!(
        kind,
        "boolean"
            | "byte"
            | "short"
            | "integer"
            | "intEnum"
            | "long"
            | "bigInteger"
            | "float"
            | "double"
    )
}

pub(super) fn model(kind: &str) -> bool {
    matches!(kind, "structure" | "union" | "enum" | "intEnum")
}

fn children(shape: &Value) -> &'static [&'static str] {
    match shape["type"].as_str() {
        Some("list" | "set") => &["member"],
        Some("map") => &["key", "value"],
        _ => &[],
    }
}

pub(super) fn referenced<'a>(v: &'a View<'_>, id: &'a str) -> Vec<&'a str> {
    let shape = v.shape(id);
    if model(shape["type"].as_str().unwrap_or("")) {
        return vec![id];
    }
    children(shape)
        .iter()
        .flat_map(|&k| referenced(v, target(&shape[k])))
        .collect()
}

pub(super) fn contains_decimal(v: &View<'_>, id: &str, nested: bool) -> bool {
    fn visit(v: &View<'_>, id: &str, nested: bool, seen: &mut Names) -> bool {
        if !seen.insert(id.into()) {
            return false;
        }
        let shape = v.shape(id);
        shape["type"] == "bigDecimal"
            || children(shape)
                .iter()
                .any(|&k| visit(v, target(&shape[k]), nested, seen))
            || (nested && members(shape).any(|(_, m)| visit(v, target(m), nested, seen)))
    }
    visit(v, id, nested, &mut Names::new())
}

fn constrained(v: &View<'_>, field: &Value, strict: bool, signed: bool) -> bool {
    let shape = v.shape(target(field));
    let kind = shape["type"].as_str().unwrap_or("");
    (strict && coercible(kind))
        || (signed && matches!(kind, "float" | "double" | "document"))
        || [
            "smithy.api#length",
            "smithy.api#range",
            "smithy.api#pattern",
            "smithy.api#uniqueItems",
        ]
        .iter()
        .any(|id| has(field, id) || has(shape, id))
        || children(shape)
            .iter()
            .any(|&k| constrained(v, &shape[k], strict, signed))
}

pub(super) struct Validation<'a> {
    pub v: &'a View<'a>,
    pub fw: Framework,
    pub extra: &'a str,
    pub export: &'a str,
    strict: bool,
    schema: &'a RequestSchema,
    documents: BTreeSet<&'a str>,
}

/// All route groups in one output selection see the same signed input graph.
pub(super) struct RequestSchema {
    export: String,
    signed: Names,
    inputs: Names,
    nested: Names,
}

impl RequestSchema {
    pub(super) fn new(v: &View<'_>) -> Result<Self, String> {
        let settings = &v.settings["http"]["server"]["validation"];
        let extra = settings["extra_fields"].as_str().unwrap_or("ignore");
        let strict = settings["strict"].as_bool().unwrap_or(true);
        let mut taken = Names::new();
        for id in v.models {
            let class = v.strategy.class(name(id));
            if v.shape(id)["type"] == "union" {
                taken.extend(
                    members(v.shape(id)).map(|(key, _)| format!("{class}{}", capitalize(key))),
                );
            }
            taken.insert(class);
        }
        let export = fresh("_SmithplatesRequest", &taken);
        // A group view omits sibling operations. Shared request models must still
        // inherit constraints from signed uses in another group.
        let mut stack = Vec::new();
        let services = crate::model::services(v.model, crate::model::HTTP)?;
        for operation in services.iter().flat_map(|s| &s.operations) {
            let id = target(&v.shape(operation)["input"]);
            if id != "smithy.api#Unit" {
                stack.push((
                    id,
                    members(v.shape(id)).any(|(_, m)| has(m, "smithplates.codegen.http#signedBy")),
                ));
            }
        }
        stack.sort_by_key(|&(_, signed)| signed);
        let mut visited = Names::new();
        let mut signed = Names::new();
        let mut inputs = Names::new();
        let mut parents: BTreeMap<String, Names> = BTreeMap::new();
        while let Some((id, sign)) = stack.pop() {
            let shape = v.shape(id);
            if !matches!(shape["type"].as_str(), Some("structure" | "union"))
                || !visited.insert(id.into())
            {
                continue;
            }
            if sign {
                signed.insert(id.into());
            }
            if extra != "ignore"
                || (sign
                    && shape["traits"]["smithplates.codegen.http#modelPolicy"]["unknownFields"]
                        == "allow")
                || members(shape).any(|(_, m)| constrained(v, m, strict, sign))
            {
                inputs.insert(id.into());
            }
            for child in members(shape).flat_map(|(_, m)| referenced(v, target(m))) {
                parents.entry(child.into()).or_default().insert(id.into());
                stack.push((child, sign));
            }
        }
        let mut pending: Vec<_> = inputs.iter().cloned().collect();
        while let Some(child) = pending.pop() {
            for parent in parents.get(&child).into_iter().flatten() {
                if inputs.insert(parent.clone()) {
                    pending.push(parent.clone());
                }
            }
        }
        Ok(Self {
            export,
            signed,
            inputs,
            nested: parents.into_keys().collect(),
        })
    }
}

impl<'a> Validation<'a> {
    pub fn new(
        v: &'a View<'a>,
        ops: &[Rc<Operation<'a>>],
        fw: Framework,
        schema: &'a RequestSchema,
    ) -> Self {
        let settings = &v.settings["http"]["server"]["validation"];
        Self {
            v,
            fw,
            extra: settings["extra_fields"].as_str().unwrap_or("ignore"),
            strict: settings["strict"].as_bool().unwrap_or(true),
            export: &schema.export,
            schema,
            documents: ops
                .iter()
                .filter(|op| op.body == Body::Document)
                .map(|op| op.input)
                .collect(),
        }
    }
    pub fn is_input(&self, id: &str) -> bool {
        self.schema.inputs.contains(id)
            && (self.documents.contains(id) || self.schema.nested.contains(id))
    }
    pub fn input_type(&self, id: &str) -> String {
        let class = self.v.strategy.class(name(id));
        if self.is_input(id) {
            self.fw.request(&class)
        } else {
            class
        }
    }
    pub fn ty<'b>(&'b self, op: &Operation<'_>, m: &'b Member<'_>) -> Type<'b> {
        Type {
            val: self,
            field: m.field,
            signed: self.schema.signed.contains(op.input),
            wire: !op.ws && m.binding != Binding::Body,
            nested: false,
            map_key: false,
        }
    }
}

pub(super) struct Type<'a> {
    val: &'a Validation<'a>,
    field: &'a Value,
    signed: bool,
    wire: bool,
    nested: bool,
    map_key: bool,
}

impl Type<'_> {
    fn shape(&self) -> &Value {
        self.val.v.shape(target(self.field))
    }
    pub fn kind(&self) -> &str {
        if self.map_key {
            "string"
        } else {
            self.shape()["type"].as_str().unwrap_or_default()
        }
    }
    fn rule(&self, key: &str) -> &Value {
        self.field["traits"]
            .get(key)
            .unwrap_or(&self.shape()["traits"][key])
    }
    pub fn enum_pattern(&self) -> bool {
        model(self.kind()) && !self.rule("smithy.api#pattern").is_null()
    }
    fn lookaround(&self) -> Option<&str> {
        self.rule("smithy.api#pattern")
            .as_str()
            .filter(|s| ["(?=", "(?!", "(?<=", "(?<!"].iter().any(|p| s.contains(p)))
    }
    pub fn bounds(&self, json: bool) -> Vec<String> {
        let mut args = vec![];
        for (id, lo, hi) in [
            ("smithy.api#length", "min_length", "max_length"),
            ("smithy.api#range", "ge", "le"),
        ] {
            for (key, arg) in [("min", lo), ("max", hi)] {
                let value = &self.rule(id)[key];
                if value.is_number() {
                    args.push(format!("{arg}={}", self.val.fw.number(self.kind(), value)));
                }
            }
        }
        let pattern = self.rule("smithy.api#pattern");
        if pattern.is_string() && self.lookaround().is_none() {
            args.push(format!("pattern={pattern}"));
        }
        if json && self.val.strict && coercible(self.kind()) && !model(self.kind()) {
            args.push("strict=True".into());
        }
        if json && self.signed && matches!(self.kind(), "float" | "double") {
            args.push("allow_inf_nan=False".into());
        }
        args
    }
    pub fn shared(&self) -> String {
        self.render(false, false, false)
    }
    pub fn request(&self, json: bool, bound: bool) -> String {
        self.render(true, json, bound)
    }
    fn render(&self, request: bool, json: bool, bound: bool) -> String {
        let fw = &self.val.fw;
        let v = self.val.v;
        let shape = self.shape();
        let id = target(self.field);
        let child = |slot: &str| {
            let sub = Type {
                field: &shape[slot],
                val: self.val,
                signed: self.signed,
                wire: self.wire,
                nested: true,
                map_key: slot == "key",
            };
            let mut ty = sub.render(request, json, false);
            if !self.wire && slot != "key" && has(shape, "smithy.api#sparse") {
                ty.push_str(" | None");
            }
            ty
        };
        let name = match self.kind() {
            "list" | "set" => format!("{}[{}]", fw.builtin("list"), child("member")),
            "map" => {
                let key = child("key");
                let value = child("value");
                let d = fw.builtin("dict");
                if request && key.len() + value.len() > 60 {
                    format!("{d}[\n        {key},\n        {value}\n    ]")
                } else {
                    format!("{d}[{key}, {value}]")
                }
            }
            "timestamp" => {
                if !self.nested && self.rule("smithy.api#timestampFormat") == "epoch-seconds" {
                    fw.builtin("float")
                } else {
                    fw.get("datetime")
                }
            }
            "bigDecimal" => fw.get("Decimal"),
            _ if self.map_key => fw.builtin("str"),
            _ if id == "smithy.api#Unit" => "None".into(),
            _ if request && self.val.is_input(id) => self.val.input_type(id),
            _ => fw.builtin(&v.strategy.render_type(v.model, id, false)),
        };
        if !request {
            return name;
        }
        let mut annotations = Vec::new();
        let args = self.bounds(json);
        if !bound && !args.is_empty() {
            annotations.push(format!("{}({})", fw.get("Field"), args.join(", ")));
        }
        let module = &fw.validation;
        if let Some(re) = self.lookaround() {
            annotations.push(format!("{module}.python_pattern({})", Value::from(re)));
        }
        if self.enum_pattern() {
            annotations.push(format!(
                "{}(lambda value: {name}(value))",
                fw.get("AfterValidator")
            ));
        }
        if !self.rule("smithy.api#uniqueItems").is_null() {
            annotations.push(format!("{module}.unique_items"));
        }
        if self.signed && self.kind() == "document" {
            annotations.push(format!("{module}.document_numbers"));
        }
        if json && self.val.strict && self.kind() == "intEnum" {
            annotations.push(format!("{module}.strict_integer"));
        }
        if annotations.is_empty() {
            name
        } else if self.enum_pattern()
            || name.len() + annotations.iter().map(String::len).sum::<usize>() > 58
        {
            format!(
                "{}[\n        {name},\n        {}\n    ]",
                fw.get("Annotated"),
                annotations.join(",\n        ")
            )
        } else {
            format!(
                "{}[{name}, {}]",
                fw.get("Annotated"),
                annotations.join(", ")
            )
        }
    }
    pub fn body_type(&self, bound: bool, optional: bool) -> String {
        let suffix = if optional { " | None" } else { "" };
        let request = format!("{}{suffix}", self.request(true, bound));
        if !children(self.shape()).is_empty()
            && referenced(self.val.v, target(self.field))
                .iter()
                .any(|id| self.val.is_input(id))
        {
            let fw = &self.val.fw;
            format!(
                "{}[\n        {}{suffix},\n        {}.as_request({request})\n    ]",
                fw.get("Annotated"),
                self.shared(),
                fw.validation
            )
        } else {
            request
        }
    }
}
