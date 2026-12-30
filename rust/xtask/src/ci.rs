use crate::{
    execute::{self, Result, cargo, check, command, root},
    plan::{Action, Plan, Target, Task},
    tools,
};
use std::{
    path::Path,
    process::{Command, ExitCode},
    time::Instant,
};

fn regressions(binary: &Path) -> Result {
    check(command("bash").arg("scripts/ci/test_jobs.sh"))?;
    check(command("python3").args(["-B", "scripts/ci/test_cargo_cache.py"]))?;
    for suite in ["validation", "preparation", "docker-image-cache"] {
        check(command("bash").arg(format!("scripts/tests/{suite}.sh")))?;
    }
    check(command("python3").args(["-B", "scripts/benchmark/test_scale.py"]))?;
    check(
        command("uv")
            .args(["run", "--no-project", "--with", "ruff==0.15.16"])
            .args(["python", "-B", "scripts/benchmark/test_benchmark.py"]),
    )?;
    for script in ["upgrade.py", "test_upgrade.py"] {
        check(
            command("python3")
                .env("SMITHPLATES_BIN", binary)
                .arg("-B")
                .arg(format!("scripts/upgrade/{script}")),
        )?;
    }
    Ok(())
}

fn matrices(ordinary: impl FnOnce() -> Result, variants: impl FnOnce() -> Result + Send) -> Result {
    std::thread::scope(|scope| {
        let other = scope.spawn(variants);
        let result = ordinary();
        // Join even after a launch error or failed validation. Keep both reports.
        result.and(other.join().unwrap())
    })
}

#[test]
fn matrices_wait_for_both_and_fail_on_either_error() {
    use std::{sync::mpsc, time::Duration};
    let fail = Err(ExitCode::FAILURE);
    for (left, right) in [
        (Ok(()), Ok(())),
        (Ok(()), fail),
        (fail, Ok(())),
        (fail, fail),
    ] {
        let (tx, rx) = mpsc::channel();
        let result = matrices(
            || {
                rx.recv_timeout(Duration::from_secs(5)).unwrap();
                left
            },
            || {
                tx.send(()).unwrap();
                right
            },
        );
        assert_eq!(result, left.and(right));
    }
}

fn java(binary: &Path) -> Result {
    // The clean trait assembly test only passes PATH and a disposable HOME.
    let cli = root().join("rust/target/smithy-java");
    let version = tools::smithy_version();
    check(
        command(&tools::coursier())
            .arg("bootstrap")
            .arg(format!("software.amazon.smithy:smithy-cli:{version}"))
            .args(["-M", "software.amazon.smithy.cli.SmithyCli"])
            .args(["--standalone", "--force", "-o"])
            .arg(&cli),
    )?;
    let host = |mut cmd: Command| {
        cmd.env("SMITHY_BIN", &cli)
            .env("SMITHY", &cli)
            .env("SMITHPLATES_BIN", binary);
        cmd
    };
    check(host(cargo()).args(["test", "--locked", "--test", "cli", "--", "--ignored"]))?;
    check(
        host(cargo())
            .args(["test", "--locked", "-p", "smithplates-traits"])
            .args(["--test", "hosts"])
            .args(["--", "--ignored", "--exact", "clean_java"]),
    )?;
    let smoke = || host(command("scripts/java/smoke.py"));
    matrices(|| check(&mut smoke()), || check(smoke().arg("--variants")))?;
    check(&mut host(command("scripts/docs/check-docs.sh")))
}

fn petstore() -> Result {
    // package.py --verify checks this executable byte-for-byte against the archive.
    let binary = root().join("rust/target/dist/smithplates-x86_64-unknown-linux-gnu");
    let examples = Plan::validation(Target::Examples("all"), &[Action::Lint, Action::Test]);
    execute::run(&examples, Some(binary.into_os_string()))?;
    check(command("example/tests/run-tests.sh").args(["typescript", "python"]))?;
    check(command("python3").arg("scripts/parity/audit-baseline.py"))?;
    check(command("git").args(["diff", "--exit-code", "HEAD", "--", "example"]))?;
    let status = command("git")
        .args([
            "ls-files",
            "--others",
            "--exclude-standard",
            "--",
            "example",
        ])
        .output()
        .map_err(|e| {
            eprintln!("error: git ls-files: {e}");
            ExitCode::FAILURE
        })?;
    if !status.status.success() || !status.stdout.is_empty() {
        eprintln!(
            "error: checking untracked example files: {}{}",
            String::from_utf8_lossy(&status.stderr),
            String::from_utf8_lossy(&status.stdout)
        );
        return Err(ExitCode::FAILURE);
    }
    Ok(())
}

const ACTIONS: [Action; 2] = [Action::Lint, Action::Test];

fn workspace() -> Result {
    for action in ACTIONS {
        execute::check_workspace(action, Some("--manifest-path=xtask/Cargo.toml"))?;
    }
    let mut generator = Plan::validation(Target::Generator, &ACTIONS);
    generator.tasks.extend([Task::BuildCli, Task::Project]);
    execute::run(&generator, None)?;
    check(cargo().args(["run", "--locked", "-p", "smithplates", "--example", "embed"]))?;
    check(cargo().args(["test", "--locked", "--test", "embedding", "--", "--ignored"]))?;
    let binary = root().join("rust/target/debug/smithplates");
    regressions(&binary)?;
    java(&binary)
}

fn templates() -> Result {
    execute::run(&Plan::validation(Target::Templates, &ACTIONS), None)
}

fn distribution() -> Result {
    check(&mut command("scripts/parity/project.sh"))?;
    check(&mut command("scripts/distribution/verify-linux.sh"))?;
    check(&mut command("scripts/distribution/check-fixtures.sh"))?;
    petstore()
}

type Job = (&'static str, fn() -> Result);
const JOBS: [Job; 3] = [
    ("workspace", workspace),
    ("templates", templates),
    ("distribution", distribution),
];

pub fn run(args: &[String], dry: bool) -> std::result::Result<ExitCode, String> {
    let jobs = match args {
        [] => &JOBS[..],
        [name] => {
            let job = JOBS
                .iter()
                .find(|(key, _)| key == name)
                .ok_or_else(|| format!("unknown CI job: {name}"))?;
            std::slice::from_ref(job)
        }
        _ => return Err("expected one CI job".into()),
    };
    for (name, job) in jobs {
        if dry {
            println!("{name}");
            continue;
        }
        eprintln!("==> CI: {name}");
        let start = Instant::now();
        let result = job();
        eprintln!("CI: {name} took {:.1}s", start.elapsed().as_secs_f64());
        if let Err(code) = result {
            return Ok(code);
        }
    }
    Ok(ExitCode::SUCCESS)
}
