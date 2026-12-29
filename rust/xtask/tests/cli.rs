use std::process::Command;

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
