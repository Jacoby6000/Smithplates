use std::{
    collections::BTreeMap,
    env, fs,
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
    process::Command,
};

use sha2::{Digest, Sha256};

use super::Result;

const SDK: &[(&str, &[u8])] = &[
    ("Cargo.toml", include_bytes!("../../pack/Cargo.toml")),
    ("Cargo.lock", include_bytes!("../../pack/Cargo.lock")),
    ("build.rs", include_bytes!("../../pack/build.rs")),
    ("src/lib.rs", include_bytes!("../../pack/src/lib.rs")),
];
const TARGET: &str = "wasm32-unknown-unknown";
const TOOLCHAIN: &str = include_str!("../../compiler-channel");
#[cfg(feature = "askama")]
const ENGINE: (&str, &str) = ("txt", "askama,askama/nightly-spans");
#[cfg(feature = "sailfish")]
const ENGINE: (&str, &str) = ("stpl", "sailfish");

type Templates = BTreeMap<String, Vec<u8>>;

fn snapshot(root: &Path) -> Result<Templates> {
    let mut files = Templates::new();
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().is_none_or(|ext| ext != ENGINE.0) {
            continue;
        }
        if !entry.file_type()?.is_file() {
            return Err(format!("expected a regular template file: {}", path.display()).into());
        }
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| "non-UTF-8 template name")?;
        files.insert(name, fs::read(path)?);
    }
    let client = format!("client.{}", ENGINE.0);
    if !files.contains_key(&client) {
        return Err(format!("missing {client}").into());
    }
    Ok(files)
}

fn cache_key(files: &Templates) -> String {
    let mut hash = Sha256::new();
    let mut add = |bytes: &[u8]| {
        hash.update((bytes.len() as u64).to_le_bytes());
        hash.update(bytes);
    };
    for value in [TARGET, TOOLCHAIN, ENGINE.1, env!("CARGO_PKG_VERSION")] {
        add(value.as_bytes());
    }
    for (name, bytes) in SDK {
        add(name.as_bytes());
        add(bytes);
    }
    for (name, bytes) in files {
        add(name.as_bytes());
        add(bytes);
    }
    format!("{:x}.wasm", hash.finalize())
}

fn cache_dir() -> Result<PathBuf> {
    let base = env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .or_else(|| env::home_dir().map(|dir| dir.join(".cache")))
        .ok_or("no user cache directory")?;
    Ok(base.join("smithplates/template-probe"))
}

fn compile(root: &Path, files: Templates, cache: &Path) -> Result<Vec<u8>> {
    let project = tempfile::tempdir_in(cache)?;
    let dir = project.path();
    fs::create_dir(dir.join("src"))?;
    let templates = dir.join("templates");
    fs::create_dir(&templates)?;
    for (name, bytes) in SDK {
        fs::write(dir.join(name), bytes)?;
    }
    for (name, bytes) in files {
        fs::write(templates.join(name), bytes)?;
    }

    let compiler = env::current_exe()?.with_file_name("compiler");
    if fs::read_to_string(compiler.join("compiler-channel"))
        .as_deref()
        .ok()
        != Some(TOOLCHAIN)
    {
        return Err("missing or mismatched template compiler; reinstall the full bundle".into());
    }
    let bin = compiler.join("bin");
    let target = cache.join("target");
    let output = Command::new(bin.join("cargo"))
        // Keep user and checkout Cargo configuration out of the build.
        .current_dir("/")
        .env_clear()
        .env("HOME", dir)
        .env("TMPDIR", dir)
        .env("CARGO_HOME", dir.join(".cargo"))
        .env("CARGO_TARGET_DIR", &target)
        .env("PATH", &bin)
        .env("RUSTC", bin.join("rustc"))
        .env(
            "CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER",
            "/usr/bin/cc",
        )
        .arg("--config")
        .arg(compiler.join("config/vendor.toml"))
        .args([
            "build",
            "--frozen",
            "--quiet",
            "--release",
            "--manifest-path",
        ])
        .arg(dir.join("Cargo.toml"))
        .args([
            "--target",
            TARGET,
            "--no-default-features",
            "--features",
            ENGINE.1,
        ])
        .output()
        .map_err(|err| format!("could not start bundled template compiler: {err}"))?;
    if !output.status.success() {
        let message = String::from_utf8_lossy(&output.stderr).replace(
            templates.to_string_lossy().as_ref(),
            &root.to_string_lossy(),
        );
        return Err(message.into());
    }
    Ok(fs::read(
        target.join(TARGET).join("release/template_pack.wasm"),
    )?)
}

pub fn module(root: &Path) -> Result<Vec<u8>> {
    let files = snapshot(root)?;
    let cache = cache_dir()?;
    fs::create_dir_all(&cache)?;
    let path = cache.join(cache_key(&files));
    // Cargo shares its output path across builds. Hold the lock through publication.
    let lock = fs::File::options()
        .create(true)
        .append(true)
        .open(cache.join("build.lock"))?;
    lock.lock()?;
    match fs::read(&path) {
        Ok(bytes) => return Ok(bytes),
        Err(err) if err.kind() == ErrorKind::NotFound => {}
        Err(err) => return Err(err.into()),
    }
    let bytes = compile(root, files, &cache)?;
    let mut output = tempfile::NamedTempFile::new_in(cache)?;
    output.write_all(&bytes)?;
    output.persist(path)?;
    Ok(bytes)
}
