use std::process::Command;

#[test]
fn local_ci_runs_all_hosted_jobs_in_order() {
    let run = |jobs: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_xtask"))
            .env("PATH", "")
            .args(["ci", "--dry-run"])
            .args(jobs)
            .output()
            .unwrap()
    };
    let jobs = ["workspace", "templates", "distribution"];
    let all = run(&[]);
    assert!(all.status.success());
    assert_eq!(
        String::from_utf8(all.stdout).unwrap(),
        jobs.join("\n") + "\n"
    );
    for name in jobs {
        let one = run(&[name]);
        assert!(one.status.success());
        assert_eq!(String::from_utf8(one.stdout).unwrap().trim(), name);
    }
    assert_eq!(run(&["unknown"]).status.code(), Some(2));
    assert_eq!(run(&jobs).status.code(), Some(2));
}

#[test]
fn bad_input_and_missing_tools_fail_differently() {
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_xtask"))
            .env("PATH", "")
            .args(args)
            .output()
            .unwrap()
    };
    let bad = run(&["plan", "--target=missing"]);
    assert_eq!(bad.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&bad.stderr).contains("unknown target"));
    let missing = run(&["doctor", "--target=generator"]);
    assert_eq!(missing.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&missing.stderr).contains("cargo:"));
    assert!(run(&["plan", "--target=generator"]).status.success());
}
