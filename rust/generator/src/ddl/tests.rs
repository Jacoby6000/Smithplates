use super::migrations;
use serde_json::{Value, json};

mod diff;

fn settings() -> Value {
    json!({
        "sqlite": {"enable": true, "migrationLocation": "db/local/"},
        "postgres": {"enable": true, "migrationLocation": "db/remote\\"}
    })
}

fn model(mut shapes: Value) -> Value {
    for scalar in [
        "String",
        "Integer",
        "Long",
        "Timestamp",
        "Boolean",
        "Document",
        "Blob",
        "Float",
    ] {
        shapes[format!("smithy.api#{scalar}")] = json!({"type": scalar.to_lowercase()});
    }
    json!({"smithy": "2.0", "shapes": shapes})
}

fn table(name: &str, members: Value) -> Value {
    json!({
        "type": "structure",
        "traits": {"smithplates.codegen.sql#sqlTable": {"name": name}},
        "members": members
    })
}

fn id() -> Value {
    json!({"target": "smithy.api#Integer", "traits": {"smithplates.codegen.sql#sqlPrimaryKey": {}}})
}

fn fk(target: &str) -> Value {
    json!({"target": "smithy.api#String", "traits": {
        "smithplates.codegen.sql#sqlForeignKey": {"references": target}
    }})
}

#[test]
fn initial_migrations_use_dialect_paths_and_inline_identity() {
    let mut key = id();
    key["traits"]["smithplates.codegen.sql#sqlAutoIncrement"] = json!({});
    let model = model(json!({
        "app#Row": table("rows", json!({"id": key})),
        "app#Ignored": {"type": "structure"}
    }));
    let mut sql = settings();
    sql["outputs"] = json!([{"services": ["Unrelated"]}, {"services": ["Other"]}]);
    let files = migrations(&model, &sql).unwrap();
    assert_eq!(files.len(), 2);
    assert_eq!(files[0].0, "db/local/v1_initial_schema.sql");
    assert_eq!(files[1].0, "db/remote/v1_initial_schema.sql");
    assert_eq!(
        files[0].1,
        "-- app#Row\nCREATE TABLE rows (\n    id INTEGER NOT NULL PRIMARY KEY AUTOINCREMENT\n);"
    );
    assert_eq!(
        files[1].1,
        "-- app#Row\nCREATE TABLE rows (\n    id INTEGER GENERATED ALWAYS AS IDENTITY PRIMARY KEY\n);"
    );
    sql["sqlite"] = json!({"migrationLocation":"unused.sql"});
    assert_eq!(migrations(&model, &sql).unwrap(), files[1..]);
    sql["postgres"]["enable"] = false.into();
    assert!(migrations(&model, &sql).unwrap().is_empty());
}

#[test]
fn validates_dialects_even_when_the_schema_is_empty() {
    let model = model(json!({}));
    assert!(migrations(&model, &settings()).unwrap().is_empty());
    let invalid = json!({
        "sqlite": {"enable": true},
        "postgres": {"enable": true, "migrationLocation": "schema.sql"}
    });
    let error = migrations(&model, &invalid).unwrap_err();
    assert!(error.contains("sql.sqlite requires `migrationLocation`"));
    assert!(error.contains("sql.postgres `migrationLocation` must be a directory"));
    for invalid in [
        json!([true, "db"]),
        json!({"enabled":true}),
        json!({"enable":1}),
        json!({"migrationLocation":true}),
    ] {
        assert!(migrations(&model, &json!({"sqlite":invalid})).is_err());
    }
}

#[test]
fn maps_aliases_blobs_documents_and_explicit_json_aggregates() {
    let mut shapes = json!({
        "app#Alias": {"type":"string", "traits":{"smithplates.codegen.sql#sqlUuid":{}}},
        "app#Content": table("content", json!({
            "id":id(),
            "external":{"target":"app#Alias"},
            "active":{"target":"smithy.api#Boolean"},
            "data":{"target":"smithy.api#Blob"},
            "metadata":{"target":"smithy.api#Document"}
        }))
    });
    for kind in ["structure", "map", "union", "list"] {
        let id = format!("app#{kind}");
        shapes[&id] = json!({"type":kind});
        shapes["app#Content"]["members"][format!("{kind}_value")] = json!({
            "target":id, "traits":{"smithplates.codegen.sql#sqlJson":{}}
        });
    }
    let mut model = model(shapes);
    let files = migrations(&model, &settings()).unwrap();
    let sqlite = &files[0].1;
    let postgres = &files[1].1;
    assert!(sqlite.contains("external TEXT,\n    active TEXT,\n    data BLOB,"));
    assert!(postgres.contains("external UUID,\n    active BOOLEAN,\n    data BYTEA,"));
    assert_eq!(postgres.matches(" JSONB,").count(), 5);
    assert_eq!(sqlite.matches(" TEXT,").count(), 7);
    model["shapes"]["app#Content"]["members"]["union_value"]["traits"] = json!({});
    let error = migrations(&model, &settings()).unwrap_err();
    assert!(error.contains("Unsupported SQL column target app#union"));
}

#[test]
fn orders_columns_and_indexes_and_resolves_member_overrides() {
    let model = model(json!({
        "app#Code": {"type": "string", "traits": {"smithplates.codegen.sql#sqlVarchar": {"maxLength": 12}}},
        "app#Instant": {"type": "timestamp", "traits": {"smithy.api#timestampFormat": "epoch-seconds"}},
        "app#Item": table("items", json!({
            "updated": {"target":"app#Instant", "traits":{
                "smithplates.codegen.sql#sqlUpdatedTimestamp":{}, "smithy.api#timestampFormat":"date-time"
            }},
            "code": {"target":"app#Code", "traits":{
                "smithplates.codegen.sql#sqlColumnIndex":{"index":-1},
                "smithplates.codegen.sql#sqlColumn":{"name":"short_code"},
                "smithplates.codegen.sql#sqlIndex":{"name":"by_code"},
                "smithplates.codegen.sql#sqlVarchar":{"maxLength":4},
                "smithplates.codegen.sql#sqlPrimaryKey":{}
            }},
            "created":{"target":"app#Instant", "traits":{"smithplates.codegen.sql#sqlCreatedTimestamp":{}}},
            "id": id(),
            "external":{"target":"app#Code","traits":{
                "smithy.api#required":{}, "smithplates.codegen.sql#sqlUniqueIndex":{"name":" "}
            }}
        }))
    }));
    let files = migrations(&model, &settings()).unwrap();
    let sqlite = &files[0].1;
    let postgres = &files[1].1;
    assert!(sqlite.contains("external TEXT NOT NULL CHECK(length(external) <= 12)"));
    assert!(sqlite.contains("short_code TEXT NOT NULL CHECK(length(short_code) <= 4)"));
    assert!(sqlite.contains("created REAL NOT NULL DEFAULT (unixepoch('subsec'))"));
    assert!(
        postgres.contains("external VARCHAR(12) NOT NULL,\n    short_code VARCHAR(4) NOT NULL,")
    );
    assert!(postgres.contains("created DECIMAL(13, 3) NOT NULL DEFAULT ROUND(EXTRACT(EPOCH FROM CURRENT_TIMESTAMP)::numeric, 3),\n    updated TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP"));
    for (_, sql) in files {
        assert!(sql.ends_with(concat!(
            "PRIMARY KEY (id, short_code)\n);\n\n",
            "-- app#Item\nCREATE UNIQUE INDEX uidx_items_external ON items (external);\n\n",
            "-- app#Item\nCREATE INDEX by_code ON items (short_code);"
        )));
    }
}

#[test]
fn sqlite_parenthesizes_generated_epoch_defaults() {
    let model = model(json!({
        "app#Event": table("events", json!({
            "id": id(),
            "created": {"target": "smithy.api#Timestamp", "traits": {
                "smithplates.codegen.sql#sqlCreatedTimestamp": {},
                "smithy.api#timestampFormat": "epoch-seconds"
            }},
            "updated": {"target": "smithy.api#Timestamp", "traits": {
                "smithplates.codegen.sql#sqlUpdatedTimestamp": {},
                "smithy.api#timestampFormat": "epoch-seconds"
            }}
        }))
    }));
    let files = migrations(&model, &settings()).unwrap();
    // A bare unixepoch(...) call fails to parse in SQLite's CREATE TABLE.
    for name in ["created", "updated"] {
        let expected = format!("{name} REAL NOT NULL DEFAULT (unixepoch('subsec')),");
        assert!(files[0].1.lines().any(|line| line.trim() == expected));
    }
}

#[test]
fn escapes_enum_labels_and_orders_by_member_name() {
    let model = model(json!({
        "app.db#Choice": {"type":"enum", "members":{
            "Z":{}, "A":{"traits":{"smithy.api#enumValue":"wasn't"}}
        }},
        "app.db#Level":{"type":"intEnum","members":{
            "Z":{"traits":{"smithy.api#enumValue":-1}}, "A":{"traits":{"smithy.api#enumValue":5}}
        }},
        "app.db#Entry": table("entries", json!({
            "id": id(), "first":{"target":"app.db#Choice"}, "second":{"target":"app.db#Choice"},
            "level":{"target":"app.db#Level"}
        }))
    }));
    let files = migrations(&model, &settings()).unwrap();
    assert!(
        files[0]
            .1
            .contains("first TEXT CHECK(first IN ('wasn''t', 'Z'))")
    );
    assert_eq!(files[1].1.matches("CREATE TYPE").count(), 1);
    assert!(
        files[1].1.starts_with(
            "-- app.db#Choice\nCREATE TYPE app_db_choice AS ENUM ('wasn''t', 'Z');\n\n"
        )
    );
    for (_, sql) in files {
        assert!(sql.contains("level INTEGER CHECK(level IN (5, -1))"));
    }
}

#[test]
fn uuid_keys_follow_renamed_foreign_key_chains_and_stop_at_cycles() {
    let mut middle = fk("app#Root");
    middle["traits"]["smithplates.codegen.sql#sqlPrimaryKey"] = json!({});
    middle["traits"]["smithplates.codegen.sql#sqlColumn"] = json!({"name":"middle_pk"});
    let mut parent = fk("app#Middle");
    parent["traits"]["smithplates.codegen.sql#sqlForeignKey"]["column"] = "middle_pk".into();
    let mut cyclic = fk("app#Cycle");
    cyclic["traits"]["smithplates.codegen.sql#sqlPrimaryKey"] = json!({});
    let model = model(json!({
        "app#Root":table("roots", json!({"id":{"target":"smithy.api#String","traits":{
            "smithplates.codegen.sql#sqlAutoUuid":{}, "smithplates.codegen.sql#sqlPrimaryKey":{}
        }}})),
        "app#Middle":table("middles", json!({"id":middle})),
        "app#Child":table("children", json!({"id":id(), "parent":parent})),
        "app#Cycle":table("cycles", json!({"id":cyclic}))
    }));
    let files = migrations(&model, &settings()).unwrap();
    assert!(
        files[1]
            .1
            .contains("parent UUID /* FK -> middles (middle_pk) */")
    );
    assert!(files[1].1.contains("middle_pk UUID NOT NULL"));
    assert_eq!(files[1].1.matches("gen_random_uuid()").count(), 1);
    let shapes = &model["shapes"];
    let ddl = super::Schema::extract(&model).unwrap();
    assert!(
        ddl.sources
            .uuid_member(shapes, &shapes["app#Child"]["members"]["parent"])
    );
    assert!(
        !ddl.sources
            .uuid_member(shapes, &shapes["app#Cycle"]["members"]["id"])
    );
}

#[test]
fn ddl_and_python_scan_each_foreign_key_target_and_column_once() {
    use super::schema::Revision;

    let mut explicit = fk("app#Parent");
    explicit["traits"]["smithplates.codegen.sql#sqlForeignKey"]["column"] = "pk".into();
    let mut missing = explicit.clone();
    missing["traits"]["smithplates.codegen.sql#sqlForeignKey"]["column"] = "missing".into();
    let mut local = missing.clone();
    local["traits"]["smithplates.codegen.sql#sqlUuid"] = json!({});
    let model = model(json!({
        "app#Parent": table("parents", json!({"key":{"target":"app#Id","traits":{
            "smithplates.codegen.sql#sqlPrimaryKey":{},
            "smithplates.codegen.sql#sqlColumn":{"name":"pk"}
        }}})),
        "app#Id":{"type":"string","traits":{"smithplates.codegen.sql#sqlUuid":{}}},
        "app#Other": table("others", json!({"id":id()})),
        "app#Child": table("children", json!({
            "id":id(), "a":explicit, "b":explicit, "c":fk("app#Parent"), "d":fk("app#Parent"),
            "text":missing, "uuid":local, "other":fk("app#Other")
        }))
    }));
    let shapes = &model["shapes"];
    for revision in [Revision::Legacy, Revision::Current] {
        let ddl = super::Schema::extract_for(&model, revision).unwrap();
        assert_eq!(ddl.sources.scans.get(), 4);
        let child = ddl.tables().iter().find(|t| t.id == "app#Child").unwrap();
        for column in &child.columns {
            let member = &shapes["app#Child"]["members"][column.member];
            let (target, uuid) = match column.member {
                "id" | "other" => ("smithy.api#Integer", false),
                "text" => ("smithy.api#String", false),
                "uuid" => ("smithy.api#String", true),
                _ => ("app#Id", true),
            };
            assert_eq!(column.type_target, target);
            assert_eq!(ddl.sources.uuid_member(shapes, member), uuid);
        }
        assert_eq!(ddl.sources.scans.get(), 4);
    }
}

#[test]
fn ddl_memoizes_positive_and_negative_suffixes_for_python_in_either_order() {
    const SIZE: usize = 400;
    for uuid in [false, true] {
        for reverse in [false, true] {
            let mut shapes = json!({});
            for n in 0..SIZE {
                let i = if reverse { SIZE - n - 1 } else { n };
                let mut key = if i == 0 {
                    json!({"target":"smithy.api#String","traits":{}})
                } else {
                    fk(&format!("app#Row{}", i - 1))
                };
                key["traits"]["smithplates.codegen.sql#sqlPrimaryKey"] = json!({});
                if i == 0 && uuid {
                    key["traits"]["smithplates.codegen.sql#sqlUuid"] = json!({});
                }
                shapes[format!("app#Row{i}")] = table(&format!("rows{i}"), json!({"id":key}));
            }
            let model = model(shapes);
            let ddl = super::Schema::extract(&model).unwrap();
            let shapes = &model["shapes"];
            for i in 1..SIZE {
                let current = &shapes[format!("app#Row{i}")]["members"]["id"];
                let prior = &shapes[format!("app#Row{}", i - 1)]["members"]["id"];
                let (source, uncached) = ddl.sources.resolve(shapes, prior);
                assert!(uncached.is_empty(), "uncached FK path at {i}");
                let expected = if uuid {
                    &shapes["app#Row0"]["members"]["id"]
                } else {
                    prior
                };
                assert!(std::ptr::eq(source, expected));
                assert_eq!(ddl.sources.uuid_member(shapes, current), uuid);
            }
        }
    }
}

#[test]
fn reject_conflicting_uuid_storage_and_foreign_key_types() {
    let uuid = json!({"target":"smithy.api#String","traits":{
        "smithplates.codegen.sql#sqlUuid":{},
        "smithplates.codegen.sql#sqlVarchar":{"maxLength":36}
    }});
    let mut reference = fk("app#Parent");
    reference["traits"]["smithplates.codegen.sql#sqlUuid"] = json!({});
    let model = model(json!({
        "app#Parent":table("parents", json!({"id":id()})),
        "app#Child":table("children", json!({"id":id(), "code":uuid, "parent":reference}))
    }));
    let error = migrations(&model, &settings()).unwrap_err();
    assert!(error.contains("conflicts with @sqlVarchar"));
    assert!(error.contains("Incompatible UUID foreign key"));
}

#[test]
fn foreign_keys_inherit_physical_types_and_keep_dialect_specific_order() {
    let mut by_code = fk("app#Parent");
    by_code["traits"]["smithplates.codegen.sql#sqlForeignKey"]["column"] = "ref_code".into();
    let model = model(json!({
        "app#Child":table("children", json!({"id":id(),"z":fk("app#Parent"),"a":by_code})),
        "app#Parent":table("parents", json!({
            "primary":{"target":"smithy.api#String","traits":{
                "smithplates.codegen.sql#sqlColumn":{"name":"pk"},
                "smithplates.codegen.sql#sqlAutoUuid":{}, "smithplates.codegen.sql#sqlPrimaryKey":{}
            }},
            "code":{"target":"smithy.api#Long","traits":{
                "smithplates.codegen.sql#sqlColumn":{"name":"ref_code"},
                "smithplates.codegen.sql#sqlUniqueIndex":{}
            }},
            "self_id":fk("app#Parent")
        }))
    }));
    let files = migrations(&model, &settings()).unwrap();
    let sqlite = &files[0].1;
    let postgres = &files[1].1;
    assert!(sqlite.contains("FOREIGN KEY (z) REFERENCES parents (pk),\n    FOREIGN KEY (a) REFERENCES parents (ref_code)"));
    assert!(postgres.contains("pk UUID NOT NULL DEFAULT gen_random_uuid()"));
    assert!(postgres.contains("z UUID /* FK -> parents (pk) */"));
    assert!(postgres.contains("a BIGINT /* FK -> parents (ref_code) */"));
    assert_eq!(postgres.matches("gen_random_uuid()").count(), 1);
    assert_eq!(
        postgres
            .lines()
            .filter_map(|line| line.trim().strip_prefix("ADD CONSTRAINT "))
            .collect::<Vec<_>>(),
        ["fk_children_a", "fk_children_z", "fk_parents_self_id"]
    );
    for (_, sql) in files {
        assert!(sql.starts_with("-- app#Parent\nCREATE TABLE parents"));
        assert!(sql.contains("FOREIGN KEY (self_id) REFERENCES parents (pk)"));
    }
}

#[test]
fn dependency_levels_precede_the_cyclic_remainder() {
    let model = model(json!({
        "app#B":table("b", json!({"id":id(),"a":fk("app#A")})),
        "app#A":table("a", json!({"id":id(),"b":fk("app#B")})),
        "app#C":table("c", json!({"id":id(),"d1":fk("app#D"),"d2":fk("app#D")})),
        "app#Z":table("z", json!({"id":id()})),
        "app#D":table("d", json!({"id":id()}))
    }));
    for (_, sql) in migrations(&model, &settings()).unwrap() {
        let tables: Vec<_> = sql
            .lines()
            .filter_map(|line| line.strip_prefix("CREATE TABLE "))
            .collect();
        assert_eq!(tables, ["d (", "z (", "c (", "a (", "b ("]);
    }
}

#[test]
fn validates_tables_and_accumulates_independent_errors_with_dialects_disabled() {
    let model = model(json!({
        "app#Missing":table("missing", json!({})),
        "app#Empty":table("   ", json!({"id":id()})),
        "app#Duplicate":table("dup",json!({
            "z":{"target":"smithy.api#Timestamp","traits":{"smithplates.codegen.sql#sqlUpdatedTimestamp":{}}},
            "a":{"target":"smithy.api#Integer","traits":{"smithplates.codegen.sql#sqlColumnIndex":{"index":2147483647}}}
        })),
        "app#Conflict":table("conflict", json!({"col":{"traits":{
            "smithplates.codegen.sql#sqlIndex":{}, "smithplates.codegen.sql#sqlUniqueIndex":{}
        }}})),
        "app#Composite":table("composite",json!({"a":id(),"b":id()})),
        "app#Invalid":table("invalid", json!({
            "id":id(), "other":fk("app#Absent"), "ambiguous":fk("app#Composite"),
            "str":{"target":"smithy.api#String","traits":{"smithplates.codegen.sql#sqlJson":{}}},
            "num":{"target":"smithy.api#Integer","traits":{"smithplates.codegen.sql#sqlUuid":{}}},
            "flag":{"target":"smithy.api#Boolean","traits":{"smithplates.codegen.sql#sqlVarchar":{"maxLength":1}}},
            "when":{"target":"smithy.api#Timestamp","traits":{"smithy.api#timestampFormat":"http-date"}},
            "ratio":{"target":"smithy.api#Float"}
        }))
    }));
    let error = migrations(&model, &json!({})).unwrap_err();
    for msg in [
        "Structure app#Missing mapped to table 'missing' has no @sqlPrimaryKey member",
        "Missing sqlTable.name on structure app#Empty",
        "Duplicate @sqlColumnIndex value 2147483647 on app#Duplicate members a, z",
        "sqlIndex and sqlUniqueIndex on app#Conflict member 'col' are mutually exclusive",
        "Invalid foreign key reference 'app#Absent' on app#Invalid member 'other'",
        "Structure app#Composite mapped to table 'composite' has no @sqlPrimaryKey member",
        "@sqlJson on table 'invalid' member 'str'",
        "@sqlUuid on table 'invalid' member 'num'",
        "@sqlVarchar on table 'invalid' member 'flag'",
        "@timestampFormat \"http-date\" is not supported for SQL columns",
        "Unsupported SQL column target smithy.api#Float",
    ] {
        assert!(error.contains(msg), "missing {msg} in {error}");
    }
}
