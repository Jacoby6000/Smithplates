use serde_json::{Value, json};
use smithplates::{Generation, Generator, generate};
use std::path::Path;

fn config() -> Value {
    json!({"python":{"sql":{
        "sqlite":{"enable":true,"migrationLocation":"db/migrations/sqlite"},
        "postgres":{"enable":true,"migrationLocation":"db/migrations/postgres"},
        "outputs":[{"sourceOutputDir":"src/generated","testOutputDir":"test"}]
    }}})
}

fn model() -> Value {
    let key = json!({"target":"smithy.api#String","traits":{
        "smithplates.codegen.sql#sqlPrimaryKey":{}, "smithplates.codegen.sql#sqlAutoUuid":{}
    }});
    json!({"smithy":"2.0","shapes":{
        "smithplates.codegen.sql#DerivedStruct":{"type":"structure","members":{}},
        "example#Store":{"type":"service","version":"1","traits":{"smithplates.codegen.sql#sqlService":{}},
            "operations":[{"target":"example#Create"},{"target":"example#Get"}]},
        "example#Create":{"type":"operation","input":{"target":"smithplates.codegen.sql#DerivedStruct"},
            "output":{"target":"example#Created"},
            "traits":{"smithplates.codegen.sql#sqlDeriveInsert":{"targetTable":"example#Entry"}}},
        "example#Get":{"type":"operation","input":{"target":"smithplates.codegen.sql#DerivedStruct"},
            "output":{"target":"example#Entry"},
            "traits":{"smithplates.codegen.sql#sqlDeriveSelectOne":{"targetTable":"example#Entry"}}},
        "example#Created":{"type":"structure","members":{
            "id":{"target":"smithy.api#String","traits":{"smithy.api#required":{}}}
        }},
        "example#Entry":{"type":"structure","traits":{"smithplates.codegen.sql#sqlTable":{"name":"entries"}},
            "members":{"id":key,"str":{"target":"smithy.api#String"},
                "parent_id":{"target":"smithy.api#String","traits":{
                    "smithplates.codegen.sql#sqlForeignKey":{"references":"example#Parent"}
                }}}},
        "example#Parent":{"type":"structure","traits":{"smithplates.codegen.sql#sqlTable":{"name":"parents"}},
            "members":{"id":key,"owner_id":{"target":"smithy.api#String","traits":{
                "smithy.api#required":{},"smithplates.codegen.sql#sqlForeignKey":{"references":"example#Owner"}
            }}}},
        "example#Owner":{"type":"structure","traits":{"smithplates.codegen.sql#sqlTable":{"name":"owners"}},
            "members":{"label":{"target":"smithy.api#String"},"id":key}}
    }})
}

fn text<'a>(output: &'a Generation, path: &str) -> &'a str {
    std::str::from_utf8(&output.artifacts[Path::new(path)]).unwrap()
}

fn protocol_configs() -> [Value; 2] {
    let mut external = config();
    external["python"]["enableExternalTemplates"] = true.into();
    external["python"]["sql"]["additionalTemplatesDirectory"] =
        "templates/external/sql-additional-templates-override".into();
    [config(), external]
}

#[test]
fn insert_binds_by_column_index_and_returns_the_first_declared_matching_key() {
    let mut input = model();
    let shapes = &mut input["shapes"];
    shapes["example#Entry"]["members"] = json!({
        "id":{"target":"smithy.api#String","traits":{
            "smithplates.codegen.sql#sqlPrimaryKey":{}, "smithplates.codegen.sql#sqlUuid":{},
            "smithplates.codegen.sql#sqlColumn":{"name":"entry_id"},
            "smithplates.codegen.sql#sqlColumnIndex":{"index":2}
        }},
        "tenant":{"target":"smithy.api#String","traits":{
            "smithplates.codegen.sql#sqlPrimaryKey":{},
            "smithplates.codegen.sql#sqlColumnIndex":{"index":1}
        }}
    });
    shapes["example#CreateKey"] = shapes["example#Create"].clone();
    shapes["example#CreateKey"]["output"]["target"] = "smithy.api#String".into();
    shapes["example#Store"]["operations"] = json!([
        {"target":"example#CreateKey"},{"target":"example#Create"}
    ]);
    for settings in protocol_configs() {
        let output = generate(&input, &settings, Path::new(".")).unwrap();
        let protocol = text(&output, "src/generated/example/store_protocol.py");
        for (method, ty) in [("create_key", "uuid.UUID"), ("create", "Created")] {
            let signature = protocol
                .split_once(&format!("async def {method}("))
                .unwrap()
                .1
                .split_once(": ...")
                .unwrap()
                .0;
            assert!(
                signature.contains("tenant: str,\n        id: uuid.UUID,"),
                "{signature}"
            );
            assert!(signature.ends_with(&format!(") -> {ty}")), "{signature}");
        }
        for (path, bind) in [
            ("sqlite/store_aiosqlite.py", "_bind_uuid"),
            ("postgres/store_psycopg.py", "_require_uuid"),
        ] {
            let repo = text(&output, &format!("src/generated/example/{path}"));
            assert_eq!(
                repo.matches("INSERT INTO entries (tenant, entry_id)")
                    .count(),
                2
            );
            assert_eq!(repo.matches(&format!("(tenant, {bind}(id)")).count(), 2);
            assert_eq!(repo.matches("RETURNING entry_id;").count(), 2);
            assert!(repo.contains("return _read_uuid(row, 0)"), "{repo}");
            assert!(
                repo.contains("return Created(") && repo.contains("id=_read_uuid_col("),
                "{repo}"
            );
        }
    }
}

#[test]
fn scalar_enum_returning_uses_the_key_instead_of_enumerating_variants() {
    for (kind, value, reader) in [("enum", json!("top"), "str"), ("intEnum", json!(1), "int")] {
        let mut input = model();
        let shapes = &mut input["shapes"];
        shapes["example#Level"] = json!({"type":kind,"members":{
            "TOP":{"target":"smithy.api#Unit","traits":{"smithy.api#enumValue":value}}
        }});
        shapes["example#Entry"]["members"]["id"] = json!({"target":"example#Level","traits":{
            "smithplates.codegen.sql#sqlPrimaryKey":{}, "smithplates.codegen.sql#sqlColumn":{"name":"pk"}
        }});
        shapes["example#Create"]["output"]["target"] = "example#Level".into();
        for settings in protocol_configs() {
            let output = generate(&input, &settings, Path::new(".")).unwrap();
            let protocol = text(&output, "src/generated/example/store_protocol.py");
            assert!(protocol.contains(") -> Level: ..."));
            for path in ["sqlite/store_aiosqlite.py", "postgres/store_psycopg.py"] {
                let repo = text(&output, &format!("src/generated/example/{path}"));
                assert!(repo.contains("RETURNING pk"));
                assert!(
                    repo.contains(&format!("return Level(_read_{reader}(row, 0))")),
                    "{repo}"
                );
                let dialect = path.split('/').next().unwrap();
                let tests = text(
                    &output,
                    &format!("test/example/{dialect}/test_store_derived_sql.py"),
                );
                assert!(tests.contains("entity_id = entity_id_result\n"));
                assert!(tests.contains("isinstance(entity_id, Level)"));
            }
        }
    }
}

#[test]
fn update_inputs_project_keys_fields_and_nullable_references_in_both_protocols() {
    let mut input = model();
    let shapes = &mut input["shapes"];
    shapes["example#Entry"]["members"]["token"] = json!({"target":"smithy.api#String",
        "traits":{"smithplates.codegen.sql#sqlUuid":{}}});
    shapes["example#PatchInput"] = json!({"type":"structure",
    "traits":{"smithplates.codegen.sql#sqlUpdate":{"tableRef":"example#Entry"}},
    "members":{
        "id":{"target":"smithy.api#String","traits":{"smithy.api#required":{}}},
        "token":{"target":"smithy.api#String","traits":{"smithy.api#required":{}}},
        "parent_id":{"target":"smithy.api#String"},
        "str":{"target":"smithy.api#String"}
    }});
    shapes["example#Patch"] = json!({"type":"operation","input":{"target":"example#PatchInput"}});
    shapes["example#Store"]["operations"]
        .as_array_mut()
        .unwrap()
        .push(json!({"target":"example#Patch"}));
    for settings in protocol_configs() {
        let output = generate(&input, &settings, Path::new(".")).unwrap();
        let models = text(&output, "src/generated/example/models/store_models.py");
        let protocol = text(&output, "src/generated/example/store_protocol.py");
        for block in [
            models
                .split("class PatchInput:")
                .nth(1)
                .unwrap()
                .split("\n\n")
                .next()
                .unwrap(),
            protocol
                .split("async def patch(")
                .nth(1)
                .unwrap()
                .split("*,")
                .next()
                .unwrap(),
        ] {
            for field in [
                "id: uuid.UUID",
                "token: uuid.UUID",
                "parent_id: uuid.UUID | None",
                "str: str | None",
            ] {
                assert!(block.contains(field), "{block}");
            }
        }
    }
    let mut incompatible = input.clone();
    incompatible["shapes"]["example#PatchInput"]["members"]["token"]["target"] =
        "smithy.api#Integer".into();
    let error = generate(&incompatible, &config(), Path::new(".")).unwrap_err();
    assert!(
        error
            .message
            .contains("PatchInput$token: incompatible UUID mapping"),
        "{error}"
    );

    let shapes = &mut input["shapes"];
    shapes["example#Other"] = shapes["example#Entry"].clone();
    shapes["example#Other"]["traits"]["smithplates.codegen.sql#sqlTable"]["name"] = "others".into();
    shapes["example#Other"]["members"]["token"] = json!({"target":"smithy.api#String"});
    shapes["example#Create"]["traits"]["smithplates.codegen.sql#sqlDeriveInsert"]["targetTable"] =
        "example#Other".into();
    shapes["example#Create"]["output"]["target"] = "example#PatchInput".into();
    let error = generate(&input, &config(), Path::new(".")).unwrap_err();
    assert!(
        error
            .message
            .contains("PatchInput$token: conflicting UUID columns"),
        "{error}"
    );
}

#[test]
fn select_inputs_follow_resolved_predicates_including_projection_aliases() {
    let mut input = model();
    let shapes = &mut input["shapes"];
    shapes["example#Filter"] = json!({"type":"structure","members":{
        "lookup":{"target":"smithy.api#String"}, "owner":{"target":"smithy.api#String"}
    }});
    shapes["example#Search"] = json!({"type":"operation","input":{"target":"example#Filter"},
    "output":{"target":"smithplates.codegen.sql#DerivedStruct"},
    "traits":{"smithplates.codegen.sql#sqlDeriveSelect":{
        "from":{"table":"example#Entry","alias":"e"},
        "projections":[{"source":"e.parent_id","alias":"parent"}],
        "where":[{"left":"e.id","right":"input.lookup"}],
        "having":[{"left":"input.owner","right":"parent"}]
    }}});
    shapes["example#Store"]["operations"] = json!([{"target":"example#Search"}]);
    let mut settings = protocol_configs()[1].clone();
    for dialect in ["sqlite", "postgres"] {
        settings["python"]["sql"][dialect]["enable"] = false.into();
    }
    let output = generate(&input, &settings, Path::new(".")).unwrap();
    for path in ["models/store_models.py", "store_protocol.py"] {
        let page = text(&output, &format!("src/generated/example/{path}"));
        for field in ["lookup", "owner"] {
            assert!(
                page.contains(&format!("{field}: uuid.UUID | None")),
                "{page}"
            );
        }
    }
    input["shapes"]["example#Search"]["traits"]["smithplates.codegen.sql#sqlDeriveSelect"]["where"]
        .as_array_mut()
        .unwrap()
        .push(json!({"left":"input.lookup","right":"e.str"}));
    let error = generate(&input, &settings, Path::new(".")).unwrap_err();
    assert!(
        error
            .message
            .contains("Filter$lookup: conflicting UUID columns"),
        "{error}"
    );
}

#[test]
fn inherited_uuid_alias_cannot_hide_behind_a_selected_method() {
    let mut input = model();
    let shapes = &mut input["shapes"];
    shapes["example#create_entry"] = json!({"type":"string"});
    shapes["example#Entry"]["members"]["parent_id"]["target"] = "example#create_entry".into();
    shapes["example#CreateEntry"] = shapes["example#Create"].clone();
    for settings in protocol_configs() {
        generate(&input, &settings, Path::new(".")).unwrap();
        let mut selected = input.clone();
        selected["shapes"]["example#Store"]["operations"][0]["target"] =
            "example#CreateEntry".into();
        let error = generate(&selected, &settings, Path::new(".")).unwrap_err();
        assert!(
            error.message.contains("UUID alias create_entry conflicts"),
            "{error}"
        );
    }
}

#[test]
fn uuid_associations_require_string_targets_only_for_python_rows() {
    let mut input = model();
    input["shapes"]["example#Entry"]["members"]["parent_id"]["target"] = "example#Parent".into();
    let error = generate(&input, &config(), Path::new(".")).unwrap_err();
    assert!(
        error
            .message
            .contains("example#Entry$parent_id: Python SQL UUID requires a string target"),
        "{error}"
    );

    input["shapes"]
        .as_object_mut()
        .unwrap()
        .remove("example#Store");
    let ddl = generate(&input, &config(), Path::new(".")).unwrap();
    input["shapes"]["example#Entry"]["members"]["parent_id"]["target"] = "smithy.api#String".into();
    assert_eq!(ddl, generate(&input, &config(), Path::new(".")).unwrap());
    assert!(text(&ddl, "db/migrations/postgres/v1_initial_schema.sql").contains("parent_id UUID"));
}

#[test]
fn nullable_parent_guards_a_required_join_by_its_key_in_both_drivers_and_protocols() {
    let mut input = model();
    let get = &mut input["shapes"]["example#Get"];
    get["output"]["target"] = "smithplates.codegen.sql#DerivedStruct".into();
    get["traits"]["smithplates.codegen.sql#sqlDeriveSelectOne"]["joins"] = json!([
        {"table":"example#Parent","type":"left","tableAlias":"p"},
        {"table":"example#Owner","type":"left","tableAlias":"o"}
    ]);
    let mut settings = config();
    for external in [false, true] {
        if external {
            settings["python"]["enableExternalTemplates"] = true.into();
            settings["python"]["sql"]["additionalTemplatesDirectory"] =
                "templates/external/sql-additional-templates-override".into();
        }
        let output = generate(&input, &settings, Path::new(".")).unwrap();
        let protocol = text(&output, "src/generated/example/store_protocol.py");
        assert_eq!(protocol.contains("custom protocol override"), external);
        assert!(protocol.contains("parent: Parent | None"));
        assert!(protocol.contains("owner: Owner | None"));
        for path in ["sqlite/store_aiosqlite.py", "postgres/store_psycopg.py"] {
            let repo = text(&output, &format!("src/generated/example/{path}"));
            assert!(repo.contains("LEFT JOIN owners AS o ON p.owner_id = o.id"));
            assert!(repo.contains("if row[6] is None"));
            assert!(repo.contains("id=_read_uuid(row, 6)"));
        }
    }
}

#[test]
fn uuid_dataclasses_avoid_member_names_in_models_joined_rows_and_inspection() {
    let mut input = model();
    let shapes = &mut input["shapes"];
    shapes["example#id"] = json!({"type":"string"});
    let entry = &mut shapes["example#Entry"]["members"];
    entry["str"] = json!({"target":"smithy.api#String","traits":{
        "smithplates.codegen.sql#sqlColumn":{"name":"uuid__"}}});
    entry["parent_id"]["target"] = "example#id".into();
    entry["uuid"] = json!({"target":"smithy.api#String","traits":{
        "smithplates.codegen.sql#sqlColumn":{"name":"label"}}});
    entry["token"] =
        json!({"target":"smithy.api#String","traits":{"smithplates.codegen.sql#sqlUuid":{}}});
    entry["detail"] =
        json!({"target":"example#Detail","traits":{"smithplates.codegen.sql#sqlJson":{}}});
    entry["lookup"] =
        json!({"target":"example#Ids","traits":{"smithplates.codegen.sql#sqlJson":{}}});
    shapes["example#Detail"] = json!({"type":"structure","members":{
        "uuid_":{"target":"smithy.api#String"}, "ids":{"target":"example#Ids"}
    }});
    shapes["example#Ids"] = json!({"type":"map",
        "key":{"target":"example#id","traits":{"smithplates.codegen.sql#sqlUuid":{}}},
        "value":{"target":"example#id","traits":{"smithplates.codegen.sql#sqlUuid":{}}}
    });
    let get = &mut shapes["example#Get"];
    get["output"]["target"] = "smithplates.codegen.sql#DerivedStruct".into();
    get["traits"]["smithplates.codegen.sql#sqlDeriveSelectOne"]["joins"] =
        json!([{"table":"example#Parent","type":"left","tableAlias":"p"}]);
    for config in protocol_configs() {
        let generator = Generator::new(&config, ".").unwrap();
        let output = generator.generate(&input).unwrap();
        let protocol = "src/generated/example/store_protocol.py";
        let models = text(&output, "src/generated/example/models/store_models.py");
        assert!(models.contains("id = uuid__.UUID"));
        assert!(models.contains("ids: dict[id, id] | None"));
        for page in [models, text(&output, protocol)] {
            assert!(page.contains("import uuid as uuid__\n"), "{page}");
            assert!(page.contains("parent_id: uuid__.UUID | None"), "{page}");
            assert!(page.contains("token: uuid__.UUID | None"), "{page}");
            assert!(
                page.contains("lookup: dict[uuid__.UUID, uuid__.UUID] | None"),
                "{page}"
            );
        }
        for driver in ["sqlite/store_aiosqlite.py", "postgres/store_psycopg.py"] {
            let page = text(&output, &format!("src/generated/example/{driver}"));
            assert!(page.contains("import uuid as uuid__\n"));
            assert!(page.contains("parent_id: id | None"));
        }
        let context = generator.inspect(&input, protocol).unwrap();
        let sql = &context[0]["values"]["sql_protocol"];
        assert_eq!(sql["uuid_module"], "uuid__");
        assert_eq!(sql["results"][0]["fields"][2]["ty"], "uuid__.UUID | None");
    }
}

#[test]
fn projected_dataclass_uses_result_field_names_for_uuid_bindings() {
    let mut input = model();
    let shapes = &mut input["shapes"];
    shapes["example#id"] = json!({"type":"string"});
    shapes["example#Entry"]["members"]["parent_id"]["target"] = "example#id".into();
    shapes["example#Search"] = json!({"type":"operation",
    "input":{"target":"example#Created"},
    "output":{"target":"smithplates.codegen.sql#DerivedStruct"},
    "traits":{"smithplates.codegen.sql#sqlDeriveSelect":{
        "from":{"table":"example#Entry","alias":"e"},
        "where":[{"left":"e.id","right":"input.id"}],
        "projections":[{"source":"e.str","alias":"uuid"},{"source":"e.id","alias":"id"},
            {"source":"e.parent_id","alias":"ref"}]
    }}});
    shapes["example#Store"]["operations"] = json!([{"target":"example#Search"}]);
    let mut settings = protocol_configs()[1].clone();
    for dialect in ["sqlite", "postgres"] {
        settings["python"]["sql"][dialect]["enable"] = false.into();
    }
    let output = generate(&input, &settings, Path::new(".")).unwrap();
    let protocol = text(&output, "src/generated/example/store_protocol.py");
    assert!(protocol.contains("import uuid as uuid_\n"));
    assert!(protocol.contains("ref: uuid_.UUID | None"));
}

#[test]
fn shared_integer_keys_match_unique_and_nonunique_references_in_both_phases() {
    let mut input = model();
    let shapes = &mut input["shapes"];
    shapes["example#Team"] = json!({"type":"structure",
    "traits":{"smithplates.codegen.sql#sqlTable":{"name":"teams"}},
    "members":{"id":{"target":"smithy.api#Integer","traits":{
        "smithplates.codegen.sql#sqlPrimaryKey":{}
    }}}});
    let id = shapes["example#Entry"]["members"]["id"].clone();
    for (table, name) in [("Actor", "actors"), ("Builder", "builders")] {
        shapes[format!("example#{table}")] = json!({"type":"structure",
        "traits":{"smithplates.codegen.sql#sqlTable":{"name":name}},
        "members":{"id":id,"team_id":{"target":"smithy.api#Integer","traits":{
            "smithy.api#required":{}, "smithplates.codegen.sql#sqlForeignKey":{"references":"example#Team"}
        }}}});
    }
    shapes["example#Actor"]["members"]["team_id"]["traits"]["smithplates.codegen.sql#sqlUniqueIndex"] =
        json!({});
    for (field, table) in [
        ("actor", "Actor"),
        ("builder", "Builder"),
        ("other", "Actor"),
    ] {
        shapes["example#Entry"]["members"][field] = json!({"target":"smithy.api#String","traits":{
            "smithy.api#required":{}, "smithplates.codegen.sql#sqlForeignKey":{"references":format!("example#{table}")}
        }});
    }
    let output = generate(&input, &config(), Path::new(".")).unwrap();
    for dialect in ["sqlite", "postgres"] {
        let page = text(
            &output,
            &format!("test/example/{dialect}/test_store_derived_sql.py"),
        );
        let team_ids = |table| {
            let insert = format!("INSERT INTO {table} ");
            page.lines()
                .filter(|line| line.contains(&insert))
                .map(|line| {
                    let values = line.split_once(") ON CONFLICT").unwrap().0;
                    values.rsplit(['(', ' ']).next().unwrap()
                })
                .collect::<Vec<_>>()
        };
        let teams = team_ids("teams");
        assert_eq!(teams, ["42", "44", "43", "45"]);
        assert_eq!(team_ids("actors"), teams);
        assert_eq!(team_ids("builders"), ["42", "42"]);
    }
}

#[test]
fn independent_unique_foreign_keys_seed_two_rows_per_parent_and_phase() {
    for depth in [2, 10] {
        let mut input = model();
        let shapes = &mut input["shapes"];
        let key = shapes["example#Entry"]["members"]["id"].clone();
        shapes["example#Entry"]["members"] = json!({"id":key});
        let mut table = "example#Entry".to_owned();
        for level in 1..=depth {
            let parent = format!("example#Level{level}");
            for field in ["src", "dest"] {
                shapes[&table]["members"][field] = json!({"target":"smithy.api#String","traits":{
                    "smithy.api#required":{}, "smithplates.codegen.sql#sqlUniqueIndex":{},
                    "smithplates.codegen.sql#sqlForeignKey":{"references":parent}
                }});
            }
            shapes[&parent] = json!({"type":"structure",
                "traits":{"smithplates.codegen.sql#sqlTable":{"name":format!("level{level}")}},
                "members":{"id":key}});
            table = parent;
        }
        let output = generate(&input, &config(), Path::new(".")).unwrap();
        for dialect in ["sqlite", "postgres"] {
            let page = text(
                &output,
                &format!("test/example/{dialect}/test_store_derived_sql.py"),
            );
            assert_eq!(page.matches("INSERT INTO ").count(), depth * 4);
            let mut keys = std::collections::BTreeSet::new();
            for level in (1..=depth).rev() {
                let insert = format!("INSERT INTO level{level} ");
                let rows: Vec<_> = page
                    .lines()
                    .filter(|line| line.contains(&insert))
                    .map(|line| {
                        let values = line
                            .split_once(" VALUES ('")
                            .unwrap()
                            .1
                            .split_once("')")
                            .unwrap()
                            .0;
                        values.split("', '").collect::<Vec<_>>()
                    })
                    .collect();
                assert_eq!(rows.len(), 4);
                let column = |i: usize| {
                    rows.iter()
                        .map(|row| row[i])
                        .collect::<std::collections::BTreeSet<_>>()
                };
                if level < depth {
                    assert_eq!(column(1), keys);
                    assert_eq!(column(2), keys);
                }
                keys = column(0);
                assert_eq!(keys.len(), 4);
            }
            let sample = |field| {
                page.split_once(&format!("{field}=uuid.UUID(\""))
                    .unwrap()
                    .1
                    .split('"')
                    .next()
                    .unwrap()
            };
            assert_ne!(sample("src"), sample("dest"));
            for field in ["src", "dest"] {
                assert!(keys.contains(sample(field)));
            }
        }
    }
}

#[test]
fn uuid_methods_and_model_names_reserve_distinct_bindings_per_service() {
    let mut input = model();
    let shapes = &mut input["shapes"];
    shapes["example#Uuid"] = shapes["example#Create"].clone();
    shapes["example#Uuid_"] = shapes["example#Get"].clone();
    shapes["example#Other"] = shapes["example#Store"].clone();
    shapes["example#Other"]["operations"] =
        json!([{"target":"example#Uuid"},{"target":"example#Uuid_"}]);
    shapes["example#uuid__"] = json!({"type":"string"});
    shapes["example#Entry"]["members"]["parent_id"]["target"] = "example#uuid__".into();
    let mut settings = config();
    for external in [false, true] {
        if external {
            settings["python"]["enableExternalTemplates"] = true.into();
            settings["python"]["sql"]["additionalTemplatesDirectory"] =
                "templates/external/sql-additional-templates-override".into();
        }
        let output = generate(&input, &settings, Path::new(".")).unwrap();
        for (service, module, method) in [("store", "uuid", "create"), ("other", "uuid___", "uuid")]
        {
            let import = if module == "uuid" {
                "import uuid\n"
            } else {
                "import uuid as uuid___\n"
            };
            for path in [
                format!("models/{service}_models.py"),
                format!("{service}_protocol.py"),
                format!("sqlite/{service}_aiosqlite.py"),
                format!("postgres/{service}_psycopg.py"),
            ] {
                let page = text(&output, &format!("src/generated/example/{path}"));
                assert!(page.contains(import), "{path}: {page}");
                assert!(
                    page.contains(&format!("id: {module}.UUID")),
                    "{path}: {page}"
                );
                if path.starts_with("models/") {
                    assert!(page.contains(&format!("uuid__ = {module}.UUID")));
                } else {
                    assert!(page.contains(&format!("async def {method}(")));
                }
                if path.ends_with("_protocol.py") {
                    assert_eq!(page.contains("custom protocol override"), external);
                }
            }
        }
    }
}

#[test]
fn uuid_bind_and_lifecycle_survive_str_and_uuid_names() {
    let mut input = model();
    let shapes = &mut input["shapes"];
    shapes["example#uuid"] = json!({"type":"structure","members":{
        "key":{"target":"smithy.api#String","traits":{"smithy.api#required":{},"smithplates.codegen.sql#sqlUuid":{}}}
    }});
    shapes["example#Entry"]["members"]["info"] = json!({"target":"example#uuid",
        "traits":{"smithy.api#required":{},"smithplates.codegen.sql#sqlJson":{}}});
    let output = generate(&input, &config(), Path::new(".")).unwrap();
    let sqlite = text(&output, "src/generated/example/sqlite/store_aiosqlite.py");
    assert!(sqlite.contains("None if parent_id is None else _bind_uuid(parent_id)"));
    assert!(
        sqlite.contains(
            "def _bind_uuid(value: object) -> str:\n    return str(_require_uuid(value))"
        )
    );
    let pg = text(&output, "src/generated/example/postgres/store_psycopg.py");
    assert!(pg.contains("None if parent_id is None else _require_uuid(parent_id)"));
    for (dialect, repo) in [("sqlite", sqlite), ("postgres", pg)] {
        assert_eq!(repo.matches("def _read_uuid_col(").count(), 1);
        assert!(repo.contains("return _map_to_uuid(data)"));
        let tests = text(
            &output,
            &format!("test/example/{dialect}/test_store_derived_sql.py"),
        );
        assert!(tests.contains("import uuid as uuid_"));
        assert!(tests.contains("info=uuid(key=uuid_.UUID("));
        assert!(tests.contains("isinstance(entity_id, uuid_.UUID)"));
        assert!(tests.contains("assert fetched.id == entity_id"));
    }
}

#[test]
fn reused_insert_input_keeps_inferred_fields_in_both_protocols() {
    let mut input = model();
    let shapes = &mut input["shapes"];
    shapes["example#Store"]["operations"]
        .as_array_mut()
        .unwrap()
        .insert(0, json!({"target":"example#Check"}));
    shapes["example#Check"] = json!({"type":"operation","input":{"target":"example#Created"}});
    shapes["example#Created"]["members"]["parent_id"] = json!({"target":"smithy.api#String"});
    shapes["example#Created"]["members"]["str"] = json!({"target":"smithy.api#String"});
    shapes["example#uuid"] = json!({"type":"string"});
    shapes["example#Entry"]["members"]["parent_id"]["target"] = "example#uuid".into();
    let mut settings = config();
    for external in [false, true] {
        if external {
            settings["python"]["enableExternalTemplates"] = true.into();
            settings["python"]["sql"]["additionalTemplatesDirectory"] =
                "templates/external/sql-additional-templates-override".into();
        }
        let output = generate(&input, &settings, Path::new(".")).unwrap();
        let protocol = text(&output, "src/generated/example/store_protocol.py");
        assert_eq!(protocol.contains("custom protocol override"), external);
        assert!(protocol.contains("import uuid as uuid_"));
        let check = protocol
            .split("async def check(")
            .nth(1)
            .unwrap()
            .split("*,")
            .next()
            .unwrap();
        for field in [
            "id: uuid_.UUID,",
            "parent_id: uuid_.UUID | None,",
            "str: str | None,",
        ] {
            assert!(check.contains(field), "{check}");
        }
    }
}

#[test]
fn returning_cannot_retype_a_plain_table_key() {
    let mut input = model();
    let shapes = &mut input["shapes"];
    let created = &mut shapes["example#Created"];
    created["traits"] = json!({"smithplates.codegen.sql#sqlTable":{"name":"created"}});
    created["members"]["id"]["traits"]["smithplates.codegen.sql#sqlPrimaryKey"] = json!({});
    shapes["example#GetCreated"] = shapes["example#Get"].clone();
    shapes["example#GetCreated"]["output"]["target"] = "example#Created".into();
    shapes["example#GetCreated"]["traits"]["smithplates.codegen.sql#sqlDeriveSelectOne"]["targetTable"] =
        "example#Created".into();
    shapes["example#Store"]["operations"]
        .as_array_mut()
        .unwrap()
        .push(json!({"target":"example#GetCreated"}));
    let err = generate(&input, &config(), Path::new(".")).unwrap_err();
    assert!(
        err.message
            .contains("example#Created$id: incompatible UUID mapping"),
        "{err}"
    );
    input["shapes"]["example#Created"]["members"]["id"]["traits"]["smithplates.codegen.sql#sqlUuid"] =
        json!({});
    generate(&input, &config(), Path::new(".")).unwrap();
}

#[test]
fn returning_nullable_uuid_requires_an_optional_field() {
    for declared in [false, true] {
        let mut input = model();
        let parent = &mut input["shapes"]["example#Created"]["members"]["parent_id"];
        *parent = json!({"target":"smithy.api#String","traits":{"smithy.api#required":{}}});
        if declared {
            parent["traits"]["smithplates.codegen.sql#sqlUuid"] = json!({});
        }
        let err = generate(&input, &config(), Path::new(".")).unwrap_err();
        assert!(
            err.message
                .contains("example#Created$parent_id: nullable UUID column"),
            "{err}"
        );
        input["shapes"]["example#Created"]["members"]["parent_id"]["traits"]
            .as_object_mut()
            .unwrap()
            .remove("smithy.api#required");
        let output = generate(&input, &config(), Path::new(".")).unwrap();
        let models = text(&output, "src/generated/example/models/store_models.py");
        assert!(
            models.contains("class Created:\n    id: uuid.UUID\n    parent_id: uuid.UUID | None")
        );
    }
}

#[test]
fn uuid_aliases_cannot_shadow_python_builtins() {
    for alias in ["str", "list", "isinstance", "TypeError"] {
        let mut input = model();
        let id = format!("example#{alias}");
        input["shapes"][&id] =
            json!({"type":"string","traits":{"smithplates.codegen.sql#sqlUuid":{}}});
        input["shapes"]["example#Entry"]["members"]["id"]["target"] = id.into();
        let err = generate(&input, &config(), Path::new(".")).unwrap_err();
        assert!(
            err.message
                .contains(&format!("UUID alias {alias} shadows a Python builtin")),
            "{err}"
        );
    }
}

#[test]
fn inherited_uuid_aliases_cannot_replace_python_keywords_or_imports() {
    let with_alias = |alias: &str| {
        let mut input = model();
        let id = format!("example#{alias}");
        input["shapes"][&id] = json!({"type":"string"});
        input["shapes"]["example#Entry"]["members"]["parent_id"]["target"] = id.into();
        input
    };
    for alias in [
        "class",
        "True",
        "__debug__",
        "__name__",
        "__builtins__",
        "__spec__",
        "annotations",
        "Protocol",
        "TypeVar",
        "T",
        "cast",
        "run",
        "psycopg",
        "StoreServiceProtocol",
    ] {
        let input = with_alias(alias);
        for settings in protocol_configs() {
            let err = generate(&input, &settings, Path::new(".")).unwrap_err();
            assert!(
                err.message.contains(&format!("UUID alias {alias} ")),
                "{err}"
            );
        }
    }
    let input = with_alias("ParentId");
    for settings in protocol_configs() {
        let output = generate(&input, &settings, Path::new(".")).unwrap();
        let protocol = text(&output, "src/generated/example/store_protocol.py");
        assert!(protocol.contains("parent_id: ParentId | None"));
    }
}

#[test]
fn inherited_round_alias_conflicts_only_with_postgres_epoch_binds() {
    let mut input = model();
    input["shapes"]["example#round"] = json!({"type":"string"});
    input["shapes"]["example#Entry"]["members"]["parent_id"]["target"] = "example#round".into();
    generate(&input, &config(), Path::new(".")).unwrap();

    input["shapes"]["example#Entry"]["members"]["created"] = json!({
        "target":"smithy.api#Timestamp",
        "traits":{"smithy.api#required":{},"smithy.api#timestampFormat":"epoch-seconds"}
    });
    let mut sqlite = config();
    sqlite["python"]["sql"]["postgres"]["enable"] = false.into();
    generate(&input, &sqlite, Path::new(".")).unwrap();

    let err = generate(&input, &config(), Path::new(".")).unwrap_err();
    assert!(err.message.contains("repository model round "), "{err}");

    let created = &mut input["shapes"]["example#Entry"]["members"]["created"];
    created["traits"]["smithplates.codegen.sql#sqlCreatedTimestamp"] = json!({});
    generate(&input, &config(), Path::new(".")).unwrap();
}

#[test]
fn drivers_import_uuid_aliases_only_for_method_and_collection_annotations() {
    let mut input = model();
    let shapes = &mut input["shapes"];
    for alias in ["round", "EntryId", "ContactId", "LabelId"] {
        shapes[format!("example#{alias}")] =
            json!({"type":"string","traits":{"smithplates.codegen.sql#sqlUuid":{}}});
    }
    shapes["example#Contacts"] = json!({"type":"structure","members":{
        "user":{"target":"example#round","traits":{"smithy.api#required":{}}}
    }});
    shapes["example#Labels"] = json!({"type":"map","key":{"target":"example#ContactId"},
        "value":{"target":"example#LabelId"}});
    shapes["example#ParentId"] = json!({"type":"string"});
    let entry = &mut shapes["example#Entry"]["members"];
    entry["id"]["target"] = "example#EntryId".into();
    entry["parent_id"]["target"] = "example#ParentId".into();
    entry["contacts"] = json!({"target":"example#Contacts","traits":{
        "smithy.api#required":{},"smithplates.codegen.sql#sqlJson":{}
    }});
    entry["labels"] =
        json!({"target":"example#Labels","traits":{"smithplates.codegen.sql#sqlJson":{}}});
    entry["created"] = json!({"target":"smithy.api#Timestamp","traits":{
        "smithy.api#required":{},"smithy.api#timestampFormat":"epoch-seconds"
    }});
    shapes["example#Create"]["output"]["target"] = "example#EntryId".into();
    for operation in ["Create", "Get"] {
        input["shapes"]["example#Store"]["operations"] =
            json!([{"target":format!("example#{operation}")}]);
        let output = generate(&input, &config(), Path::new(".")).unwrap();
        let models = text(&output, "src/generated/example/models/store_models.py");
        assert!(models.contains("round = uuid.UUID"));
        assert!(models.contains("user: round"));
        for path in ["sqlite/store_aiosqlite.py", "postgres/store_psycopg.py"] {
            let repo = text(&output, &format!("src/generated/example/{path}"));
            assert!(!repo.contains("    round,"));
            assert!(repo.contains("user=uuid.UUID(cast(str, data[\"user\"]))"));
            for alias in ["EntryId", "ContactId", "LabelId"] {
                assert!(repo.contains(&format!("    {alias},")), "{repo}");
            }
            assert!(repo.contains("dict[ContactId, LabelId]"));
            assert_eq!(repo.contains("    ParentId,"), operation == "Create");
            if operation == "Create" {
                assert!(repo.contains(") -> EntryId:"));
                if path.starts_with("postgres") {
                    assert!(repo.contains("round(normalized.timestamp(), 3)"));
                }
            } else {
                assert!(repo.contains("id: EntryId,"));
            }
        }
    }
}

#[test]
fn repository_imports_cannot_replace_uuid_codec_dependencies() {
    for class in [
        "str",
        "isinstance",
        "TypeError",
        "cast",
        "object",
        "override",
        "run",
        "psycopg",
        "aiosqlite",
    ] {
        let mut input = model();
        let id = format!("example#{class}");
        let shapes = &mut input["shapes"];
        shapes["example#Entry"]["members"]
            .as_object_mut()
            .unwrap()
            .remove("str");
        shapes[&id] = shapes["example#Created"].clone();
        // An unreferenced class is outside the repository's namespace.
        generate(&input, &config(), Path::new(".")).unwrap();
        input["shapes"]["example#Create"]["output"]["target"] = id.into();
        let err = generate(&input, &config(), Path::new(".")).unwrap_err();
        assert!(
            err.message.contains(&format!("repository model {class} ")),
            "{err}"
        );
    }
}

#[test]
fn inherited_aliases_conflict_only_with_emitted_helpers() {
    for alias in [
        "_read_str_col",
        "_as_sqlite_named_row",
        "_json_bind_Detail",
        "_map_to_Detail",
        "_dump_Detail",
    ] {
        let mut input = model();
        let id = format!("example#{alias}");
        let shapes = &mut input["shapes"];
        shapes[&id] = json!({"type":"string"});
        shapes["example#Entry"]["members"]["parent_id"]["target"] = id.into();
        shapes["example#Create"]["output"]["target"] = "smithy.api#String".into();
        generate(&input, &config(), Path::new(".")).unwrap();
        input["shapes"]["example#Detail"] =
            json!({"type":"structure","members":{"text":{"target":"smithy.api#String"}}});
        input["shapes"]["example#Entry"]["members"]["detail"] = json!({"target":"example#Detail",
            "traits":{"smithplates.codegen.sql#sqlJson":{}}});
        let err = generate(&input, &config(), Path::new(".")).unwrap_err();
        assert!(
            err.message.contains(&format!("repository model {alias} ")),
            "{err}"
        );
    }
}

#[test]
fn uuid_binders_avoid_all_method_parameters() {
    let mut input = model();
    let members = &mut input["shapes"]["example#Entry"]["members"];
    for key in [
        "_bind_uuid",
        "_bind_uuid_",
        "_require_uuid",
        "_require_uuid_",
        "_read_uuid_col",
        "_read_uuid_col_",
    ] {
        members[key] = json!({"target":"smithy.api#String","traits":{
            "smithy.api#required":{}, "smithplates.codegen.sql#sqlUuid":{}
        }});
    }
    let output = generate(&input, &config(), Path::new(".")).unwrap();
    for (path, helper) in [
        ("sqlite/store_aiosqlite.py", "_bind_uuid"),
        ("postgres/store_psycopg.py", "_require_uuid"),
    ] {
        let repo = text(&output, &format!("src/generated/example/{path}"));
        assert!(repo.contains(&format!("def {helper}__(value: object)")));
        assert!(repo.contains(&format!("{helper}__({helper})")));
        assert!(repo.contains(&format!(
            "None if parent_id is None else {helper}__(parent_id)"
        )));
        assert!(repo.contains("def _read_uuid_col__("));
        assert!(repo.contains("id=_read_uuid_col__("));
    }
}

#[test]
fn uuid_helpers_do_not_replace_model_constructors_or_aliases() {
    let mut input = model();
    let shapes = &mut input["shapes"];
    shapes["example#_require_uuid"] = json!({"type":"structure","members":{
        "token":{"target":"example#_bind_uuid","traits":{"smithy.api#required":{}}}
    }});
    shapes["example#_bind_uuid"] =
        json!({"type":"string","traits":{"smithplates.codegen.sql#sqlUuid":{}}});
    shapes["example#Entry"]["members"]["detail"] = json!({"target":"example#_require_uuid",
        "traits":{"smithy.api#required":{},"smithplates.codegen.sql#sqlJson":{}}});
    shapes["example#Entry"]["members"]["_read_uuid"] = json!({"target":"smithy.api#String"});
    shapes["example#Create"]["output"]["target"] = "smithy.api#String".into();
    let output = generate(&input, &config(), Path::new(".")).unwrap();
    for path in ["sqlite/store_aiosqlite.py", "postgres/store_psycopg.py"] {
        let repo = text(&output, &format!("src/generated/example/{path}"));
        assert!(repo.contains("return _require_uuid("));
        assert!(repo.contains("def _require_uuid_("));
        assert!(repo.contains("str(_require_uuid_(value.token))"));
        assert!(repo.contains("def _read_uuid_("));
        assert!(repo.contains("return _read_uuid_(row, 0)"));
        if path.starts_with("sqlite") {
            assert!(repo.contains("def _bind_uuid_("));
            assert!(repo.contains("return str(_require_uuid_(value))"));
        }
    }
}

#[test]
fn uuid_helpers_leave_union_variants_available_to_codecs_and_validators() {
    let mut input = model();
    let shapes = &mut input["shapes"];
    shapes["example#ContactId"] =
        json!({"type":"string","traits":{"smithplates.codegen.sql#sqlUuid":{}}});
    shapes["example#Labels"] = json!({"type":"map",
        "key":{"target":"example#ContactId"},"value":{"target":"smithy.api#String"}});
    for (field, class, member, target) in [
        ("contact", "_require", "_uuid", "example#ContactId"),
        ("labels", "_uuid", "_keys", "example#Labels"),
    ] {
        shapes[format!("example#{class}")] = json!({"type":"union","members":{
            (member):{"target":target}, (format!("{member}_")):{"target":target}
        }});
        shapes["example#Entry"]["members"][field] = json!({"target":format!("example#{class}"),
            "traits":{"smithy.api#required":{},"smithplates.codegen.sql#sqlJson":{}}});
    }
    let output = generate(&input, &config(), Path::new(".")).unwrap();
    let models = text(&output, "src/generated/example/models/store_models.py");
    for (dialect, driver) in [("sqlite", "aiosqlite"), ("postgres", "psycopg")] {
        let repo = text(
            &output,
            &format!("src/generated/example/{dialect}/store_{driver}.py"),
        );
        for variant in [
            "_require_uuid",
            "_require_uuid_",
            "_uuid_keys",
            "_uuid_keys_",
        ] {
            assert!(models.contains(&format!("class {variant}:")));
            assert!(models.contains(&format!("return {variant}(")));
            assert!(repo.contains(&format!("    {variant},")));
            assert!(repo.contains(&format!("if isinstance(value, {variant}):")));
            assert!(repo.contains(&format!("return {variant}(")));
            assert!(!repo.contains(&format!("def {variant}(")));
        }
        for page in [models, repo] {
            assert!(page.contains("def _uuid_keys__("));
            assert!(page.contains("in _uuid_keys__(cast("));
        }
        assert!(repo.contains("def _require_uuid__(value: object)"));
        assert!(repo.contains("str(_require_uuid__(value._uuid))"));
        let tests = text(
            &output,
            &format!("test/example/{dialect}/test_store_derived_sql.py"),
        );
        assert!(tests.contains("contact=_require_uuid(_uuid=uuid.UUID("));
        assert!(tests.contains("labels=_uuid_keys(_keys={uuid.UUID("));
    }
}

#[test]
fn uuid_alias_named_string_keeps_its_own_json_codec() {
    let mut input = model();
    let shapes = &mut input["shapes"];
    shapes["example#String"] =
        json!({"type":"string","traits":{"smithplates.codegen.sql#sqlUuid":{}}});
    for (key, list, target) in [
        ("contacts", "Contacts", "example#String"),
        ("labels", "Labels", "smithy.api#String"),
    ] {
        shapes[format!("example#{list}")] = json!({"type":"list","member":{"target":target}});
        shapes["example#Entry"]["members"][key] = json!({"target":format!("example#{list}"),
            "traits":{"smithy.api#required":{},"smithplates.codegen.sql#sqlJson":{}}});
    }
    let output = generate(&input, &config(), Path::new(".")).unwrap();
    for path in ["sqlite/store_aiosqlite.py", "postgres/store_psycopg.py"] {
        let repo = text(&output, &format!("src/generated/example/{path}"));
        assert_eq!(repo.matches("def _json_bind_collection_").count(), 2);
        assert!(repo.contains("[str(_require_uuid(item)) for item in value]"));
        assert!(repo.contains("[uuid.UUID(cast(str, item)) for item in"));
        assert!(repo.contains("[cast(str, item) for item in"));
    }
}

#[test]
fn returning_checks_uuid_elements_through_sparse_maps_and_lists() {
    let mut input = model();
    let shapes = &mut input["shapes"];
    shapes["example#Id"] = json!({"type":"string","traits":{"smithplates.codegen.sql#sqlUuid":{}}});
    for (group, list, target) in [
        ("Stored", "Ids", "example#Id"),
        ("Returned", "Values", "smithy.api#String"),
    ] {
        shapes[format!("example#{list}")] = json!({"type":"list","member":{"target":target}});
        shapes[format!("example#{group}")] = json!({"type":"map","traits":{"smithy.api#sparse":{}},
            "key":{"target":"smithy.api#String"},"value":{"target":format!("example#{list}")}});
    }
    shapes["example#Entry"]["members"]["contacts"] = json!({"target":"example#Stored",
        "traits":{"smithy.api#required":{},"smithplates.codegen.sql#sqlJson":{}}});
    shapes["example#Created"]["members"]["contacts"] =
        json!({"target":"example#Returned","traits":{"smithy.api#required":{}}});
    let run = |input: &Value| generate(input, &config(), Path::new("."));
    let err = run(&input).unwrap_err();
    assert!(
        err.message
            .contains("example#Created$contacts: incompatible UUID mapping"),
        "{err}"
    );
    input["shapes"]["example#Values"]["member"]["target"] = "example#Id".into();
    run(&input).unwrap();
    input["shapes"]["example#Returned"]["traits"] = json!({});
    assert!(
        run(&input)
            .unwrap_err()
            .message
            .contains("incompatible UUID mapping")
    );
}

#[test]
fn uuid_map_keys_reach_protocols_codecs_validators_and_samples() {
    let mut input = model();
    let shapes = &mut input["shapes"];
    shapes["example#Key"] =
        json!({"type":"string","traits":{"smithplates.codegen.sql#sqlUuid":{}}});
    for (field, map, target) in [
        ("contacts", "Contacts", "example#Key"),
        ("labels", "Labels", "smithy.api#String"),
    ] {
        shapes[format!("example#{map}")] = json!({"type":"map","traits":{"smithy.api#sparse":{}},
            "key":{"target":target},"value":{"target":"smithy.api#String"}});
        shapes["example#Entry"]["members"][field] = json!({"target":format!("example#{map}"),
            "traits":{"smithy.api#required":{},"smithplates.codegen.sql#sqlJson":{}}});
    }
    shapes["example#Groups"] = json!({"type":"list","member":{"target":"example#Contacts"}});
    shapes["example#Action"] =
        json!({"type":"union","members":{"assign":{"target":"example#Groups"}}});
    shapes["example#Entry"]["members"]["action"] = json!({"target":"example#Action",
        "traits":{"smithy.api#required":{},"smithplates.codegen.sql#sqlJson":{}}});
    let output = generate(&input, &config(), Path::new(".")).unwrap();
    let models = text(&output, "src/generated/example/models/store_models.py");
    assert!(models.contains("Key = uuid.UUID"));
    assert!(models.contains("assign: list[dict[Key, str | None]]"));
    let checked_keys = |page: &str| {
        assert_eq!(page.matches("def _uuid_keys(").count(), 1);
        assert!(page.contains(
            "parsed = uuid.UUID(key)\n        if parsed in result:\n            raise ValueError("
        ));
        assert!(page.contains(
            "for key, mapped_value in _uuid_keys(cast(dict[str, object], item)).items()"
        ));
    };
    checked_keys(models);
    let protocol = text(&output, "src/generated/example/store_protocol.py");
    assert!(protocol.contains("contacts: dict[Key, str | None]"));
    for (dialect, driver) in [("sqlite", "aiosqlite"), ("postgres", "psycopg")] {
        let repo = text(
            &output,
            &format!("src/generated/example/{dialect}/store_{driver}.py"),
        );
        assert_eq!(repo.matches("def _json_bind_collection_").count(), 2);
        assert!(repo.contains("    Key,"));
        assert!(repo.contains("contacts: dict[Key, str | None]"));
        assert!(repo.contains("str(_require_uuid(key)):"));
        checked_keys(repo);
        assert!(repo.contains(
            "for key, mapped_value in _uuid_keys(cast(dict[str, object], data)).items()"
        ));
        assert!(repo.contains("str(key):"));
        assert!(repo.contains("if mapped_value is not None else None"));
        let tests = text(
            &output,
            &format!("test/example/{dialect}/test_store_derived_sql.py"),
        );
        assert!(tests.contains("contacts={uuid.UUID("));
        assert!(tests.contains("assert fetched_after_commit.contacts == {uuid.UUID("));
    }
    let mut plain = input.clone();
    plain["shapes"]["example#Contacts"]["key"]["target"] = "smithy.api#String".into();
    let plain = generate(&plain, &config(), Path::new(".")).unwrap();
    for path in [
        "models/store_models.py",
        "sqlite/store_aiosqlite.py",
        "postgres/store_psycopg.py",
    ] {
        let page = text(&plain, &format!("src/generated/example/{path}"));
        assert!(!page.contains("_uuid_keys"));
        assert!(page.contains("str(key):"));
    }
    input["shapes"]["example#Created"]["members"]["contacts"] = json!({"target":"example#Labels"});
    let err = generate(&input, &config(), Path::new(".")).unwrap_err();
    assert!(
        err.message
            .contains("example#Created$contacts: incompatible UUID mapping"),
        "{err}"
    );
}

#[test]
fn returning_checks_outer_nullability_for_shared_nested_uuid_collections() {
    let mut input = model();
    let shapes = &mut input["shapes"];
    shapes["example#Lookup"] = json!({"type":"map","traits":{"smithy.api#sparse":{}},
        "key":{"target":"smithy.api#String","traits":{"smithplates.codegen.sql#sqlUuid":{}}},
        "value":{"target":"smithy.api#String"}});
    shapes["example#Payload"] =
        json!({"type":"structure","members":{"ids":{"target":"example#Lookup"}}});
    shapes["example#Groups"] = json!({"type":"list","member":{"target":"example#Payload"}});
    shapes["example#Created"]["members"]["groups"] =
        json!({"target":"example#Groups","traits":{"smithy.api#required":{}}});
    for table in ["Entry", "Parent"] {
        shapes[format!("example#{table}")]["members"]["groups"] = json!({"target":"example#Groups",
            "traits":{"smithplates.codegen.sql#sqlJson":{}, "smithy.api#required":{}}});
    }
    shapes["example#AddParent"] = shapes["example#Create"].clone();
    shapes["example#AddParent"]["traits"]["smithplates.codegen.sql#sqlDeriveInsert"]["targetTable"] =
        "example#Parent".into();
    shapes["example#Store"]["operations"]
        .as_array_mut()
        .unwrap()
        .push(json!({"target":"example#AddParent"}));
    let run = |input: &Value| generate(input, &config(), Path::new("."));
    run(&input).unwrap();
    input["shapes"]["example#Parent"]["members"]["groups"]["traits"]
        .as_object_mut()
        .unwrap()
        .remove("smithy.api#required");
    let err = run(&input).unwrap_err();
    assert!(
        err.message
            .contains("example#Created$groups: nullable UUID column example#Parent$groups"),
        "{err}"
    );
    input["shapes"]["example#Created"]["members"]["groups"]["traits"] = json!({});
    let output = run(&input).unwrap();
    let models = text(&output, "src/generated/example/models/store_models.py");
    assert!(models.contains("groups: list[Payload] | None"));
    assert!(models.contains("ids: dict[uuid.UUID, str | None] | None"));
}

#[test]
fn repeated_projection_targets_keep_member_uuid_and_sparse_traits() {
    let mut input = model();
    let shapes = &mut input["shapes"];
    let mut settings = config();
    settings["python"]["sql"]
        .as_object_mut()
        .unwrap()
        .retain(|key, _| key == "outputs");
    shapes["example#Choice"] =
        json!({"type":"union","members":{"label":{"target":"smithy.api#String"}}});
    shapes["example#Entry"]["members"]["choice"] =
        json!({"target":"example#Choice","traits":{"smithplates.codegen.sql#sqlJson":{}}});
    shapes["example#Payload"] = json!({"type":"structure","members":{}});
    for i in 0..1000 {
        shapes["example#Payload"]["members"][format!("text{i}")] =
            json!({"target":"smithy.api#String"});
    }
    for i in 0..300 {
        let key = format!("payload{i}");
        shapes["example#Entry"]["members"][&key] =
            json!({"target":"example#Payload","traits":{"smithplates.codegen.sql#sqlJson":{}}});
        shapes["example#Created"]["members"][&key] =
            json!({"target":"example#Payload","traits":{"smithy.api#required":{}}});
    }
    for key in ["label", "token"] {
        shapes["example#Entry"]["members"][key] = json!({"target":"smithy.api#String"});
        shapes["example#Created"]["members"][key] =
            json!({"target":"smithy.api#String","traits":{"smithy.api#required":{}}});
    }
    let run = |input: &Value| generate(input, &settings, Path::new("."));
    let output = run(&input).unwrap();
    let models = text(&output, "src/generated/example/models/store_models.py");
    assert!(models.contains("payload299: Payload\n"));
    assert!(models.contains("def validate_choice("));
    input["shapes"]["example#Entry"]["members"]["token"]["traits"] =
        json!({"smithplates.codegen.sql#sqlUuid":{}});
    assert!(
        run(&input)
            .unwrap_err()
            .message
            .contains("Created$token: nullable UUID column")
    );
    let shapes = &mut input["shapes"];
    shapes["example#Entry"]["members"]["token"]["traits"]["smithy.api#required"] = json!({});
    shapes["example#Ids"] = json!({"type":"list","member":{"target":"smithy.api#String","traits":{"smithplates.codegen.sql#sqlUuid":{}}}});
    for key in ["dense", "sparse"] {
        shapes["example#Entry"]["members"][key] =
            json!({"target":"example#Ids","traits":{"smithplates.codegen.sql#sqlJson":{}}});
        shapes["example#Created"]["members"][key] = json!({"target":"example#Ids"});
    }
    shapes["example#Entry"]["members"]["sparse"]["traits"]["smithy.api#sparse"] = json!({});
    assert!(
        run(&input)
            .unwrap_err()
            .message
            .contains("Created$sparse: incompatible UUID mapping")
    );
}

#[test]
fn wide_inline_uuid_models_use_one_module_binding_throughout() {
    let mut input = model();
    let shapes = &mut input["shapes"];
    for name in ["uuid", "uuid_"] {
        shapes[format!("other#{name}")] = json!({"type":"string"});
    }
    for i in 0..500 {
        shapes["example#Entry"]["members"][format!("token{i}")] = json!({"target":"smithy.api#String",
            "traits":{"smithplates.codegen.sql#sqlUuid":{}}});
    }
    let output = generate(&input, &config(), Path::new(".")).unwrap();
    for path in [
        "models/store_models.py",
        "store_protocol.py",
        "sqlite/store_aiosqlite.py",
        "postgres/store_psycopg.py",
    ] {
        let page = text(&output, &format!("src/generated/example/{path}"));
        assert_eq!(page.matches("import uuid as uuid__\n").count(), 1);
        assert!(page.contains("token499: uuid__.UUID | None"));
        assert!(!page.contains("uuid.UUID | None"));
    }
}
