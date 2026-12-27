use super::PROBLEM;
use crate::{View, name, namespace};
use serde_json::Value;
use std::collections::HashSet;

pub(super) struct Import<'a> {
    id: &'a str,
    pub name: String,
    pub alias: String,
    pub path: String,
}

crate::expose!(Import<'_> { name, alias, path });

fn root(v: &View<'_>, separator: &str) -> String {
    v.settings["http"]["rootNamespace"]
        .as_str()
        .unwrap_or("generated")
        .split('.')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(separator)
}

impl<'a> Import<'a> {
    pub fn problem(v: &View<'_>) -> Self {
        Self {
            id: "smithplates.codegen.http#HttpProblem",
            name: PROBLEM.into(),
            alias: PROBLEM.into(),
            path: format!("{}/smithplates/codegen/http/httpProblem", root(v, "/")),
        }
    }

    fn model(v: &View<'_>, id: &'a str) -> Self {
        let class = v.strategy.class(name(id));
        // TypeScript file stems use the same case as values, with keyword remapping
        // applied before the extension is added.
        let stem = v.strategy.member(name(id));
        let path = match v.settings["http"]["modelsPackageName"].as_str() {
            Some(package) => format!("{package}.{stem}"),
            None => {
                let sep = v.strategy.separator();
                [root(v, sep), v.strategy.package(namespace(id)), stem]
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join(sep)
            }
        };
        Self {
            id,
            name: class.clone(),
            alias: class,
            path,
        }
    }
}

pub(super) fn imports<'a>(
    v: &View<'_>,
    subject: &str,
    refs: Vec<&'a str>,
    locals: Option<HashSet<String>>,
) -> Vec<Import<'a>> {
    let mut seen = HashSet::new();
    let mut imports: Vec<_> = refs
        .into_iter()
        .filter(|&id| id != subject && seen.insert(id))
        .map(|id| Import::model(v, id))
        .collect();
    imports.sort_by(|a, b| a.path.cmp(&b.path));
    if let Some(mut occupied) = locals {
        // A replacement must also avoid the original names of later imports.
        let reserved: HashSet<_> = imports.iter().map(|i| i.name.clone()).collect();
        for item in &mut imports {
            if occupied.contains(&item.name) {
                loop {
                    item.alias.push_str("Shape");
                    if !occupied.contains(&item.alias) && !reserved.contains(&item.alias) {
                        break;
                    }
                }
            }
            occupied.insert(item.alias.clone());
        }
    }
    imports
}

enum Wrapper {
    List { sparse: bool },
    Map,
}

// Collections can contain a model whose import alias is chosen only after
// all local union variant names are known.
pub(super) struct MemberType<'a> {
    leaf: &'a str,
    wrappers: Vec<Wrapper>,
    scalar: Option<String>,
}

impl<'a> MemberType<'a> {
    pub fn resolve(
        v: &'a View<'_>,
        member: &'a Value,
        refs: &mut Vec<&'a str>,
    ) -> Result<Self, String> {
        let mut wrappers = Vec::new();
        let mut current = member;
        let mut visited = HashSet::new();
        let (leaf, scalar) = loop {
            let id = current["target"].as_str().ok_or("missing member target")?;
            let shape = v.shape(id);
            if id == "smithy.api#Unit" {
                break (id, Some("string".into()));
            }
            match shape["type"].as_str() {
                Some("structure" | "union" | "enum" | "intEnum") => {
                    refs.push(id);
                    break (id, None);
                }
                Some("list" | "set" | "map") => {
                    if !visited.insert(id) {
                        return Err(format!("cyclic collection type '{id}'"));
                    }
                    if shape["type"] == "map" {
                        let key = shape["key"]["target"]
                            .as_str()
                            .ok_or_else(|| format!("{id}: missing map key target"))?;
                        if !matches!(v.shape(key)["type"].as_str(), Some("string" | "enum")) {
                            return Err(format!("{id}: expected a string map key, got '{key}'"));
                        }
                        wrappers.push(Wrapper::Map);
                        current = &shape["value"];
                    } else {
                        let sparse = |s: &Value| s["traits"].get("smithy.api#sparse").is_some();
                        let sparse = sparse(shape)
                            || sparse(&shape["member"])
                            || (wrappers.is_empty() && sparse(member));
                        wrappers.push(Wrapper::List { sparse });
                        current = &shape["member"];
                    }
                }
                Some("timestamp") => {
                    // The HTTP format resolver applies only to direct fields.
                    let format = if wrappers.is_empty() {
                        member["traits"]
                            .get("smithy.api#timestampFormat")
                            .or_else(|| shape["traits"].get("smithy.api#timestampFormat"))
                    } else {
                        None
                    };
                    let ty = match format.map(Value::as_str) {
                        None | Some(Some("date-time" | "http-date")) => "string",
                        Some(Some("epoch-seconds")) => "number",
                        _ => return Err("unsupported @timestampFormat value".into()),
                    };
                    break (id, Some(ty.into()));
                }
                Some(
                    "string" | "boolean" | "byte" | "short" | "integer" | "long" | "float"
                    | "double" | "bigInteger" | "bigDecimal" | "blob" | "document",
                ) => {
                    break (id, Some(v.strategy.render_type(v.model, id, false)));
                }
                Some(other) => return Err(format!("unsupported {other} target '{id}'")),
                None => return Err(format!("undefined shape '{id}'")),
            }
        };
        Ok(Self {
            leaf,
            wrappers,
            scalar,
        })
    }

    pub fn render(self, v: &View<'_>, imports: &[Import<'_>], optional: bool) -> String {
        let mut ty = self.scalar.unwrap_or_else(|| {
            imports
                .iter()
                .find(|item| item.id == self.leaf)
                .map(|item| item.alias.clone())
                .unwrap_or_else(|| v.strategy.class(name(self.leaf)))
        });
        for wrapper in self.wrappers.into_iter().rev() {
            match wrapper {
                Wrapper::List { sparse } => {
                    if sparse {
                        ty.push_str(" | null");
                    }
                    ty.push_str("[]");
                }
                Wrapper::Map => ty = format!("Record<string, {ty}>"),
            }
        }
        if optional {
            ty.push_str(" | null");
        }
        ty
    }
}
