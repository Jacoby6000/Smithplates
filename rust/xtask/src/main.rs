mod execute;
mod plan;
mod tools;

use plan::{Action, Plan, Target, Task, actions};
use std::{env, process::ExitCode};

const HELP: &str = "\
cargo xtask validate [lint,test|lint|test] [--target TARGET] [--dry-run]
  ./validate accepts the same options at the repository root.
  Set SMITHYSTACHE_VALIDATE_BACKEND=local|nix|docker for ./validate.
  plan     Show validation steps in execution order
  doctor   Check the tools required by the selected steps
  golden [GLOB]    Project all inputs and compare matching fixtures
  examples {build|lint|test|check} [all|python|typescript]
  docs     Check guide links, embeds and executable tutorials

Targets: all (default), generator (alias plugin), templates, python,
         python/db, python/db/sqlite, python/db/postgres, typescript, rust,
         examples, examples/python, examples/typescript
Actions: lint (alias build), test. Default: lint,test";

fn validation(args: &[String]) -> Result<Plan, String> {
    let mut args = args.iter();
    let mut target = Target::All;
    let mut spec = None;
    while let Some(arg) = args.next() {
        if arg == "--target" {
            target = Target::parse(args.next().ok_or("--target requires a value")?)?;
        } else if let Some(name) = arg.strip_prefix("--target=") {
            target = Target::parse(name)?;
        } else if arg.starts_with('-') || spec.is_some() {
            return Err(format!("unexpected argument: {arg}"));
        } else {
            spec = Some(arg.as_str());
        }
    }
    Ok(Plan::validation(
        target,
        &actions(spec.unwrap_or("lint,test"))?,
    ))
}

fn example_plan(args: &[String]) -> Result<Plan, String> {
    let [mode, rest @ ..] = args else {
        return Err("examples requires a command".into());
    };
    let project = match rest.first().map(String::as_str).unwrap_or("all") {
        "all" => "all",
        "python" => "python",
        "typescript" => "typescript",
        "python-otel" if mode == "build" => "python-otel",
        "openapi-reference-python" if mode == "build" => "openapi-reference-python",
        other => return Err(format!("unknown example: {other}")),
    };
    if rest.len() > 1 {
        return Err("expected one example".into());
    }
    match mode.as_str() {
        "build" => Ok(Plan {
            tasks: vec![Task::BuildCli, Task::BuildExample(project)],
        }),
        "lint" | "test" | "check" => Ok(Plan::validation(
            Target::Examples(project),
            match mode.as_str() {
                "lint" => &[Action::Lint],
                "test" => &[Action::Test],
                _ => &[Action::Lint, Action::Test],
            },
        )),
        _ => Err(format!("unknown example command: {mode}")),
    }
}

fn run(args: &[String]) -> Result<ExitCode, String> {
    if args.is_empty() || args.iter().any(|s| matches!(s.as_str(), "-h" | "--help")) {
        if args.first().is_some_and(|s| s == "socket") {
            println!("none");
        } else {
            println!("{HELP}");
        }
        return Ok(ExitCode::SUCCESS);
    }
    let command = args[0].as_str();
    let mut options = args[1..].to_vec();
    let dry = options.iter().any(|arg| arg == "--dry-run");
    options.retain(|arg| arg != "--dry-run");
    let plan = match command {
        "validate" | "plan" | "doctor" | "socket" => validation(&options)?,
        "golden" if options.len() <= 1 => {
            let mut plan = Plan::default();
            let pattern = options.first().map(String::as_str).unwrap_or("*");
            if pattern.starts_with('-') || pattern.is_empty() {
                return Err("expected a fixture glob".into());
            }
            plan.golden(pattern);
            plan
        }
        "examples" => example_plan(&options)?,
        "docs" if options.is_empty() => Plan {
            tasks: vec![Task::BuildCli, Task::Docs],
        },
        _ => return Err(format!("unknown task or invalid arguments: {command}")),
    };
    if command == "socket" {
        println!(
            "{}",
            if !dry && plan.tools().contains("docker") {
                "required"
            } else {
                "none"
            }
        );
    } else if command == "plan" || dry {
        for task in plan.tasks {
            println!("{task:?}");
        }
    } else if command == "doctor" {
        if !tools::doctor(&plan) {
            return Ok(ExitCode::FAILURE);
        }
    } else {
        let installed = matches!(command, "examples" | "docs")
            .then(|| env::var_os("SMITHPLATES_BIN"))
            .flatten()
            .filter(|s| !s.is_empty());
        if let Err(code) = execute::run(&plan, installed) {
            return Ok(code);
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn main() -> ExitCode {
    run(&env::args().skip(1).collect::<Vec<_>>()).unwrap_or_else(|error| {
        eprintln!("error: {error}\n{HELP}");
        ExitCode::from(2)
    })
}

#[cfg(test)]
mod tests;
