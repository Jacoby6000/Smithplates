use crate::{View, name};
use serde_json::Value;

pub(super) fn members(shape: &Value) -> impl Iterator<Item = (&str, &Value)> {
    shape["members"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(k, v)| (k.as_str(), v))
}

pub(super) fn target(member: &Value) -> Result<&str, String> {
    member["target"]
        .as_str()
        .ok_or_else(|| "missing Smithy member target".to_owned())
}

const UUID: &str = "smithplates.codegen.sql#sqlUuid";
const AUTO_UUID: &str = "smithplates.codegen.sql#sqlAutoUuid";

pub(super) fn has(shape: &Value, key: &str) -> bool {
    !shape["traits"][key].is_null()
}

pub(super) fn required(member: &Value) -> bool {
    !member["traits"]["smithy.api#required"].is_null()
}

pub(super) fn variant(union: &str, member: &str) -> String {
    let mut suffix = member.to_owned();
    if let Some(first) = suffix.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    format!("{union}{suffix}")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Type {
    Scalar(&'static str),
    Model(String),
    List(Box<Type>),
    Map(Box<Type>),
    Optional(Box<Type>),
}

crate::expose!(self::Type {} computed { python: Text });

impl Type {
    pub fn json_member(v: &View<'_>, owner: &str, member: &Value) -> Result<Self, String> {
        if crate::sql_models::json_epoch_seconds(v, owner, member) {
            return Ok(Self::Scalar("EpochSeconds"));
        }
        let ty = Self::member(v, member)?;
        if let Self::Model(id) = ty.leaf()
            && matches!(v.shape(id)["type"].as_str(), Some("enum" | "intEnum"))
            && crate::namespace(id) != crate::namespace(v.service)
        {
            return Err(format!(
                "SQL JSON payload {owner} references enum {id} outside the service namespace"
            ));
        }
        Ok(ty)
    }

    pub fn member(v: &View<'_>, member: &Value) -> Result<Self, String> {
        let id = target(member)?;
        if id == "smithy.api#Unit" {
            return Ok(Self::Scalar("Unit"));
        }
        if id != "smithy.api#String" && (has(member, UUID) || has(member, AUTO_UUID)) {
            return Ok(Self::Model(id.to_owned()));
        }
        Self::resolve(v, id, member, &mut Vec::new())
    }

    fn resolve<'a>(
        v: &'a View<'_>,
        id: &'a str,
        member: &Value,
        path: &mut Vec<&'a str>,
    ) -> Result<Self, String> {
        let shape = v.shape(id);
        if has(shape, UUID) {
            return Ok(Self::Model(id.to_owned()));
        }
        let ty = shape["type"].as_str().unwrap_or_else(|| name(id));
        let primitive = match ty {
            "byte" | "short" | "integer" | "Integer" | "Byte" | "Short" => "Integer",
            "string" | "String" => "String",
            "boolean" | "Boolean" => "Boolean",
            "long" | "Long" => "Long",
            "bigInteger" | "BigInteger" => "BigInteger",
            "bigDecimal" | "BigDecimal" => "BigDecimal",
            "float" | "Float" => "Float",
            "double" | "Double" => "Double",
            "timestamp" | "Timestamp" => "Timestamp",
            "blob" | "Blob" => "Blob",
            "document" | "Document" => "Document",
            "list" | "map" => {
                if path.contains(&id) {
                    return Err(format!("recursive SQL collection: {id}"));
                }
                path.push(id);
                let child = if ty == "list" { "member" } else { "value" };
                let slot = &shape[child];
                let mut inner = Box::new(Self::resolve(v, target(slot)?, &Value::Null, path)?);
                if [shape, member, slot]
                    .iter()
                    .any(|s| has(s, "smithy.api#sparse"))
                {
                    inner = Box::new(Self::Optional(inner));
                }
                path.pop();
                return Ok(if ty == "list" {
                    Self::List(inner)
                } else {
                    Self::Map(inner)
                });
            }
            "structure" | "union" | "enum" | "intEnum" => return Ok(Self::Model(id.to_owned())),
            _ => return Err(format!("unsupported SQL type {id}")),
        };
        Ok(Self::Scalar(primitive))
    }

    pub fn leaf(&self) -> &Self {
        match self {
            Self::List(inner) | Self::Map(inner) | Self::Optional(inner) => inner.leaf(),
            _ => self,
        }
    }

    pub fn python(&self) -> String {
        match self {
            Self::List(inner) => format!("list[{}]", inner.python()),
            Self::Map(inner) => format!("dict[str, {}]", inner.python()),
            Self::Optional(inner) => format!("{} | None", inner.python()),
            Self::Model(id) => name(id).into(),
            Self::Scalar(ty) => match *ty {
                "String" => "str",
                "Integer" | "Long" | "BigInteger" => "int",
                "Float" | "Double" | "EpochSeconds" => "float",
                "BigDecimal" => "Decimal",
                "Blob" => "bytes",
                "Boolean" => "bool",
                "Timestamp" => "datetime",
                "Document" => "object",
                "Unit" => "None",
                other => other,
            }
            .into(),
        }
    }

    // Helper identities use SQL type names before Python type substitution.
    pub fn sql_name(&self) -> String {
        match self {
            Self::List(inner) => format!("List[{}]", inner.sql_name()),
            Self::Map(inner) => format!("Map[String, {}]", inner.sql_name()),
            Self::Optional(inner) => format!("Optional[{}]", inner.sql_name()),
            Self::Model(id) => name(id).into(),
            Self::Scalar(ty) => (*ty).into(),
        }
    }

    pub fn helper(&self) -> String {
        let sql = self.sql_name();
        match self {
            Self::List(_) | Self::Map(_) => {
                use std::fmt::Write;
                let mut key = String::from("collection_");
                for byte in sql.bytes() {
                    write!(key, "{byte:02x}").unwrap();
                }
                key
            }
            _ => sql,
        }
    }
}

#[derive(Clone)]
pub(super) struct Column {
    pub member: String,
    pub column: String,
    pub target: String,
    pub ty: Type,
    pub optional: bool,
    pub primary: bool,
    pub auto: bool,
    pub created: bool,
    pub updated: bool,
    pub json: bool,
    pub epoch: bool,
    pub enum_type: bool,
    pub foreign: Option<(String, Option<String>, bool)>,
    pub reader: &'static str,
}

crate::expose!(Column {
    member,
    ty,
    optional
});

impl Column {
    fn build(v: &View<'_>, field: &str, member: &Value) -> Result<Self, String> {
        let id = target(member)?;
        let shape = v.shape(id);
        let ty = Type::member(v, member)?;
        let traits = &member["traits"];
        let primary = !traits["smithplates.codegen.sql#sqlPrimaryKey"].is_null();
        let created = !traits["smithplates.codegen.sql#sqlCreatedTimestamp"].is_null();
        let updated = !traits["smithplates.codegen.sql#sqlUpdatedTimestamp"].is_null();
        let auto = created
            || updated
            || !traits["smithplates.codegen.sql#sqlAutoIncrement"].is_null()
            || !traits[AUTO_UUID].is_null();
        let json =
            !traits["smithplates.codegen.sql#sqlJson"].is_null() || ty == Type::Scalar("Document");
        if json
            && !(matches!(ty, Type::List(_) | Type::Map(_) | Type::Scalar("Document"))
                || matches!(shape["type"].as_str(), Some("structure" | "union")))
        {
            return Err(format!("invalid @sqlJson target {id} on {field}"));
        }
        let epoch = if ty == Type::Scalar("Timestamp") {
            match member["traits"]["smithy.api#timestampFormat"]
                .as_str()
                .or_else(|| shape["traits"]["smithy.api#timestampFormat"].as_str())
            {
                None | Some("date-time") => false,
                Some("epoch-seconds") => true,
                Some(format) => {
                    return Err(format!(
                        "unsupported SQL timestamp format {format} on {field}"
                    ));
                }
            }
        } else {
            false
        };
        let reader = match &ty {
            _ if json => "",
            Type::Scalar("Timestamp") if epoch => "epoch_seconds",
            Type::Model(_) if shape["type"] == "intEnum" => "int",
            Type::Model(_) if matches!(shape["type"].as_str(), Some("enum" | "string")) => "str",
            Type::Scalar("Integer" | "Long" | "BigInteger") => "int",
            Type::Scalar("Float" | "Double") => "float",
            Type::Scalar("BigDecimal") => "decimal",
            Type::Scalar("Timestamp") => "datetime",
            Type::Scalar("Blob") => "bytes",
            Type::Scalar("Boolean") => "bool",
            Type::Scalar("String") => "str",
            _ => return Err(format!("unsupported SQL column {field} of type {id}")),
        };
        let fk = &traits["smithplates.codegen.sql#sqlForeignKey"];
        Ok(Self {
            member: field.to_owned(),
            column: text(&traits["smithplates.codegen.sql#sqlColumn"]["name"])
                .unwrap_or(field)
                .into(),
            target: id.to_owned(),
            ty,
            primary,
            auto,
            created,
            updated,
            json,
            epoch,
            reader,
            optional: !primary && !auto && !required(member),
            enum_type: matches!(shape["type"].as_str(), Some("enum" | "intEnum")),
            foreign: text(&fk["references"]).map(|table| {
                (
                    table.to_owned(),
                    text(&fk["column"]).map(str::to_owned),
                    required(member),
                )
            }),
        })
    }

    pub fn timestamp_bind(&self, postgres: bool) -> Option<&'static str> {
        match self.reader {
            "epoch_seconds" => Some("epoch_seconds"),
            "datetime" if !postgres => Some("datetime"),
            _ => None,
        }
    }
}

fn text(value: &Value) -> Option<&str> {
    value.as_str().map(str::trim).filter(|s| !s.is_empty())
}

pub(super) struct Table {
    pub id: String,
    pub name: String,
    pub columns: Vec<Column>,
}

impl Table {
    pub fn load(v: &View<'_>, id: &str) -> Result<Self, String> {
        let shape = v.shape(id);
        let table = text(&shape["traits"]["smithplates.codegen.sql#sqlTable"]["name"])
            .ok_or_else(|| format!("missing @sqlTable name on {id}"))?;
        let mut fields = Vec::new();
        for (key, member) in members(shape) {
            let column = Column::build(v, key, member)?;
            let weight = member["traits"]["smithplates.codegen.sql#sqlColumnIndex"]["index"]
                .as_i64()
                .or_else(|| column.updated.then_some(i32::MAX as i64))
                .or_else(|| column.created.then_some(i32::MAX as i64 - 1));
            fields.push((weight, column));
        }
        fields.sort_by_key(|(weight, _)| *weight);
        if fields
            .windows(2)
            .any(|pair| pair[0].0.is_some() && pair[0].0 == pair[1].0)
        {
            return Err(format!("duplicate SQL column index on {id}"));
        }
        Ok(Self {
            id: id.into(),
            name: table.into(),
            columns: fields.into_iter().map(|(_, c)| c).collect(),
        })
    }

    pub fn keys(&self) -> impl Iterator<Item = &Column> {
        self.columns.iter().filter(|c| c.primary)
    }
}
