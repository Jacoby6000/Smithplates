//! Jakarta Persistence mappings over the same physical columns used by migrations.
use crate::{
    Strategy,
    ddl::schema::{Column, ColumnType, Generation, Table},
    name, namespace,
};
use askama::Template;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Template)]
#[template(path = "jpa/entity.java.askama", escape = "none")]
pub(crate) struct Entity<'a> {
    pub id: &'a str,
    pub package: String,
    class: String,
    table: String,
    indexes: Vec<Index>,
    fields: Vec<Field>,
    keys: Vec<usize>,
    insert: Vec<Assignment>,
    update: Vec<Assignment>,
}

struct Index {
    name: String,
    column: String,
    unique: bool,
}

struct Field {
    name: String,
    accessor: String,
    ty: String,
    column: String,
    nullable: bool,
    primary: bool,
    generator: Option<&'static str>,
    insert_only: bool,
    length: Option<i32>,
    definition: Option<String>,
    enumeration: Option<Enumeration>,
    join: Option<Join>,
}

struct Join {
    unique: bool,
    referenced: String,
    read_only: bool,
}

struct Enumeration {
    integer: bool,
    variants: Vec<(String, String)>,
}

#[derive(Clone)]
struct Assignment {
    field: String,
    uuid: bool,
    epoch: bool,
}

fn identifier(value: &str) -> bool {
    value.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && value.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && value != "_"
}

// JSON string escapes emitted by serde_json are also Java string escapes.
fn literal(value: &str) -> String {
    Value::String(value.into()).to_string()
}

/// A Java type cannot also be a package prefix or hide a package used
/// to qualify a type in another source file in the same package.
#[derive(Default)]
pub(crate) struct Names {
    classes: BTreeSet<String>,
    packages: BTreeSet<String>,
    qualifiers: BTreeSet<String>,
}

impl Names {
    pub fn register(&mut self, entity: &Entity<'_>) -> Result<(), String> {
        let package = &entity.package;
        let class = format!("{package}.{}", entity.class);
        let mut prefix = package.as_str();
        loop {
            if self.classes.contains(prefix) {
                return Err(format!("Java class conflicts with package {prefix}"));
            }
            self.packages.insert(prefix.into());
            let Some((parent, _)) = prefix.rsplit_once('.') else {
                break;
            };
            prefix = parent;
        }
        if self.packages.contains(&class) {
            return Err(format!("Java class conflicts with package {class}"));
        }
        if self.qualifiers.contains(&class) {
            return Err(format!("Java class {class} shadows a foreign key package"));
        }
        self.classes.insert(class);
        let mut nested: BTreeSet<_> = entity
            .fields
            .iter()
            .filter(|f| f.enumeration.is_some())
            .map(|f| f.ty.clone())
            .collect();
        if entity.keys.len() > 1 {
            nested.insert(format!("{}Id", entity.class));
        }
        for field in entity.fields.iter().filter(|f| f.join.is_some()) {
            let Some((root, _)) = field.ty.split_once('.') else {
                continue;
            };
            let qualifier = format!("{package}.{root}");
            if nested.contains(root) || self.classes.contains(&qualifier) {
                return Err(format!(
                    "{}${}: Java type shadows foreign key package '{root}'",
                    entity.id, field.name
                ));
            }
            self.qualifiers.insert(qualifier);
        }
        Ok(())
    }
}

pub(crate) fn entities<'a>(
    model: &Value,
    tables: &'a [Table<'a>],
    strategy: &Strategy,
    package: impl Fn(&str) -> String,
    postgres: bool,
) -> Result<Vec<Entity<'a>>, String> {
    let catalog: BTreeMap<_, _> = tables.iter().map(|t| (t.id, t)).collect();
    let mut classes = BTreeSet::new();
    let mut result = vec![];
    for table in tables {
        let id = table.id;
        let class = strategy.class(name(id));
        let package_name = package(namespace(id));
        if !package_name.split('.').all(identifier)
            || strategy.package(&package_name) != package_name
            || package_name.split('.').next() == Some("java")
        {
            return Err(format!("{id}: invalid Java package '{package_name}'"));
        }
        if !identifier(&class) || !classes.insert(class.clone()) {
            return Err(format!(
                "{id}: invalid or duplicate JPA entity name '{class}'"
            ));
        }
        let mut entity = Entity {
            id,
            package: package_name,
            class,
            table: literal(table.name),
            indexes: vec![],
            fields: vec![],
            keys: vec![],
            insert: vec![],
            update: vec![],
        };
        let mut columns = BTreeSet::new();
        let mut names = BTreeSet::new();
        let composite = table.columns.iter().filter(|c| c.primary).count() > 1;
        for column in &table.columns {
            let member = column.member;
            if !columns.insert(column.name) {
                return Err(format!("{id}${member}: duplicate column '{}'", column.name));
            }
            if let Some(index) = &column.index {
                let prefix = if index.unique { "uidx" } else { "idx" };
                let default = format!("{prefix}_{}_{}", table.name, column.name);
                entity.indexes.push(Index {
                    name: literal(index.name.unwrap_or(&default)),
                    column: literal(column.name),
                    unique: index.unique,
                });
            }
            let field_name = strategy.member(member);
            let join = if let Some(fk) = &column.foreign {
                let target = catalog[fk.id];
                if !target.columns.iter().any(|c| {
                    c.name == fk.column
                        && (c.index.as_ref().is_some_and(|i| i.unique)
                            || (c.primary
                                && target.columns.iter().filter(|c| c.primary).count() == 1))
                }) {
                    return Err(format!(
                        "{id}${member}: {}.{} must reference a single primary or unique column",
                        fk.id, fk.column
                    ));
                }
                let ty = if fk.id == id {
                    entity.class.clone()
                } else {
                    format!(
                        "{}.{}",
                        package(namespace(fk.id)),
                        strategy.class(name(fk.id))
                    )
                };
                Some((
                    ty,
                    Join {
                        unique: column.index.as_ref().is_some_and(|i| i.unique),
                        referenced: literal(fk.column),
                        read_only: column.primary,
                    },
                ))
            } else {
                None
            };
            if column.primary || join.is_none() {
                let mut field = Field::new(field_name.clone(), column);
                field
                    .basic(model, strategy, column, postgres)
                    .map_err(|e| format!("{id}${member}: {e}"))?;
                if field.enumeration.is_some() && field.ty == entity.class {
                    return Err(format!(
                        "{id}${member}: nested enum conflicts with entity name"
                    ));
                }
                if column.primary {
                    if matches!(column.kind, ColumnType::Blob | ColumnType::Json)
                        || (composite
                            && matches!(
                                field.name.as_str(),
                                "clone"
                                    | "finalize"
                                    | "getClass"
                                    | "hashCode"
                                    | "notify"
                                    | "notifyAll"
                                    | "toString"
                                    | "wait"
                            ))
                    {
                        return Err(format!("{id}${member}: unsupported JPA key"));
                    }
                    entity.keys.push(entity.fields.len());
                }
                entity
                    .generated(model, column, composite, &mut field)
                    .map_err(|e| format!("{id}${member}: {e}"))?;
                entity.fields.push(field);
            }
            if let Some((ty, relation)) = join {
                if column.generation.is_some() {
                    return Err(format!(
                        "{id}${member}: generated foreign keys are unsupported"
                    ));
                }
                let name = if column.primary {
                    format!("{field_name}Reference")
                } else {
                    field_name
                };
                let mut field = Field::new(name, column);
                field.primary = false;
                field.ty = ty;
                field.join = Some(relation);
                entity.fields.push(field);
            }
        }
        for field in &entity.fields {
            if !identifier(&field.name) || !names.insert(&field.name) {
                return Err(format!(
                    "{id}: invalid or duplicate Java field '{}'",
                    field.name
                ));
            }
        }
        result.push(entity);
    }
    Ok(result)
}

impl Entity<'_> {
    pub fn source(&self) -> Result<String, String> {
        self.render().map_err(|e| format!("{}: {e}", self.id))
    }

    fn generated(
        &mut self,
        model: &Value,
        column: &Column<'_>,
        composite: bool,
        field: &mut Field,
    ) -> Result<(), String> {
        let Some(generation) = &column.generation else {
            return Ok(());
        };
        let traits = &model["shapes"][self.id]["members"][column.member]["traits"];
        let managed = [
            "sqlAutoUuid",
            "sqlAutoIncrement",
            "sqlCreatedTimestamp",
            "sqlUpdatedTimestamp",
        ];
        if managed
            .iter()
            .filter(|key| {
                traits
                    .get(format!("smithplates.codegen.sql#{key}"))
                    .is_some()
            })
            .count()
            > 1
        {
            return Err("conflicting generation traits".into());
        }
        match (generation, &column.kind) {
            (Generation::Increment, ColumnType::Integer) if field.primary && !composite => {
                field.generator = Some("IDENTITY");
            }
            (Generation::Uuid, ColumnType::Uuid) if field.primary && !composite => {
                field.generator = Some("UUID");
            }
            (Generation::Uuid, ColumnType::Uuid) if !field.primary => {
                field.insert_only = true;
                self.insert.push(Assignment {
                    field: field.name.clone(),
                    uuid: true,
                    epoch: false,
                });
            }
            (Generation::Timestamp, ColumnType::DateTime | ColumnType::EpochSeconds)
                if !field.primary =>
            {
                let assignment = Assignment {
                    field: field.name.clone(),
                    uuid: false,
                    epoch: matches!(column.kind, ColumnType::EpochSeconds),
                };
                if traits
                    .get("smithplates.codegen.sql#sqlUpdatedTimestamp")
                    .is_some()
                {
                    self.update.push(assignment.clone());
                } else {
                    field.insert_only = true;
                }
                self.insert.push(assignment);
            }
            _ => {
                return Err(
                    "invalid generated type or key; generated IDs require a single primary key"
                        .into(),
                );
            }
        }
        Ok(())
    }
}

impl Field {
    fn writable(&self) -> bool {
        !self.insert_only && !self.join.as_ref().is_some_and(|join| join.read_only)
    }

    fn new(mut name: String, column: &Column<'_>) -> Self {
        // A field can shadow a qualified name in annotation and callback expressions.
        if matches!(name.as_str(), "java" | "jakarta") {
            name.push('_');
        }
        let mut accessor = name.clone();
        if let Some(first) = accessor.get_mut(..1) {
            first.make_ascii_uppercase();
        }
        Self {
            name,
            accessor,
            ty: String::new(),
            column: literal(column.name),
            nullable: column.nullable,
            primary: column.primary,
            generator: None,
            insert_only: false,
            length: None,
            definition: None,
            enumeration: None,
            join: None,
        }
    }

    fn basic(
        &mut self,
        model: &Value,
        strategy: &Strategy,
        column: &Column<'_>,
        postgres: bool,
    ) -> Result<(), String> {
        use ColumnType::*;
        self.ty = match &column.kind {
            Text => "java.lang.String",
            Integer => "java.lang.Integer",
            BigInt => "java.lang.Long",
            DateTime => "java.time.Instant",
            EpochSeconds => "java.math.BigDecimal",
            Boolean => "java.lang.Boolean",
            Uuid => "java.util.UUID",
            Blob => "byte[]",
            // JPA does not apply AttributeConverters to primary keys.
            IntEnum { .. } if self.primary => "java.lang.Integer",
            Json => {
                self.definition = Some(literal(if postgres { "jsonb" } else { "text" }));
                "java.lang.String"
            }
            Varchar(n) => {
                if *n <= 0 {
                    return Err("expected a positive varchar length".into());
                }
                self.length = Some(*n);
                "java.lang.String"
            }
            StringEnum { id, .. } | IntEnum { id, .. } => {
                if postgres && let StringEnum { name, .. } = &column.kind {
                    self.definition = Some(literal(name));
                }
                let members = model["shapes"][id]["members"]
                    .as_object()
                    .ok_or("empty enum")?;
                let mut names = BTreeSet::new();
                let mut values = BTreeSet::new();
                let mut variants = vec![];
                for (key, member) in members {
                    let constant = strategy.constant(key);
                    let value = &member["traits"]["smithy.api#enumValue"];
                    let value = if matches!(column.kind, IntEnum { .. }) {
                        value.to_string()
                    } else {
                        literal(value.as_str().unwrap_or(key))
                    };
                    if !identifier(&constant)
                        || !names.insert(constant.clone())
                        || !values.insert(value.clone())
                    {
                        return Err(format!("invalid or duplicate Java enum variant {id}${key}"));
                    }
                    variants.push((constant, value));
                }
                if variants.is_empty() {
                    return Err(format!("empty enum {id}"));
                }
                self.enumeration = Some(Enumeration {
                    variants,
                    integer: matches!(column.kind, IntEnum { .. }),
                });
                self.ty = format!("{}Value", self.accessor);
                return Ok(());
            }
        }
        .into();
        Ok(())
    }
}
