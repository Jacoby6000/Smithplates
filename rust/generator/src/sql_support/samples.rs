use super::{TABLE, lifecycle::Imports, uuid};
use crate::{name, sql_models::SqlView};
use serde_json::Value;

#[derive(Clone, Copy)]
pub(super) struct Field<'a> {
    pub name: &'a str,
    pub member: &'a Value,
    table: bool,
}

impl<'a> Field<'a> {
    pub fn target(self) -> &'a str {
        self.member["target"].as_str().unwrap_or_default()
    }

    pub fn column(self) -> &'a str {
        self.member["traits"]["smithplates.codegen.sql#sqlColumn"]["name"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(self.name)
    }

    pub fn primary(self) -> bool {
        !self.member["traits"]["smithplates.codegen.sql#sqlPrimaryKey"].is_null()
    }

    pub fn unique(self) -> bool {
        self.primary() || !self.member["traits"]["smithplates.codegen.sql#sqlUniqueIndex"].is_null()
    }

    pub fn timestamp(self) -> bool {
        let t = &self.member["traits"];
        !t["smithplates.codegen.sql#sqlCreatedTimestamp"].is_null()
            || !t["smithplates.codegen.sql#sqlUpdatedTimestamp"].is_null()
    }

    pub fn managed(self) -> bool {
        let t = &self.member["traits"];
        self.timestamp()
            || !t["smithplates.codegen.sql#sqlAutoUuid"].is_null()
            || !t["smithplates.codegen.sql#sqlAutoIncrement"].is_null()
    }

    pub fn optional(self) -> bool {
        self.member["traits"]["smithy.api#required"].is_null()
            && !(self.table && (self.primary() || self.managed()))
    }

    fn order(self) -> Option<i64> {
        let t = &self.member["traits"];
        t["smithplates.codegen.sql#sqlColumnIndex"]["index"]
            .as_i64()
            .or_else(|| {
                if !t["smithplates.codegen.sql#sqlUpdatedTimestamp"].is_null() {
                    Some(i32::MAX.into())
                } else if self.timestamp() {
                    Some((i32::MAX - 1).into())
                } else {
                    None
                }
            })
    }
}

pub(super) fn fields(shape: &Value) -> Vec<Field<'_>> {
    let table = !shape["traits"][TABLE].is_null();
    let mut fields: Vec<_> = shape["members"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(name, member)| Field {
            name,
            member,
            table,
        })
        .collect();
    if table {
        fields.sort_by_cached_key(|f| f.order());
    }
    fields
}

pub(super) fn enum_member(shape: &Value, index: usize) -> Result<(&str, &Value), String> {
    let mut variants: Vec<_> = shape["members"].as_object().into_iter().flatten().collect();
    variants.sort_unstable_by_key(|(k, _)| *k);
    let (key, member) = variants
        .get(index)
        .or_else(|| variants.first())
        .ok_or("empty SQL enum")?;
    Ok((key.as_str(), &member["traits"]["smithy.api#enumValue"]))
}

pub(super) fn suffix(seed: &str, updated: bool) -> String {
    if updated {
        format!("updated-{seed}")
    } else {
        seed.into()
    }
}

#[derive(Default)]
pub(super) struct Sample {
    pub arguments: Vec<String>,
    pub assertions: Vec<String>,
}

pub(super) fn sample(
    v: &SqlView<'_>,
    params: &[Field<'_>],
    updated: bool,
    imports: &mut Imports,
) -> Result<Sample, String> {
    let mut sampler = Sampler {
        v,
        updated,
        imports,
        stack: Vec::new(),
    };
    let fetched = if updated {
        "fetched_after_update"
    } else {
        "fetched"
    };
    let mut sample = Sample::default();
    for &param in params {
        let id = param.target();
        let shape = v.shape(id);
        let key = param.name;
        let path = format!("{fetched}.{key}");
        let expr = if param.optional() {
            "None".into()
        } else if crate::ddl::uuid_member(&v.model["shapes"], param.member) {
            sampler.literal(param.member, param.column())?
        } else {
            sampler.literal(param.member, key)?
        };
        sample.arguments.push(format!("{key}={expr}"));
        if shape["type"] == "structure" {
            for member in fields(shape) {
                let expected = sampler.member(id, member)?;
                sample
                    .assertions
                    .push(format!("assert {path}.{} == {expected}", member.name));
            }
        } else if expr == "None" && shape["type"] != "union" {
            sample.assertions.push(format!("assert {path} is None"));
        } else {
            sample.assertions.push(format!("assert {path} == {expr}"));
        }
    }
    Ok(sample)
}

struct Sampler<'a, 'b> {
    v: &'a SqlView<'a>,
    updated: bool,
    imports: &'b mut Imports,
    stack: Vec<String>,
}

impl Sampler<'_, '_> {
    fn member(&mut self, owner: &str, field: Field<'_>) -> Result<String, String> {
        if field.optional() && !self.updated {
            Ok("None".into())
        } else if crate::sql_models::json_epoch_seconds(self.v, owner, field.member) {
            Ok(if self.updated {
                "1704153600.0"
            } else {
                "1704067200.0"
            }
            .into())
        } else {
            self.literal(field.member, field.name)
        }
    }

    fn literal(&mut self, member: &Value, seed: &str) -> Result<String, String> {
        let id = member["target"].as_str().unwrap_or_default();
        if id == "smithy.api#Unit" {
            return Ok("None".into());
        }
        if self.stack.iter().any(|seen| seen == id) {
            return Err(format!("recursive SQL integration test sample: {id}"));
        }
        self.stack.push(id.into());
        let shape = self.v.shape(id);
        let class = name(id);
        let suffix = suffix(seed, self.updated);
        let number = if self.updated { "7.0" } else { "3.5" };
        let value = match shape["type"].as_str().unwrap_or_default() {
            "string" if crate::ddl::uuid_member(&self.v.model["shapes"], member) => {
                format!(
                    "{}(\"{}\")",
                    self.imports.uuid_type(self.v),
                    uuid::sample(&suffix)
                )
            }
            "string" if seed == "id" || seed.ends_with("_id") => {
                format!("\"{}\"", uuid::sample(&suffix))
            }
            "string" => format!("\"integration-{suffix}\""),
            "byte" | "short" | "integer" | "long" | "bigInteger" => {
                if self.updated { "84" } else { "42" }.into()
            }
            "float" | "double" => number.into(),
            "boolean" => "True".into(),
            "blob" => format!("b\"integration-{suffix}\""),
            "document" => r#"{"integration": True}"#.into(),
            "bigDecimal" => {
                self.imports
                    .extra
                    .insert("from decimal import Decimal".into());
                format!("Decimal(\"{number}\")")
            }
            "timestamp" => {
                self.imports
                    .extra
                    .insert("from datetime import datetime, timezone".into());
                let day = if self.updated { 2 } else { 1 };
                format!("datetime(2024, 1, {day}, tzinfo=timezone.utc)")
            }
            "enum" | "intEnum" => {
                self.imports.enums.insert(class.into());
                format!("{class}.{}", enum_member(shape, 0)?.0)
            }
            "structure" => {
                self.imports.models.insert(class.into());
                let mut args = Vec::new();
                for field in fields(shape) {
                    args.push(format!("{}={}", field.name, self.member(id, field)?));
                }
                format!("{class}({})", args.join(", "))
            }
            "union" => {
                let field = fields(shape)
                    .into_iter()
                    .next()
                    .ok_or_else(|| format!("empty SQL union: {id}"))?;
                let mut variant = field.name.to_owned();
                if let Some(first) = variant.get_mut(..1) {
                    first.make_ascii_uppercase();
                }
                self.imports.models.insert(class.into());
                self.imports.models.insert(format!("{class}{variant}"));
                let inner = self.literal(field.member, field.name)?;
                format!("{class}{variant}({}={inner})", field.name)
            }
            "list" => {
                let inner = self.literal(&shape["member"], seed)?;
                format!("[{inner}]")
            }
            "map" => {
                let inner = self.literal(&shape["value"], seed)?;
                let key = if crate::ddl::uuid_member(&self.v.model["shapes"], &shape["key"]) {
                    self.literal(&shape["key"], "key")?
                } else {
                    "\"integration-key\"".into()
                };
                format!("{{{key}: {inner}}}")
            }
            _ => return Err(format!("unsupported integration test sample type: {id}")),
        };
        self.stack.pop();
        Ok(value)
    }
}
