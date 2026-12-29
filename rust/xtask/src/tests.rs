use super::*;
use plan::{Action::*, Task::*};

fn plan(args: &str) -> Plan {
    validation(
        &args
            .split_whitespace()
            .map(String::from)
            .collect::<Vec<_>>(),
    )
    .unwrap()
}

#[test]
fn normalize_actions_and_keep_first_occurrence_order() {
    assert_eq!(actions("test, build,lint,TEST").unwrap(), [Test, Lint]);
    assert_eq!(
        plan("test,build --target=PLUGIN").tasks,
        [Generator(Test), Generator(Lint)]
    );
    for args in [
        "--target",
        "--target=",
        "--target java",
        "lint test",
        ",",
        "--invalid",
        "test,bad",
    ] {
        assert!(
            validation(
                &args
                    .split_whitespace()
                    .map(String::from)
                    .collect::<Vec<_>>()
            )
            .is_err(),
            "{args}"
        );
    }
}

#[test]
fn nix_default_covers_the_workspace_and_fixtures_without_writing_examples() {
    let core = plan("--target core");
    assert!(core.tasks.contains(&Generator(Test)));
    assert!(core.tasks.iter().any(|task| matches!(task, Fresh(_))));
    assert!(
        !core
            .tasks
            .iter()
            .any(|task| matches!(task, BuildExample(_) | Example(..)))
    );
}

#[test]
fn full_plan_builds_once_and_runs_lint_on_fresh_files() {
    let plan = plan("");
    assert_eq!(
        plan.tasks.iter().filter(|step| **step == BuildCli).count(),
        1
    );
    assert!(plan.tasks.contains(&Fresh(&[
        "java",
        "python",
        "typescript",
        "rust",
        "python-otel"
    ])));
    assert!(!plan.tasks.iter().any(|step| matches!(step, Tracked(..))));
    assert_eq!(
        plan.tasks
            .iter()
            .filter(|step| matches!(step, BuildExample(_)))
            .count(),
        1
    );
    assert_eq!(
        plan.tasks
            .iter()
            .filter(|step| matches!(step, Example(..)))
            .count(),
        4
    );
}

#[test]
fn sql_filters_compare_every_dialect_then_run_tracked_tests() {
    for (target, dialect) in [
        ("python/db", None),
        ("python/db/sqlite", Some("sqlite")),
        ("python/db/postgres", Some("postgres")),
    ] {
        assert_eq!(
            plan(&format!("--target {target}")).tasks,
            [
                Tracked(Lint, "python/db", dialect),
                BuildCli,
                Project,
                Compare("python/sql-*".into()),
                Tracked(Test, "python/db", dialect)
            ]
        );
    }
}

#[test]
fn check_tools_in_the_selected_project() {
    let tools = plan("--target typescript").tools();
    assert!(!tools.contains("npx"));
    assert!(tools.contains("javac"));
    assert!(plan("--target examples/typescript").tools().contains("npx"));
    assert!(plan("--target rust").tools().contains("client/rustfmt"));
}

#[test]
fn focused_language_selection() {
    assert_eq!(
        plan("lint --target templates").tasks,
        [
            Tracked(Lint, "python", None),
            Tracked(Lint, "typescript", None),
            Tracked(Lint, "rust", None)
        ]
    );
    assert_eq!(
        plan("--target python").tasks.last(),
        Some(&Fresh(&["python", "python-otel"]))
    );
    for lang in ["rust", "typescript"] {
        assert_eq!(
            plan(&format!("--target {lang}")).tasks[2],
            Compare(format!("{lang}/*"))
        );
    }
}

#[test]
fn python_tests_require_a_fresh_reference_client() {
    assert_eq!(
        plan("test --target examples/python").tasks,
        [
            BuildCli,
            BuildExample("python"),
            BuildExample("openapi-reference-python"),
            Example(Test, "python")
        ]
    );
    assert!(
        !plan("lint --target examples/python")
            .tools()
            .contains("curl")
    );
}

#[test]
fn docker_is_only_needed_for_selected_integration_tests() {
    for (target, needed) in [
        ("all", true),
        ("templates", true),
        ("python", true),
        ("python/db", true),
        ("python/db/postgres", true),
        ("examples", true),
        ("examples/python", true),
        ("generator", false),
        ("rust", false),
        ("typescript", false),
        ("examples/typescript", false),
        ("python/db/sqlite", false),
    ] {
        assert_eq!(
            plan(&format!("--target {target}"))
                .tools()
                .contains("docker"),
            needed,
            "{target}"
        );
        assert!(
            !plan(&format!("lint --target {target}"))
                .tools()
                .contains("docker"),
            "{target}"
        );
    }
}
