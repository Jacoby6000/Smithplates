use crate::plan::Plan;
use std::{env, io, process::Command};

fn version(name: &str) -> io::Result<String> {
    let arg = if name == "coursier" {
        "version"
    } else {
        "--version"
    };
    let output = Command::new(name).arg(arg).output()?;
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
    let name = match tool {
        "smithy" => env::var("SMITHY_BIN").unwrap_or_else(|_| tool.to_owned()),
        _ => tool.to_owned(),
    };
    let found = match version(&name) {
        Ok(text) => text,
        Err(err)
            if tool == "smithy"
                && env::var_os("SMITHY_BIN").is_none()
                && err.kind() == io::ErrorKind::NotFound =>
        {
            version("coursier").map_err(|e| format!("Smithy CLI or Coursier required: {e}"))?;
            return Ok("via Coursier".into());
        }
        Err(err) => return Err(format!("{name}: {err}")),
    };
    if tool == "smithy" && found != "1.71.0" {
        return Err(format!("expected Smithy CLI 1.71.0; found {found}"));
    }
    let major = found
        .split(|c: char| !c.is_ascii_digit())
        .find(|s| !s.is_empty())
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or_default();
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
