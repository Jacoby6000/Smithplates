use crate::{
    execute::{self, Result, cargo, check, root},
    plan::{Action, Plan, Target},
    tools,
};
use std::process::{Command, ExitCode};

fn command(program: &str) -> Command {
    let mut cmd = Command::new(program);
    cmd.current_dir(root());
    cmd
}

fn regressions() -> Result {
    for suite in ["validation", "preparation", "docker-image-cache"] {
        check(command("bash").arg(format!("scripts/tests/{suite}.sh")))?;
    }
    check(command("python3").args(["-B", "scripts/benchmark/test_scale.py"]))?;
    check(command("uv").args([
        "run",
        "--no-project",
        "--with",
        "ruff==0.15.16",
        "python",
        "-B",
        "scripts/benchmark/test_benchmark.py",
    ]))?;
    let binary = root().join("rust/target/debug/smithplates");
    for script in ["upgrade.py", "test_upgrade.py"] {
        check(
            command("python3")
                .env("SMITHPLATES_BIN", &binary)
                .arg("-B")
                .arg(format!("scripts/upgrade/{script}")),
        )?;
    }
    Ok(())
}

fn java() -> Result {
    // The clean trait assembly test only passes PATH and a disposable HOME.
    let cli = root().join("rust/target/smithy-java");
    check(
        command(&tools::coursier())
            .arg("bootstrap")
            .arg(format!(
                "software.amazon.smithy:smithy-cli:{}",
                tools::smithy_version()
            ))
            .args([
                "-M",
                "software.amazon.smithy.cli.SmithyCli",
                "--standalone",
                "--force",
                "-o",
            ])
            .arg(&cli),
    )?;
    let host = |program| {
        let mut cmd = command(program);
        cmd.env("SMITHY_BIN", &cli).env("SMITHY", &cli).env(
            "SMITHPLATES_BIN",
            root().join("rust/target/debug/smithplates"),
        );
        cmd
    };
    check(host("cargo").current_dir(root().join("rust")).args([
        "test",
        "--locked",
        "--test",
        "cli",
        "--",
        "--ignored",
    ]))?;
    check(host("cargo").current_dir(root().join("rust")).args([
        "test",
        "--locked",
        "-p",
        "smithplates-traits",
        "--test",
        "hosts",
        "--",
        "--ignored",
        "--exact",
        "clean_java",
    ]))?;
    check(&mut host("scripts/java/smoke.py"))?;
    check(host("scripts/java/smoke.py").arg("--variants"))?;
    check(&mut host("scripts/docs/check-docs.sh"))
}

fn distribution() -> Result {
    let schema_test = || {
        let mut cmd = command("uv");
        cmd.args(["run", "--no-project", "--with", "jsonschema==4.26.0"]);
        cmd
    };
    check(schema_test().arg("scripts/distribution/test_manifest.py"))?;
    check(schema_test().args(["scripts/distribution/package.py", "--verify", "--manifest"]))?;
    check(&mut command("scripts/distribution/check-fixtures.sh"))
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

pub fn run() -> Result {
    let manifest = "--manifest-path=xtask/Cargo.toml";
    cargo(&["fmt", manifest, "--check"])?;
    cargo(&[
        "clippy",
        manifest,
        "--all-targets",
        "--locked",
        "--",
        "-D",
        "warnings",
    ])?;
    cargo(&["test", manifest, "--locked"])?;
    let actions = [Action::Lint, Action::Test];
    execute::run(&Plan::validation(Target::Generator, &actions), None)?;
    cargo(&["run", "--locked", "-p", "smithplates", "--example", "embed"])?;
    execute::run(&Plan::validation(Target::Templates, &actions), None)?;
    cargo(&["test", "--locked", "--test", "embedding", "--", "--ignored"])?;
    regressions()?;
    java()?;
    distribution()?;
    petstore()
}
