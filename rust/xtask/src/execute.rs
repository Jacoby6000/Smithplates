use crate::plan::{Action, Plan, Task};
use std::{
    ffi::OsString,
    path::Path,
    process::{Command, ExitCode},
    time::{SystemTime, UNIX_EPOCH},
};

pub type Result = std::result::Result<(), ExitCode>;

pub fn check(command: &mut Command) -> Result {
    match command.status() {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => {
            eprintln!("error: {command:?}: {status}");
            Err(ExitCode::from(status.code().unwrap_or(1) as u8))
        }
        Err(error) => {
            eprintln!("error: {command:?}: {error}");
            Err(ExitCode::FAILURE)
        }
    }
}

pub fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
}

pub fn cargo(args: &[&str]) -> Result {
    check(
        Command::new("cargo")
            .current_dir(root().join("rust"))
            .args(args),
    )
}

fn runner(action: Action) -> &'static str {
    match action {
        Action::Lint => "run-linters.sh",
        Action::Test => "run-tests.sh",
    }
}

pub fn run(plan: &Plan, installed: Option<OsString>) -> Result {
    let local = root().join("rust/target/debug/smithplates");
    let binary = installed.as_deref().unwrap_or(local.as_os_str());
    let id = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let report = root().join(format!("rust/target/rust-parity/run.{id}"));
    let script = |path: &str| {
        let mut cmd = Command::new(root().join(path));
        cmd.current_dir(root()).env("SMITHPLATES_BIN", binary);
        cmd
    };
    for task in &plan.tasks {
        eprintln!("==> {task:?}");
        match *task {
            Task::Generator(Action::Lint) => {
                cargo(&["fmt", "--all", "--check"])?;
                cargo(&[
                    "clippy",
                    "--workspace",
                    "--all-targets",
                    "--locked",
                    "--",
                    "-D",
                    "warnings",
                ])?;
            }
            Task::Generator(Action::Test) => cargo(&["test", "--workspace", "--locked"])?,
            Task::BuildCli => {
                if installed.is_none() {
                    cargo(&[
                        "build",
                        "--locked",
                        "--bin",
                        "smithplates",
                        "--target-dir",
                        "target",
                    ])?;
                }
            }
            Task::Project => check(&mut script("scripts/rust-parity/project.sh"))?,
            Task::Compare(ref pattern) => {
                std::fs::create_dir_all(report.parent().unwrap()).map_err(|error| {
                    eprintln!("error: cannot prepare {}: {error}", report.display());
                    ExitCode::FAILURE
                })?;
                check(
                    script("scripts/rust-parity/compare.sh")
                        .arg("--report-dir")
                        .arg(&report)
                        .arg(pattern),
                )?;
            }
            Task::Fresh(languages) => check(
                script("scripts/rust-parity/run-harnesses.sh")
                    .arg(&report)
                    .args(languages),
            )?,
            Task::Tracked(action, lang, dialect) => {
                let name = lang.strip_suffix("/db").unwrap_or(lang);
                let mut cmd = script(&format!(
                    "language-test-harnesses/{name}/{}",
                    runner(action)
                ));
                cmd.env_remove("SMITHYSTACHE_PYTHON_SERVICE_TYPE")
                    .env_remove("SMITHYSTACHE_PYTHON_IMPL");
                if lang == "python/db" {
                    cmd.env("SMITHYSTACHE_PYTHON_SERVICE_TYPE", "db");
                }
                if let Some(db) = dialect {
                    cmd.env("SMITHYSTACHE_PYTHON_IMPL", db);
                }
                check(&mut cmd)?;
            }
            Task::BuildExample(project) => {
                check(script("scripts/run-example-build.sh").arg(project))?
            }
            Task::Example(action, lang) => check(&mut script(&format!(
                "example/scripts/{lang}/{}",
                runner(action)
            )))?,
            Task::Docs => check(&mut script("scripts/check-docs.sh"))?,
        }
    }
    Ok(())
}
