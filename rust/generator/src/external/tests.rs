use super::{Programs, inspect};
use crate::{Strategy, View};
use serde_json::{Value, json};
use std::{fs, path::Path};

fn render(v: &View<'_>, root: &Path) -> super::Result<String> {
    let mut programs = Programs::default();
    let sql;
    if v.role == "sql" {
        let selected = crate::model::Service {
            id: v.service.into(),
            operations: v.operations.to_vec(),
        };
        let (schema, ddl) = crate::sql_ir::extract_with_ddl(v.model, &[selected])?;
        sql = schema;
        programs.sql.schema = Some(&sql);
        programs.sql.sources = ddl.sources;
    }
    programs.render(v, root)
}

fn example(run: impl FnOnce(View<'_>, &Path)) {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let model = json!({"shapes":{
        "demo#Catalog":{"type":"service","version":"1.0","traits":{"demo#custom":{"prefix":"greeting","enabled":true}}},
        "demo#GetItem":{"type":"operation","input":{"target":"demo#Item"},"traits":{"smithy.api#tags":["shop"]}},
        "demo#Item":{"type":"structure","members":{
            "async":{"target":"smithy.api#String","traits":{"smithy.api#jsonName":"display-name"}},
            "itemId":{"target":"smithy.api#String","traits":{"smithy.api#required":{}}}
        }},
        "smithy.api#String":{"type":"string"}
    }});
    let strategy = Strategy::new("rust").unwrap();
    run(
        View {
            model: &model,
            language: "rust",
            service: "demo#Catalog",
            operations: &["demo#GetItem".into()],
            models: &["demo#Item".into()],
            subject: None,
            tag: None,
            role: "client",
            variant: "reqwest",
            template: "client.txt",
            id: "custom.catalog",
            package: "catalog",
            strategy: &strategy,
            settings: &json!({"enableExternalTemplates":true}),
            output: &Value::Null,
            root: &root,
        },
        &root,
    );
}

#[test]
fn reuse_binds_each_job_and_rechecks_different_schemas_and_directories() {
    example(|mut v, root| {
        let mut programs = Programs::default();
        fs::write(
            root.join(v.template),
            "{{ package }}:{{ model.name }}:{{ operations.len() }}",
        )
        .unwrap();
        v.subject = Some("demo#Item");
        assert_eq!(programs.render(&v, root).unwrap(), "catalog:Item:1");
        v.subject = Some("demo#Catalog");
        v.package = "second";
        v.operations = &[];
        assert_eq!(programs.render(&v, root).unwrap(), "second:Catalog:0");
        v.subject = Some("demo#GetItem");
        assert!(
            programs
                .render(&v, root)
                .unwrap_err()
                .contains("Operation binding")
        );
        v.subject = None;
        assert!(
            programs
                .render(&v, root)
                .unwrap_err()
                .contains("requires a single")
        );
        v.subject = Some("demo#Item");
        let other = root.join("other");
        fs::create_dir(&other).unwrap();
        fs::write(other.join(v.template), "{{ model.kind }}").unwrap();
        assert_eq!(programs.render(&v, &other).unwrap(), "structure");
    });
}

#[test]
fn scope_options_and_relative_includes() {
    example(|v, root| {
        fs::create_dir(root.join("parts")).unwrap();
        fs::write(root.join(v.template), concat!(
            "{# comment #}{{ crate::quote(&service.id) }}:",
            "{% if let Some(version) = service.version %}{{ version }}{% else %}?{% endif %}",
            "{% for op in operations %}{% include \"parts/op.txt\" %}{% endfor %}",
            "{% if tag.is_some() %}bad{% else if !operations.is_empty() && operations.len() == 1 %}ok{% endif %}"
        )).unwrap();
        fs::write(
            root.join("parts/op.txt"),
            concat!(
                " {{ function(op.name) }} ",
                "{% if let Some(input) = op.input %}",
                "{% for field in input.fields %}{% include \"field.txt\" %}{% endfor %}",
                "{% endif %}{% for err in op.errors %}{{ err.id }}{% else %}: {% endfor %}"
            ),
        )
        .unwrap();
        let field = root.join("parts/field.txt");
        fs::write(&field, concat!(
            "{% let ty = field.ty %}{{ loop.index }}.{{ field.name }}({{ field.wire }}):{{ ty }}",
            "{% if !loop.last %}, {% endif %}"
        )).unwrap();
        assert_eq!(
            render(&v, root).unwrap(),
            "\"demo#Catalog\":1.0 get_item 1.async_(display-name):Option<String>, 2.item_id(itemId):String: ok"
        );
        fs::write(&field, "{{ loop.index0 }}").unwrap();
        assert_eq!(
            render(&v, root).unwrap(),
            "\"demo#Catalog\":1.0 get_item 01: ok"
        );
    });
}

#[test]
fn checks_every_branch_before_rendering() {
    example(|v, root| {
        for (src, message) in [
            (
                "{% if false %}{{ service.fields }}{% endif %}",
                "no field `fields` on Service",
            ),
            (
                "{% if true %}a{% else if false %}{{ model.name }}{% endif %}",
                "binding",
            ),
            (
                "{% if true %}a{% else %}{{ service.version.name }}{% endif %}",
                "Optional",
            ),
            (
                "{% for op in operations %}{% else %}{{ op.id }}{% endfor %}",
                "unknown template variable",
            ),
            (
                "{% for op in operations %}{% for e in op.errors %}{{ e.operations }}{% endfor %}{% endfor %}",
                "on Model",
            ),
            (
                "{% if false && service.id %}bad{% endif %}",
                "expected Bool",
            ),
            (
                "{% if let Some(id) = service.name %}bad{% endif %}",
                "expected Optional",
            ),
            (
                "{% for ch in service.name %}bad{% endfor %}",
                "expected List",
            ),
            (
                "{% if tag.is_none() %}{% let local = id %}{% endif %}{{ local }}",
                "unknown template variable",
            ),
            ("{{ render_type(service.id) }}", "expected 2 arguments"),
            (
                "{{ render_type(service.id, service.name) }}",
                "expected Bool",
            ),
            ("{{ quote(service.version) }}", "expected Text"),
            ("{{ service.version.unwrap() }}", "no method"),
            ("{{ service.version }}", "cannot print"),
            ("{{ std::env::var(\"HOME\") }}", "only named"),
            ("{{ include_str!(\"file\") }}", "unsupported expression"),
            (
                "{% macro unused() %}{{ unknown }}{% endmacro %}",
                "unsupported tag",
            ),
            ("<% val ignored = 1 %>", "Scala SSP"),
        ] {
            fs::write(root.join(v.template), src).unwrap();
            let error = render(&v, root).unwrap_err();
            assert!(
                error.contains("client.txt:1:") && error.contains(message),
                "{src}: {error}"
            );
        }
    });
}

#[test]
fn included_errors_use_fragment_coordinates_and_recover_after_edit() {
    example(|v, root| {
        fs::write(
            root.join(v.template),
            "first\n{% if service.version.is_none() %}{% include \"header.txt\" %}{% endif %}",
        )
        .unwrap();
        let header = root.join("header.txt");
        assert!(render(&v, root).unwrap_err().contains("header.txt"));
        fs::write(&header, "a\né {{ crate::quote(42) }}").unwrap();
        let error = render(&v, root).unwrap_err();
        assert!(
            error.contains("header.txt:2:19:")
                && error.contains("expected Text, got Int")
                && error.contains("client.txt:2:"),
            "{error}"
        );
        fs::write(&header, "{{ unmatched").unwrap();
        assert!(render(&v, root).unwrap_err().contains("header.txt:1:"));
        fs::write(&header, "corrected").unwrap();
        assert_eq!(render(&v, root).unwrap(), "first\n");
    });
}

#[test]
fn includes_cannot_escape_or_recurse() {
    example(|v, root| {
        for name in [
            "../secret",
            "/tmp/secret",
            "dir/../../secret",
            "C:/private",
            "./file",
            "client.txt",
        ] {
            fs::write(root.join(v.template), format!("{{% include \"{name}\" %}}")).unwrap();
            let err = render(&v, root).unwrap_err();
            assert!(
                err.contains("unsafe relative") || err.contains("include cycle"),
                "{err}"
            );
        }
        for i in 0..16 {
            let here = if i == 0 {
                v.template.into()
            } else {
                format!("{i}.txt")
            };
            fs::write(
                root.join(here),
                format!("{{% include \"{}.txt\" %}}", i + 1),
            )
            .unwrap();
        }
        fs::write(root.join("16.txt"), "end").unwrap();
        assert!(render(&v, root).unwrap_err().contains("depth"));
    });
}

#[test]
fn traits_bindings_and_whitespace() {
    example(|mut v, root| {
        v.subject = Some("demo#Item");
        fs::write(
            root.join(v.template),
            concat!(
                "{% let found = service.has_trait(\"demo#custom\") %}",
                "{% if found %}{% if let Some(node) = service.get_trait(\"demo#custom\") %}",
                "{% if let Some(prefix) = node.get(\"prefix\") %}{{ prefix.json }}{% endif %}",
                "{% endif %}{% endif %}",
                "   {{- model.id -}}   {{ subject.kind }}\n",
                "{% raw %}{{ no_interpolation }}{% endraw %}\n"
            ),
        )
        .unwrap();
        assert_eq!(
            render(&v, root).unwrap(),
            "\"greeting\"demo#Itemstructure\n{{ no_interpolation }}\n"
        );
        assert_eq!(
            inspect(&v, &Default::default()).unwrap()["values"]["model"]["fields"][0]["ty"],
            "Option<String>"
        );
        v.subject = Some("demo#GetItem");
        assert!(render(&v, root).unwrap_err().contains("Operation binding"));
    });
}

#[test]
fn explicit_opt_in_precedes_any_file_read() {
    example(|v, root| {
        for settings in [
            json!({}),
            json!({"enableExternalTemplates":false}),
            json!({"enableExternalTemplates":"true"}),
        ] {
            let v = View {
                settings: &settings,
                ..v
            };
            assert!(
                render(&v, root)
                    .unwrap_err()
                    .contains("enableExternalTemplates")
            );
        }
    });
}

#[test]
fn enum_and_union_values_do_not_inherit_structure_optionality() {
    example(|v, root| {
        let mut model = v.model.clone();
        model["shapes"]["demo#Color"] = json!({"type":"enum","members":{
            "red":{"target":"smithy.api#Unit","traits":{"smithy.api#enumValue":"r"}},
            "blue":{"target":"smithy.api#Unit"}
        }});
        model["shapes"]["demo#Message"] = json!({"type":"union","members":{
            "byName":{"target":"smithy.api#String"}
        }});
        model["shapes"]["demo#Catalog"]["traits"]["demo#custom"]["items"] =
            json!([1, "two", false]);
        let models = ["demo#Color".into(), "demo#Message".into()];
        let v = View {
            model: &model,
            models: &models,
            ..v
        };
        fs::write(
            root.join(v.template),
            concat!(
                "{% for m in models %}{% for f in m.fields %}",
                "{{ f.name }}/{{ f.wire }}/{{ f.ty }}/{{ f.optional }} ",
                "{% endfor %}{% endfor %}",
                "{% if let Some(custom) = service.get_trait(\"demo#custom\") %}",
                "{% if let Some(node) = custom.get(\"items\") %}",
                "{% if let Some(items) = node.as_array() %}",
                "{% for item in items %}{{ item.json }}{% endfor %}",
                "{% endif %}{% endif %}{% endif %}"
            ),
        )
        .unwrap();
        assert_eq!(
            render(&v, root).unwrap(),
            "Blue/blue/String/false Red/r/String/false ByName/byName/String/false 1\"two\"false"
        );
    });
}

#[test]
fn repeated_includes_share_checked_code_until_a_local_changes() {
    example(|v, root| {
        fs::write(root.join("nested.txt"), "{% include \"name.txt\" %}").unwrap();
        fs::write(root.join("name.txt"), "{{ item }}|").unwrap();
        fs::write(
            root.join(v.template),
            concat!(
                "{% let item = service.name %}",
                "{% include \"nested.txt\" %}{% include \"nested.txt\" %}",
                "{% let item = package %}",
                "{% include \"nested.txt\" %}{% include \"nested.txt\" %}",
            ),
        )
        .unwrap();
        let mut programs = Programs::default();
        assert_eq!(
            programs.render(&v, root).unwrap(),
            "Catalog|Catalog|catalog|catalog|"
        );
        let steps = &programs.deck.as_ref().unwrap().block;
        let include = |index: usize| match &steps[index] {
            super::Step::Include(_, body) => body,
            _ => panic!("expected include at {index}"),
        };
        assert!(std::rc::Rc::ptr_eq(include(1), include(2)));
        assert!(!std::rc::Rc::ptr_eq(include(2), include(4)));
        assert!(std::rc::Rc::ptr_eq(include(4), include(5)));
    });
}

#[test]
fn repeated_includes_charge_nested_sources_and_report_the_failing_site() {
    example(|v, root| {
        let source = concat!(
            "{% if false %}{% include \"nested.txt\" %}\n",
            "{% include \"nested.txt\" %}{% endif %}"
        );
        let nested = "first\n{% include \"leaf.txt\" %}";
        fs::write(root.join(v.template), source).unwrap();
        fs::write(root.join("nested.txt"), nested).unwrap();
        let leaf = root.join("leaf.txt");
        let available = (4 * 1024 * 1024 - source.len() - 256) / 2 - nested.len() - 512;
        fs::write(&leaf, "x".repeat(available)).unwrap();
        assert_eq!(render(&v, root).unwrap(), "");
        fs::write(&leaf, "x".repeat(available + 1)).unwrap();
        let error = render(&v, root).unwrap_err();
        assert!(
            error.contains("expanded template source exceeds 4 MiB")
                && error.contains("nested.txt:2:")
                && error.contains("client.txt:2:"),
            "{error}"
        );
    });
}

#[test]
fn lexical_includes_are_checked_in_each_scope() {
    example(|v, root| {
        fs::write(root.join("fragment.txt"), "{{ item.fields.len() }}").unwrap();
        fs::write(root.join(v.template), concat!(
            "{% for item in models %}{% include \"fragment.txt\" %}{% endfor %}",
            "{% if false %}{% for item in operations %}{% include \"fragment.txt\" %}{% endfor %}{% endif %}",
        )).unwrap();
        let error = render(&v, root).unwrap_err();
        assert!(
            error.contains("fragment.txt:1:9:") && error.contains("on Operation"),
            "{error}"
        );
        fs::write(
            root.join(v.template),
            concat!(
                "{% if false %}{% for item in models %}{% include \"fragment.txt\" %}",
                "{% let item = service %}{% include \"fragment.txt\" %}{% endfor %}{% endif %}",
            ),
        )
        .unwrap();
        let error = render(&v, root).unwrap_err();
        assert!(
            error.contains("fragment.txt:1:9:") && error.contains("on Service"),
            "{error}"
        );
        fs::write(
            root.join(v.template),
            "{% include \"nested.txt\" %}{{ local }}",
        )
        .unwrap();
        fs::write(root.join("nested.txt"), "{% let local = service.name %}").unwrap();
        assert!(
            render(&v, root)
                .unwrap_err()
                .contains("unknown template variable `local`")
        );
    });
}

#[test]
fn uuid_imports_and_sparse_collections_match_both_protocols_and_drivers() {
    example(|v, _| {
        let model = json!({"smithy":"2.0","shapes":{
            "demo#Catalog":{"type":"service","version":"1","traits":{"smithplates.codegen.sql#sqlService":{}}},
            "demo#Add":{"type":"operation","traits":{"smithplates.codegen.sql#sqlDeriveInsert":{"targetTable":"demo#Entry"}},
                "input":{"target":"smithplates.codegen.sql#DerivedStruct"},"output":{"target":"demo#Created"}},
            "demo#Created":{"type":"structure","members":{"id":{"target":"smithy.api#String","traits":{"smithy.api#required":{}}}}},
            "demo#Entry":{"type":"structure","traits":{"smithplates.codegen.sql#sqlTable":{"name":"entries"}},
                "members":{
                    "id":{"target":"smithy.api#String","traits":{"smithplates.codegen.sql#sqlPrimaryKey":{},"smithplates.codegen.sql#sqlAutoUuid":{}}},
                    "owner":{"target":"demo#uuid"},
                    "token":{"target":"smithy.api#String","traits":{"smithplates.codegen.sql#sqlUuid":{}}},
                    "contacts":{"target":"demo#Contacts","traits":{"smithplates.codegen.sql#sqlJson":{},"smithy.api#required":{}}},
                    "dense":{"target":"demo#Dense","traits":{"smithplates.codegen.sql#sqlJson":{}}},
                    "lookup":{"target":"demo#Lookup","traits":{"smithplates.codegen.sql#sqlJson":{}}}
                }},
            "demo#uuid":{"type":"string","traits":{"smithplates.codegen.sql#sqlUuid":{}}},
            "demo#ContactId":{"type":"string","traits":{"smithplates.codegen.sql#sqlUuid":{}}},
            "demo#Contacts":{"type":"list","traits":{"smithy.api#sparse":{}},"member":{"target":"demo#ContactId"}},
            "demo#Dense":{"type":"list","member":{"target":"demo#ContactId"}},
            "demo#Lookup":{"type":"map","traits":{"smithy.api#sparse":{}},"key":{"target":"smithy.api#String"},"value":{"target":"demo#Contacts"}},
            "smithy.api#String":{"type":"string"}
        }});
        let strategy = Strategy::new("python").unwrap();
        let operations = ["demo#Add".to_string()];
        let mut v = View {
            model: &model,
            language: "python",
            strategy: &strategy,
            role: "sql",
            operations: &operations,
            models: &[],
            template: "service_protocol.askama",
            ..v
        };
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("templates/external/sql-additional-templates-override");
        let custom = render(&v, &root.canonicalize().unwrap()).unwrap();
        let mut cache = crate::sql_models::Cache::new(&model);
        let sql = crate::sql_ir::extract(&model, &[]).unwrap();
        let mut programs = Programs::default();
        v.template = "models/models.ssp";
        let models = cache.render(&v, &mut programs, &sql).unwrap();
        assert!(models.contains("uuid = uuid_.UUID"));
        assert!(models.contains("id: uuid_.UUID"));
        v.template = "service_protocol.ssp";
        let bundled = cache.render(&v, &mut programs, &sql).unwrap();
        for text in [&custom, &bundled, &models] {
            assert!(text.contains("import uuid as uuid_"));
            assert!(text.contains("contacts: list[ContactId | None]"));
            assert!(text.contains("lookup: dict[str, list[ContactId | None] | None] | None"));
            assert!(text.contains("dense: list[ContactId] | None"));
            assert!(text.contains("token: uuid_.UUID | None"));
        }
        for text in [custom, bundled] {
            assert!(text.contains("    ContactId,"));
            assert!(text.contains("    uuid,"));
        }
        for template in [
            "sqlite/service_aiosqlite.ssp",
            "postgres/service_psycopg.ssp",
        ] {
            v.template = template;
            let repo = crate::sql_repo::render(&v, &mut programs, &sql).unwrap();
            assert!(repo.contains("import uuid as uuid_"));
            assert!(repo.contains("isinstance(value, uuid_.UUID)"));
            assert!(repo.contains("contacts: list[ContactId | None]"));
            assert!(repo.contains("str(_require_uuid(item)) if item is not None else None"));
            assert!(repo.contains("uuid_.UUID(cast(str, item)) if item is not None else None"));
            assert!(repo.contains("if mapped_value is not None else None"));
            assert!(repo.contains("[str(_require_uuid(item)) for item in value]"));
        }
    });
}

#[test]
fn protocol_override_uses_derived_parameters() {
    example(|v, _| {
        let model = json!({"smithy":"2.0","shapes":{
            "demo#Catalog":{"type":"service","version":"1","traits":{"smithplates.codegen.sql#sqlService":{}}},
            "demo#AddEntry":{"type":"operation","traits":{"smithplates.codegen.sql#sqlDeriveInsert":{"targetTable":"demo#Entry"}},
                "input":{"target":"smithplates.codegen.sql#DerivedStruct"},"output":{"target":"smithy.api#Integer"}},
            "demo#Entry":{"type":"structure","traits":{"smithplates.codegen.sql#sqlTable":{"name":"entries"}},
                "members":{
                    "key":{"target":"smithy.api#Integer","traits":{"smithplates.codegen.sql#sqlPrimaryKey":{},"smithplates.codegen.sql#sqlAutoIncrement":{}}},
                    "title":{"target":"smithy.api#String","traits":{"smithy.api#required":{}}},
                    "note":{"target":"smithy.api#String"}
                }},
            "smithy.api#String":{"type":"string"},"smithy.api#Integer":{"type":"integer"}
        }});
        let strategy = Strategy::new("python").unwrap();
        let operations = ["demo#AddEntry".to_string()];
        let models = ["demo#Entry".to_string()];
        let v = View {
            model: &model,
            language: "python",
            strategy: &strategy,
            role: "sql",
            operations: &operations,
            models: &models,
            template: "service_protocol.askama",
            ..v
        };
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("templates/external/sql-additional-templates-override");
        let out = render(&v, &path.canonicalize().unwrap()).unwrap();
        assert!(out.contains("async def add_entry(\n        self,\n        title: str,\n        note: str | None,\n        *,"), "{out}");
        assert!(out.ends_with(") -> int: ...\n"), "{out}");
        assert!(!out.contains("key:"));
    });
}
