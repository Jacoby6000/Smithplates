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
    imports: BTreeSet<String>,
    class: String,
    query_name: String,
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

fn sql_name(value: &str) -> String {
    if value.starts_with(['"', '`', '[']) {
        value.into()
    } else {
        value.to_ascii_lowercase()
    }
}

fn query_name(class: &str) -> String {
    // Jakarta Persistence 3.2 §4.4.1. Keep Java class and SQL table names intact.
    const RESERVED: &str = "ABS ALL AND ANY AS ASC AVG BETWEEN BIT_LENGTH BOTH BY CASE CEILING
        CHAR_LENGTH CHARACTER_LENGTH CLASS COALESCE CONCAT COUNT CURRENT_DATE CURRENT_TIME
        CURRENT_TIMESTAMP DELETE DESC DISTINCT ELSE EMPTY END ENTRY ESCAPE EXISTS EXP EXTRACT
        FALSE FETCH FIRST FLOOR FROM FUNCTION GROUP HAVING IN INDEX INNER IS JOIN KEY LEADING
        LAST LEFT LENGTH LIKE LOCAL LN LOCATE LOWER MAX MEMBER MIN MOD NEW NOT NULL NULLS
        NULLIF OBJECT OF ON OR ORDER OUTER POSITION POWER REPLACE RIGHT ROUND SELECT SET SIGN
        SIZE SOME SQRT SUBSTRING SUM THEN TRAILING TREAT TRIM TRUE TYPE UNKNOWN UPDATE UPPER
        VALUE WHEN WHERE";
    if RESERVED
        .split_ascii_whitespace()
        .any(|word| word.eq_ignore_ascii_case(class))
    {
        format!("{class}_")
    } else {
        class.into()
    }
}

/// A Java type cannot also be a package prefix in the same source tree.
#[derive(Default)]
pub(crate) struct Names {
    classes: BTreeSet<String>,
    packages: BTreeSet<String>,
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
            if nested.contains(&field.ty) {
                return Err(format!(
                    "{}${}: nested Java type shadows referenced entity '{}'",
                    entity.id, field.name, field.ty
                ));
            }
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
    let mut query_names = BTreeSet::new();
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
        let query_name = query_name(&class);
        if !identifier(&class) || !query_names.insert(query_name.clone()) {
            return Err(format!(
                "{id}: invalid or duplicate JPA entity name '{query_name}'"
            ));
        }
        let mut entity = Entity {
            id,
            package: package_name,
            imports: BTreeSet::new(),
            class,
            query_name,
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
            if !columns.insert(sql_name(column.name)) {
                return Err(format!("{id}${member}: duplicate column '{}'", column.name));
            }
            if let Some(index) = &column.index {
                entity.indexes.push(Index {
                    name: literal(&index.name(table, column)),
                    column: literal(column.name),
                    unique: index.unique,
                });
            }
            let field_name = strategy.member(member);
            let join = if let Some(fk) = &column.foreign {
                let target = catalog[fk.id];
                let key = sql_name(fk.column);
                let Some(referenced) = target.columns.iter().find(|c| {
                    sql_name(c.name) == key
                        && (c.primary || c.index.as_ref().is_some_and(|i| i.unique))
                }) else {
                    return Err(format!(
                        "{id}${member}: {}.{} must reference a single primary or unique column",
                        fk.id, fk.column
                    ));
                };
                if referenced.primary && target.columns.iter().filter(|c| c.primary).count() > 1 {
                    return Err(format!(
                        "{id}${member}: JPA cannot reference one component of the composite key on {}",
                        fk.id
                    ));
                }
                if postgres {
                    column.validate_postgres_reference(id, target.id, referenced)?;
                }
                let ty = strategy.class(name(fk.id));
                let target_package = package(namespace(fk.id));
                if target_package != entity.package {
                    entity.imports.insert(format!("{target_package}.{ty}"));
                }
                Some((
                    ty,
                    Join {
                        unique: column.index.as_ref().is_some_and(|i| i.unique),
                        referenced: literal(referenced.name),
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
                    if matches!(column.kind, ColumnType::Blob | ColumnType::Json | ColumnType::DateTime)
                        // BigDecimal record components compare scale as well as value.
                        || (composite && matches!(column.kind, ColumnType::EpochSeconds))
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
            (
                Generation::Timestamp { updated, .. },
                ColumnType::DateTime | ColumnType::EpochSeconds,
            ) if !field.primary => {
                let assignment = Assignment {
                    field: field.name.clone(),
                    uuid: false,
                    epoch: matches!(column.kind, ColumnType::EpochSeconds),
                };
                if *updated {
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
            IntEnum(_) if self.primary => "java.lang.Integer",
            StringEnum { name, .. } if self.primary => {
                self.definition = postgres.then(|| literal(name));
                "java.lang.String"
            }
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
            StringEnum { .. } | IntEnum(_) => {
                let id = column.type_target;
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
                    let value = if matches!(column.kind, IntEnum(_)) {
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
                    integer: matches!(column.kind, IntEnum(_)),
                });
                self.ty = format!("{}Value", self.accessor);
                return Ok(());
            }
        }
        .into();
        Ok(())
    }
}
