use super::{Module, Names, Value, View, fresh, has, members, name, variant};
use std::collections::{BTreeMap, BTreeSet};

/// Inline collections retain constraints on each element, key, and value.
pub(super) struct Member<'a> {
    pub id: &'a str,
    pub kind: &'a str,
    pub member: &'a Value,
    pub shape: &'a Value,
    nested: bool,
    children: Vec<Member<'a>>,
}

impl<'a> Member<'a> {
    pub fn new(v: &'a View<'_>, member: &'a Value) -> Result<Self, String> {
        Self::resolve(v, member, &mut Vec::new())
    }

    fn resolve(
        v: &'a View<'_>,
        member: &'a Value,
        stack: &mut Vec<&'a str>,
    ) -> Result<Self, String> {
        let id = member["target"]
            .as_str()
            .ok_or("missing Smithy member target")?;
        let shape = v.shape(id);
        let kind = shape["type"]
            .as_str()
            .ok_or_else(|| format!("missing Smithy shape {id}"))?;
        let kind = if id == "smithy.api#Unit" {
            "string"
        } else {
            kind
        };
        let slots: &[&str] = match kind {
            "list" | "set" => &["member"],
            "map" => &["key", "value"],
            _ => &[],
        };
        if stack.contains(&id) {
            return Err(format!("recursive inline collection {id}"));
        }
        stack.push(id);
        let mut children = Vec::new();
        for &slot in slots {
            let mut child = Self::resolve(v, &shape[slot], stack)?;
            // JSON map keys use the wire string and retain the key constraints.
            if slot == "key" {
                child.kind = "string";
            }
            children.push(child);
        }
        stack.pop();
        Ok(Self {
            id,
            kind,
            member,
            shape,
            nested: !stack.is_empty(),
            children,
        })
    }

    pub fn visit(&self, f: &mut impl FnMut(&Self)) {
        f(self);
        for child in &self.children {
            child.visit(f);
        }
    }

    pub fn model(&self) -> bool {
        matches!(self.kind, "structure" | "union" | "enum" | "intEnum")
    }

    fn rule(&self, key: &str) -> &Value {
        self.member["traits"]
            .get(key)
            .unwrap_or(&self.shape["traits"][key])
    }

    pub fn datetime(&self) -> bool {
        self.kind == "timestamp"
            && (self.nested || self.rule("smithy.api#timestampFormat") != "epoch-seconds")
    }

    fn strict(&self, validation: &Validation) -> bool {
        validation.strict
            && matches!(
                self.kind,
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

    fn constrained(&self, validation: &Validation, signed: bool) -> bool {
        self.strict(validation)
            || (signed && matches!(self.kind, "float" | "double" | "document"))
            || [
                "smithy.api#length",
                "smithy.api#range",
                "smithy.api#pattern",
                "smithy.api#uniqueItems",
            ]
            .iter()
            .any(|key| !self.rule(key).is_null())
    }
}

pub(super) struct Validation {
    pub extra: String,
    pub export: String,
    pub request: Names,
    signed: Names,
    strict: bool,
}

fn document(v: &View<'_>, op: &Value, input: &Value) -> bool {
    if input["type"] == "union" || members(input).next().is_none() {
        return has(op, "smithplates.codegen.http#websocket");
    }
    let single = members(input).count() == 1;
    !members(input).any(|(_, m)| {
        has(m, "smithy.api#httpHeader")
            || has(m, "smithy.api#httpLabel")
            || has(m, "smithy.api#httpQuery")
            || (single && has(m, "smithy.api#nestedProperties"))
            || (has(m, "smithy.api#httpPayload")
                && m["target"]
                    .as_str()
                    .is_some_and(|id| v.shape(id)["type"] == "blob"))
    })
}

impl Validation {
    pub fn signed_extras(&self, v: &View<'_>, id: &str) -> bool {
        self.signed.contains(id)
            && v.shape(id)["traits"]["smithplates.codegen.http#modelPolicy"]["unknownFields"]
                .as_str()
                .unwrap_or(&self.extra)
                == "allow"
    }

    pub fn new(v: &View<'_>) -> Result<Self, String> {
        let server = &v.settings["http"]["server"];
        let settings = &server["validation"];
        let mut val = Self {
            extra: settings["extra_fields"].as_str().unwrap_or("ignore").into(),
            strict: settings["strict"].as_bool().unwrap_or(true),
            request: BTreeSet::new(),
            signed: BTreeSet::new(),
            export: String::new(),
        };
        if server.is_null() && v.role != "server" && v.variant != "fastapi" {
            return Ok(val);
        }
        let mut reserved = Names::new();
        for id in v.models {
            let class = v.strategy.class(name(id));
            if v.shape(id)["type"] == "union" {
                reserved.extend(members(v.shape(id)).map(|(key, _)| variant(&class, key)));
            }
            reserved.insert(class);
        }
        val.export = fresh("_SmithplatesRequest".into(), &reserved);

        let mut documents = BTreeSet::new();
        let mut stack = Vec::new();
        // A service or tag filter cannot change the schema of a shared input.
        let services = crate::model::services(v.model, crate::model::HTTP)?;
        let operations = services
            .iter()
            .flat_map(|service| &service.operations)
            .chain(v.operations)
            .collect::<BTreeSet<_>>();
        for id in operations {
            let op = v.shape(id);
            let Some(input) = op["input"]["target"].as_str() else {
                continue;
            };
            if input == "smithy.api#Unit" {
                continue;
            }
            let shape = v.shape(input);
            if document(v, op, shape) {
                documents.insert(input);
            }
            let signed = members(shape).any(|(_, m)| has(m, "smithplates.codegen.http#signedBy"));
            stack.push((input, signed));
        }
        // Finish the signed closure first so unsigned uses cannot weaken it.
        stack.sort_by_key(|(_, signed)| *signed);
        let mut visited = BTreeSet::new();
        let mut request = BTreeSet::new();
        let mut parents: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        while let Some((id, signed)) = stack.pop() {
            if !visited.insert(id) {
                continue;
            }
            let shape = v.shape(id);
            if signed {
                val.signed.insert(id.to_owned());
            }
            let mut required = val.extra != "ignore" || val.signed_extras(v, id);
            for (_, m) in members(shape) {
                Member::new(v, m)?.visit(&mut |member| {
                    required |= member.constrained(&val, signed);
                    if matches!(member.kind, "structure" | "union") {
                        parents.entry(member.id).or_default().push(id);
                        stack.push((member.id, signed));
                    }
                });
            }
            if required {
                request.insert(id);
            }
        }
        let mut pending: Vec<_> = request.iter().copied().collect();
        while let Some(id) = pending.pop() {
            for &parent in parents.get(id).into_iter().flatten() {
                if request.insert(parent) {
                    pending.push(parent);
                }
            }
        }
        // Flat path/query/header bindings are validated in the route signature.
        val.request = request
            .into_iter()
            .filter(|id| documents.contains(id) || parents.contains_key(id))
            .map(str::to_owned)
            .collect();
        Ok(val)
    }
}

impl Module<'_> {
    pub(super) fn types(&self, member: &Member<'_>, optional: bool) -> (String, Option<String>) {
        let suffix = if optional { " | None" } else { "" };
        let shared = self.ty(member, false) + suffix;
        if !self.input() {
            return (shared, None);
        }
        let mut request = self.ty(member, true) + suffix;
        if !member.children.is_empty() {
            let mut nested = false;
            member.visit(&mut |m| nested |= self.validation.request.contains(m.id));
            if nested {
                // Mutable collections are invariant; substitute the schema only.
                request = format!(
                    "{}[\n        {shared},\n        {}.as_request({request})\n    ]",
                    self.fw("Annotated"),
                    self.validator
                );
            }
        }
        let changed = shared != request;
        (shared, changed.then_some(request))
    }

    fn ty(&self, m: &Member<'_>, request: bool) -> String {
        let ty = match m.kind {
            "list" | "set" => {
                let mut element = self.ty(&m.children[0], request);
                if !m.rule("smithy.api#sparse").is_null()
                    || has(&m.shape["member"], "smithy.api#sparse")
                {
                    element.push_str(" | None");
                }
                format!("list[{element}]")
            }
            "map" => {
                let key = self.ty(&m.children[0], request);
                let value = self.ty(&m.children[1], request);
                if request && key.len() + value.len() > 60 {
                    format!("dict[\n        {key},\n        {value}\n    ]")
                } else {
                    format!("dict[{key}, {value}]")
                }
            }
            "string" => self
                .v
                .strategy
                .render_type(self.v.model, "smithy.api#String", false),
            "timestamp" if m.datetime() => self.fw("datetime"),
            "timestamp" => "float".into(),
            "bigDecimal" => self.fw("Decimal"),
            _ if m.model() => {
                let local = self.aliases.get(m.id).unwrap_or(&self.class);
                if request && self.validation.request.contains(m.id) {
                    if m.id == self.id {
                        self.validation.export.clone()
                    } else {
                        self.request_aliases[local].clone()
                    }
                } else {
                    local.clone()
                }
            }
            _ => self.v.strategy.render_type(self.v.model, m.id, false),
        };
        if request { self.constrain(m, ty) } else { ty }
    }

    fn constrain(&self, m: &Member<'_>, ty: String) -> String {
        let mut args = Vec::new();
        for (key, lower, upper) in [
            ("smithy.api#length", "min_length", "max_length"),
            ("smithy.api#range", "ge", "le"),
        ] {
            for (bound, arg) in [("min", lower), ("max", upper)] {
                let value = &m.rule(key)[bound];
                if value.is_number() {
                    args.push(format!("{arg}={}", self.number(m.kind, value)));
                }
            }
        }
        let pattern = m.rule("smithy.api#pattern");
        let lookaround = pattern
            .as_str()
            .is_some_and(|p| ["(?=", "(?!", "(?<=", "(?<!"].iter().any(|s| p.contains(s)));
        if pattern.is_string() && !lookaround {
            args.push(format!("pattern={pattern}"));
        }
        let strict = m.strict(self.validation);
        if strict && !m.model() {
            args.push("strict=True".into());
        }
        let signed = self.validation.signed.contains(self.id);
        if signed && matches!(m.kind, "float" | "double") {
            args.push("allow_inf_nan=False".into());
        }

        let mut metadata = Vec::new();
        if !args.is_empty() {
            metadata.push(format!("{}({})", self.fw("Field"), args.join(", ")));
        }
        if lookaround {
            metadata.push(format!("{}.python_pattern({pattern})", self.validator));
        }
        let enum_pattern = m.model() && pattern.is_string();
        if enum_pattern {
            metadata.push(format!(
                "{}(lambda value: {ty}(value))",
                self.fw("AfterValidator")
            ));
        }
        if !m.rule("smithy.api#uniqueItems").is_null() {
            metadata.push(format!("{}.unique_items", self.validator));
        }
        if signed && m.kind == "document" {
            metadata.push(format!("{}.document_numbers", self.validator));
        }
        if strict && m.model() {
            metadata.push(format!("{}.strict_integer", self.validator));
        }
        if metadata.is_empty() {
            return ty;
        }
        let annotated = self.fw("Annotated");
        if enum_pattern || ty.len() + metadata.iter().map(String::len).sum::<usize>() > 58 {
            format!(
                "{annotated}[\n        {ty},\n        {}\n    ]",
                metadata.join(",\n        ")
            )
        } else {
            format!("{annotated}[{ty}, {}]", metadata.join(", "))
        }
    }
}
