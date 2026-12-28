//! Python annotation view for service protocols. Parameter order, generated
//! columns, table relationships and projections come from the SQL extractor.
use super::{Data, Result, Term, Type, View};
use crate::sql_ir::{Aggregate, Column, Expression, Query, Schema, Select};
use crate::{
    name,
    sql_models::{Imports, SqlView, annotation, input_type, member_optional},
};
use std::collections::BTreeSet;
use std::rc::Rc;

pub(crate) struct Protocol {
    operations: Vec<Rc<Method>>,
    results: Vec<Rc<ResultModel>>,
    imports: Vec<Rc<Import>>,
    datetime: bool,
    decimal: bool,
    uuid: bool,
    uuid_module: String,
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
        (Protocol, "uuid_module") => field!(Protocol, Text, p, Data::text(p.uuid_module.as_str())),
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

pub(super) fn build(v: &super::Context<'_>) -> Result<Protocol> {
    let schema = v.sql.schema.ok_or("missing SQL schema for protocol")?;
    let v = &v.sql.view(v);
    let projections_by_shape = v.projections(schema)?;
    let selected = v.operations.iter().collect::<BTreeSet<_>>();
    let mut operations = vec![];
    let mut results = vec![];
    for op in &schema.services[v.service].operations {
        if !selected.contains(&op.id) {
            continue;
        }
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
                        parameter(v, table, column, &|_| false)
                    })
                    .collect::<Result<_>>()?
            }
            _ => v.shape(&op.input)["members"]
                .as_object()
                .into_iter()
                .flatten()
                .map(|(key, m)| {
                    Ok(Rc::new(Parameter {
                        name: key.clone(),
                        ty: input_type(
                            v,
                            v.shape(&op.input),
                            key,
                            m,
                            projections_by_shape.get(op.input.as_str()),
                        )?,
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
                        .map(|c| {
                            parameter(v, &from.id, c, &|alias| {
                                v.shape(&from.id)["members"].get(alias).is_some()
                            })
                        })
                        .collect::<Result<_>>()?;
                    for join in joins {
                        let (key, ty) = crate::sql_models::joined_field(v, join)?;
                        fields.push(Rc::new(Parameter { name: key, ty }));
                    }
                    response.push(class.clone());
                    fields
                }
                Some(Query::Select(select)) => {
                    response.push(format!("list[{class}]"));
                    projections(v, schema, select)?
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
            response.push(annotation(v, &op.output, member, false, &|_| false)?);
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
        .map(String::as_str);
    let imports = Imports::protocol(v, used)?;
    Ok(Protocol {
        operations,
        results,
        imports: imports
            .local
            .into_iter()
            .map(|(module, local)| {
                Rc::new(Import {
                    module,
                    grouped: local.class.is_none(),
                    names: local.class.into_iter().chain(local.models).collect(),
                })
            })
            .collect(),
        datetime: imports.datetime,
        decimal: imports.decimal,
        uuid: imports.uuid,
        uuid_module: imports.uuid_module,
    })
}

fn parameter(
    v: &SqlView<'_>,
    table: &str,
    col: &Column,
    shadowed: &dyn Fn(&str) -> bool,
) -> Result<Rc<Parameter>> {
    let optional = !col.required && !col.primary && col.generation.is_none();
    Ok(Rc::new(Parameter {
        name: col.member.clone(),
        ty: annotation(
            v,
            &col.target,
            &v.shape(table)["members"][&col.member],
            optional,
            shadowed,
        )?,
    }))
}

fn projections(v: &SqlView<'_>, schema: &Schema, select: &Select) -> Result<Vec<Rc<Parameter>>> {
    let names: BTreeSet<_> = select
        .projections
        .iter()
        .map(|p| p.alias.as_str())
        .collect();
    select
        .projections
        .iter()
        .map(|projection| {
            let ty = match &projection.expression {
                Expression::CountAll | Expression::Aggregate(Aggregate::Count, _) => "int".into(),
                Expression::Aggregate(Aggregate::Avg, _) => "float | None".into(),
                Expression::Column(c) | Expression::Aggregate(_, c) => {
                    let (table, col) = select.column(schema, c)?;
                    let member = &v.shape(table)["members"][&col.member];
                    let optional = matches!(projection.expression, Expression::Aggregate(..))
                        || member_optional(v.shape(table), member);
                    annotation(v, &col.target, member, optional, &|alias| {
                        names.contains(alias)
                    })?
                }
            };
            Ok(Rc::new(Parameter {
                name: projection.alias.clone(),
                ty,
            }))
        })
        .collect()
}
