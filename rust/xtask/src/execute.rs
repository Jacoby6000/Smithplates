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

pub(crate) fn command(program: &str) -> Command {
    let mut cmd = Command::new(program);
    cmd.current_dir(root());
    cmd
}

pub(crate) fn cargo() -> Command {
    let mut cmd = Command::new("cargo");
    cmd.current_dir(root().join("rust"));
    cmd
}

pub(crate) fn check_workspace(action: Action, manifest_arg: Option<&str>) -> Result {
    let scope = manifest_arg.unwrap_or("--workspace");
    match action {
        Action::Lint => {
            check(cargo().args(["fmt", manifest_arg.unwrap_or("--all"), "--check"]))?;
            check(
                cargo()
                    .args(["clippy", scope, "--all-targets", "--locked"])
                    .args(["--", "-D", "warnings"]),
            )
        }
        Action::Test => check(cargo().args(["test", scope, "--locked"])),
    }
}

fn runner(action: Action) -> &'static str {
    match action {
        Action::Lint => "run-linters.sh",
        Action::Test => "run-tests.sh",
    }
}

pub fn run(plan: &Plan, installed: Option<OsString>) -> Result {
    let local = format!(
        "rust/target/debug/smithplates{}",
        std::env::consts::EXE_SUFFIX
    );
    let local = Path::new(&local);
    let binary = installed.as_deref().unwrap_or(local.as_os_str());
    let id = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let report = format!("rust/target/rust-parity/run.{id}");
    let script = |path: &str| {
        let mut cmd = command("bash");
        cmd.arg(path).env("SMITHPLATES_BIN", binary);
        cmd
    };
    for task in &plan.tasks {
        eprintln!("==> {task:?}");
        match *task {
            Task::Generator(action) => check_workspace(action, None)?,
            Task::BuildCli if installed.is_some() => continue,
            Task::BuildCli => check(
                cargo()
                    .args(["build", "--locked", "--bin", "smithplates"])
                    .args(["--target-dir", "target"]),
            )?,
            Task::Project => check(&mut script("scripts/parity/project.sh"))?,
            Task::Compare(ref pattern) => {
                std::fs::create_dir_all(root().join("rust/target/rust-parity")).map_err(
                    |error| {
                        eprintln!("error: cannot prepare {report}: {error}");
                        ExitCode::FAILURE
                    },
                )?;
                check(
                    script("scripts/parity/compare.sh")
                        .arg("--report-dir")
                        .arg(&report)
                        .arg(pattern),
                )?;
            }
            Task::Fresh(languages) => check(
                script("scripts/parity/run-harnesses.sh")
                    .arg(&report)
                    .args(languages),
            )?,
            Task::Tracked(action, lang, dialect) => {
                let name = lang.strip_suffix("/db").unwrap_or(lang);
                let mut cmd = script(&format!(
                    "language-test-harnesses/{name}/{}",
                    runner(action)
                ));
                // Tracked SQL tests invoke the CLI from the harness directory.
                cmd.env("SMITHPLATES_BIN", root().join(local))
                    .env_remove("SMITHYSTACHE_PYTHON_SERVICE_TYPE")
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
            Task::Docs => check(&mut script("scripts/docs/check-docs.sh"))?,
        }
    }
    Ok(())
}
