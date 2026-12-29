mod plan;
mod tools;

use plan::{Plan, Target, actions};
use std::{env, process::ExitCode};

const HELP: &str = "\
cargo xtask {plan|doctor} [lint,test|lint|test] [--target TARGET]
  plan     Show validation steps in execution order
  doctor   Check the tools required by the selected steps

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

fn run(args: &[String]) -> Result<ExitCode, String> {
    if args.is_empty() || args.iter().any(|s| matches!(s.as_str(), "-h" | "--help")) {
        println!("{HELP}");
        return Ok(ExitCode::SUCCESS);
    }
    let plan = validation(&args[1..])?;
    match args[0].as_str() {
        "plan" => {
            for task in plan.tasks {
                println!("{task:?}");
            }
            Ok(ExitCode::SUCCESS)
        }
        "doctor" => Ok(if tools::doctor(&plan) {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        }),
        name => Err(format!("unknown task: {name}")),
    }
}

fn main() -> ExitCode {
    run(&env::args().skip(1).collect::<Vec<_>>()).unwrap_or_else(|error| {
        eprintln!("error: {error}\n{HELP}");
        ExitCode::from(2)
    })
}

#[cfg(test)]
mod tests;
