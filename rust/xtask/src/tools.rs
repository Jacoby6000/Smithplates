use crate::execute::root;
use crate::plan::Plan;
use std::{env, io, process::Command};

pub fn coursier() -> String {
    if let Ok(path) = env::var("COURSIER")
        && !path.is_empty()
    {
        return path;
    }
    if env::split_paths(&env::var_os("PATH").unwrap_or_default()).any(|p| p.join("cs").is_file()) {
        "cs".into()
    } else {
        "coursier".into()
    }
}

pub fn smithy_version() -> &'static str {
    include_str!("../../../scripts/lib/smithy-version").trim()
}

fn version(tool: &str, name: &str) -> io::Result<String> {
    let arg = if tool == "coursier" {
        "version"
    } else {
        "--version"
    };
    let root = root();
    let mut command = if let Some(client) = tool.strip_prefix("client/") {
        let mut cmd = Command::new(client);
        cmd.current_dir(root.join("language-test-harnesses/rust"))
            .env_remove("RUSTUP_TOOLCHAIN");
        cmd
    } else {
        let mut cmd = Command::new(name);
        if !matches!(tool, "cargo" | "rustc" | "cargo-clippy" | "rustfmt") {
            cmd.current_dir(root);
        }
        cmd
    };
    let output = command.env("RUSTUP_AUTO_INSTALL", "0").arg(arg).output()?;
    if !output.status.success() {
        return Err(io::Error::other(output.status.to_string()));
    }
    let bytes = if output.stdout.is_empty() {
        output.stderr
    } else {
        output.stdout
    };
    Ok(String::from_utf8_lossy(&bytes)
        .lines()
        .next()
        .unwrap_or_default()
        .to_owned())
}

fn check(tool: &str) -> Result<String, String> {
    if tool == "coursier" {
        return version(tool, &coursier()).map_err(|e| format!("Coursier (cs or coursier): {e}"));
    }
    let override_path = env::var("SMITHY_BIN").ok().filter(|s| !s.is_empty());
    let name = if tool == "smithy" {
        override_path.as_deref().unwrap_or(tool)
    } else {
        tool
    };
    let found = match version(tool, name) {
        Ok(text) => text,
        Err(err)
            if tool == "smithy"
                && override_path.is_none()
                && err.kind() == io::ErrorKind::NotFound =>
        {
            check("coursier")?;
            return Ok("via Coursier".into());
        }
        Err(err) => return Err(format!("{name}: {err}")),
    };
    validate_version(tool, found)
}

fn validate_version(tool: &str, found: String) -> Result<String, String> {
    if tool == "smithy" && found != smithy_version() {
        return Err(format!(
            "expected Smithy CLI {}; found {found}",
            smithy_version()
        ));
    }
    let mut parts = found
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|s| s.parse::<u32>().ok());
    let major = parts.next().unwrap_or_default();
    if tool == "python3" && (major, parts.next().unwrap_or_default()) < (3, 9) {
        return Err(format!("requires Python 3.9+; found {found}"));
    }
    let minimum = match tool {
        "bash" => 4,
        "java" | "javac" => 17,
        "node" => 22,
        _ => 0,
    };
    if major < minimum {
        return Err(format!("requires {tool} {minimum}+; found {found}"));
    }
    Ok(found)
}

#[test]
fn check_supported_versions() {
    for (tool, old, supported) in [
        ("python3", "Python 3.8.10", "Python 3.12.0"),
        ("javac", "javac 11.0.1", "javac 17.0.1"),
        ("node", "v20.0.0", "v22.12.0"),
        ("smithy", "0.0.0", smithy_version()),
    ] {
        assert!(validate_version(tool, old.into()).is_err());
        assert!(validate_version(tool, supported.into()).is_ok());
    }
}

pub fn doctor(plan: &Plan) -> bool {
    let mut ok = true;
    for tool in plan.tools() {
        match check(tool) {
            Ok(value) => println!("{tool}: {value}"),
            Err(error) => {
                eprintln!("{tool}: {error}");
                ok = false;
            }
        }
    }
    ok
}
