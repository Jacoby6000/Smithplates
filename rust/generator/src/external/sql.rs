//! Python annotation view for service protocols. Parameter order, generated
//! columns, table relationships and projections come from the SQL extractor.
use super::{Data, Result, Term, Type, View};
use crate::sql_ir::{self, Aggregate, Cardinality, Column, Expression, Query, Schema, Select};
use crate::{model::Service, name, namespace};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

pub(crate) struct Protocol {
    operations: Vec<Rc<Method>>,
    results: Vec<Rc<ResultModel>>,
    imports: Vec<Rc<Import>>,
    datetime: bool,
    decimal: bool,
    uuid: bool,
}

pub(crate) struct Method {
    name: String,
    response: String,
    parameters: Vec<Rc<Parameter>>,
}

pub(crate) struct ResultModel {
    name: String,
    fields: Vec<Rc<Parameter>>,
}

pub(crate) struct Parameter {
    name: String,
    ty: String,
}

pub(crate) struct Import {
    module: String,
    names: BTreeSet<String>,
    grouped: bool,
}

pub(super) fn available(v: &View<'_>) -> bool {
    v.language == "python" && v.role == "sql"
}

pub(super) fn property(base: Term, key: &str) -> Result<Term> {
    use Type::*;
    macro_rules! field {
        ($variant:ident, $ty:expr, $item:ident, $expr:expr) => {
            base.map($ty, |d| {
                let Data::$variant($item) = d else {
                    unreachable!("checked SQL projection")
                };
                $expr
            })
        };
    }
    Ok(match (base.ty, key) {
        (Protocol, "operations") => field!(
            Protocol,
            List(&Method),
            p,
            Data::list(p.operations.iter().cloned().map(Data::Method))
        ),
        (Protocol, "results") => field!(
            Protocol,
            List(&ResultModel),
            p,
            Data::list(p.results.iter().cloned().map(Data::ResultModel))
        ),
        (Protocol, "imports") => field!(
            Protocol,
            List(&Import),
            p,
            Data::list(p.imports.iter().cloned().map(Data::Import))
        ),
        (Protocol, "datetime") => field!(Protocol, Bool, p, Data::Bool(p.datetime)),
        (Protocol, "decimal") => field!(Protocol, Bool, p, Data::Bool(p.decimal)),
        (Protocol, "uuid") => field!(Protocol, Bool, p, Data::Bool(p.uuid)),
        (Import, "grouped") => field!(Import, Bool, i, Data::Bool(i.grouped)),
        (Import, "module") => field!(Import, Text, i, Data::text(i.module.as_str())),
        (Import, "names") => field!(
            Import,
            List(&Text),
            i,
            Data::list(i.names.iter().map(|n| Data::text(n.as_str())))
        ),
        (Method, "name") => field!(Method, Text, m, Data::text(m.name.as_str())),
        (Method, "response") => field!(Method, Text, m, Data::text(m.response.as_str())),
        (Method, "parameters") => field!(
            Method,
            List(&Parameter),
            m,
            Data::list(m.parameters.iter().cloned().map(Data::Parameter))
        ),
        (ResultModel, "name") => field!(ResultModel, Text, r, Data::text(r.name.as_str())),
        (ResultModel, "fields") => field!(
            ResultModel,
            List(&Parameter),
            r,
            Data::list(r.fields.iter().cloned().map(Data::Parameter))
        ),
        (Parameter, "name") => field!(Parameter, Text, p, Data::text(p.name.as_str())),
        (Parameter, "ty") => field!(Parameter, Text, p, Data::text(p.ty.as_str())),
        (ty, _) => return Err(format!("no field `{key}` on {ty:?}")),
    })
}

pub(super) fn build(v: &View<'_>) -> Result<Protocol> {
    let selected = Service {
        id: v.service.into(),
        operations: v.operations.to_vec(),
    };
    let schema = sql_ir::extract(v.model, &[selected])?;
    let mut operations = vec![];
    let mut results = vec![];
    for op in &schema.services[v.service].operations {
        let query = schema.queries.get(&op.id);
        let parameters = match query {
            Some(q) if op.input == "smithplates.codegen.sql#DerivedStruct" => {
                let table = match q {
                    Query::Insert { table, .. }
                    | Query::Update { table, .. }
                    | Query::Delete { table, .. } => table,
                    Query::SelectOne { from, .. } => &from.id,
                    Query::Select(_) => {
                        return Err(format!("{}: select requires a concrete input", op.id));
                    }
                };
                q.bound_members()
                    .map(|member| {
                        let column = schema.tables[table]
                            .member(member)
                            .ok_or_else(|| format!("{table}: missing column {member}"))?;
                        Ok(parameter(v, table, column))
                    })
                    .collect::<Result<_>>()?
            }
            _ => v.shape(&op.input)["members"]
                .as_object()
                .into_iter()
                .flatten()
                .map(|(key, m)| {
                    let target = m["target"]
                        .as_str()
                        .ok_or_else(|| format!("{}: missing target for {key}", op.id))?;
                    let optional = m["traits"].get("smithy.api#required").is_none();
                    Ok(Rc::new(Parameter {
                        name: key.clone(),
                        ty: annotation(v, target, m, optional),
                    }))
                })
                .collect::<Result<_>>()?,
        };
        let mut response = vec![];
        if op.output == "smithplates.codegen.sql#DerivedStruct" {
            let class = format!("{}Result", name(&op.id));
            let fields = match query {
                Some(Query::SelectOne { from, joins, .. }) => {
                    let mut fields: Vec<_> = schema.tables[&from.id]
                        .columns
                        .iter()
                        .map(|c| parameter(v, &from.id, c))
                        .collect();
                    for join in joins {
                        let model = name(&join.table.id);
                        let key = v.strategy.member(model);
                        let (key, ty) =
                            match join.nested.ok_or("missing joined result cardinality")? {
                                Cardinality::Many => (plural(&key), format!("list[{model}]")),
                                Cardinality::Optional => (key, format!("{model} | None")),
                                Cardinality::One => (key, model.to_string()),
                            };
                        fields.push(Rc::new(Parameter { name: key, ty }));
                    }
                    response.push(class.clone());
                    fields
                }
                Some(Query::Select(select)) => {
                    response.push(format!("list[{class}]"));
                    projections(v, &schema, select)?
                }
                _ => return Err(format!("{}: no result projection", op.id)),
            };
            results.push(Rc::new(ResultModel {
                name: class,
                fields,
            }));
        } else if op.output != "smithy.api#Unit" {
            let member = match query {
                Some(Query::Insert {
                    table, returning, ..
                }) if returning.len() == 1 && v.shape(&op.output)["type"] != "structure" => {
                    &v.shape(table)["members"][&returning[0]]
                }
                _ => &serde_json::Value::Null,
            };
            response.push(annotation(v, &op.output, member, false));
        }
        if matches!(query, Some(Query::SelectOne { .. })) {
            response.push("None".into());
        } else {
            response.extend(op.errors.iter().map(|id| name(id).to_owned()));
        }
        operations.push(Rc::new(Method {
            name: v.strategy.function(name(&op.id)),
            parameters,
            response: if response.is_empty() {
                "None".into()
            } else {
                response.join(" | ")
            },
        }));
    }
    results.sort_by(|a, b| a.name.cmp(&b.name));
    let used = operations
        .iter()
        .flat_map(|m| m.parameters.iter().map(|p| &p.ty).chain([&m.response]))
        .chain(results.iter().flat_map(|m| m.fields.iter().map(|p| &p.ty)))
        .flat_map(|s| s.split(['[', ']', ',', ' ', '|']))
        .collect::<BTreeSet<_>>();
    let datetime = used.contains("datetime");
    let decimal = used.contains("Decimal");
    let uuid = used.contains("uuid.UUID");
    let mut imports = BTreeMap::new();
    for id in v.models.iter().map(String::as_str).chain(
        schema
            .tables
            .values()
            .flat_map(|table| table.columns.iter().map(|col| col.target.as_str())),
    ) {
        let class = name(id);
        if !used.contains(class) || namespace(id) == "smithy.api" {
            continue;
        }
        let grouped = !matches!(v.shape(id)["type"].as_str(), Some("enum" | "intEnum"));
        let module = if grouped {
            format!(
                "{}.models.{}_models",
                v.package,
                v.strategy.member(name(v.service))
            )
        } else {
            format!(
                "{}.{}",
                v.package,
                v.strategy.file(class).trim_end_matches(".py")
            )
        };
        imports
            .entry(module.clone())
            .or_insert_with(|| Import {
                module,
                grouped,
                names: BTreeSet::new(),
            })
            .names
            .insert(class.to_owned());
    }
    Ok(Protocol {
        operations,
        results,
        imports: imports.into_values().map(Rc::new).collect(),
        datetime,
        decimal,
        uuid,
    })
}

fn annotation(v: &View<'_>, id: &str, member: &serde_json::Value, optional: bool) -> String {
    if let Some(ty) = crate::sql_models::uuid_type(v, id, member) {
        format!("{ty}{}", if optional { " | None" } else { "" })
    } else {
        v.strategy.render_type(v.model, id, optional)
    }
}

fn parameter(v: &View<'_>, table: &str, col: &Column) -> Rc<Parameter> {
    let optional = !col.required && !col.primary && col.generation.is_none();
    Rc::new(Parameter {
        name: col.member.clone(),
        ty: annotation(
            v,
            &col.target,
            &v.shape(table)["members"][&col.member],
            optional,
        ),
    })
}

fn projections(v: &View<'_>, schema: &Schema, select: &Select) -> Result<Vec<Rc<Parameter>>> {
    select
        .projections
        .iter()
        .map(|projection| {
            let ty = match &projection.expression {
                Expression::CountAll | Expression::Aggregate(Aggregate::Count, _) => "int".into(),
                Expression::Aggregate(Aggregate::Avg, _) => "float | None".into(),
                Expression::Column(c) | Expression::Aggregate(_, c) => {
                    let (table, col) = std::iter::once(&select.from)
                        .chain(select.joins.iter().map(|j| &j.table))
                        .find(|t| t.alias == c.alias)
                        .and_then(|t| {
                            schema.tables[&t.id]
                                .columns
                                .iter()
                                .find(|x| x.name == c.column)
                                .map(|col| (&t.id, col))
                        })
                        .ok_or_else(|| format!("unknown column {}.{}", c.alias, c.column))?;
                    if matches!(projection.expression, Expression::Aggregate(..)) {
                        annotation(
                            v,
                            &col.target,
                            &v.shape(table)["members"][&col.member],
                            true,
                        )
                    } else {
                        parameter(v, table, col).ty.clone()
                    }
                }
            };
            Ok(Rc::new(Parameter {
                name: projection.alias.clone(),
                ty,
            }))
        })
        .collect()
}

fn plural(word: &str) -> String {
    if word.ends_with('s') {
        format!("{word}es")
    } else if let Some(stem) = word.strip_suffix('y')
        && !stem.is_empty()
        && !stem.ends_with(['a', 'e', 'i', 'o', 'u'])
    {
        format!("{stem}ies")
    } else {
        format!("{word}s")
    }
}
