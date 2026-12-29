use crate::plan::Plan;
use std::{env, io, path::Path, process::Command};

fn version(tool: &str, name: &str) -> io::Result<String> {
    let arg = if tool == "coursier" {
        "version"
    } else {
        "--version"
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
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
            version("coursier", "coursier")
                .map_err(|e| format!("Smithy CLI or Coursier required: {e}"))?;
            return Ok("via Coursier".into());
        }
        Err(err) => return Err(format!("{name}: {err}")),
    };
    validate_version(tool, found)
}

fn validate_version(tool: &str, found: String) -> Result<String, String> {
    if tool == "smithy" && found != "1.71.0" {
        return Err(format!("expected Smithy CLI 1.71.0; found {found}"));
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
        ("smithy", "1.70.0", "1.71.0"),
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
