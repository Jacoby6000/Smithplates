use serde_json::Value;
use std::collections::BTreeMap;
use std::env;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;
use std::rc::Rc;
mod staged;

const USAGE: &str = "\
usage: smithplates --settings FILE [--output DIR] < projected-model.json
       smithplates --settings FILE --inspect RELATIVE_PATH < projected-model.json
       smithplates --openapi [--settings FILE] [--output DIR] < projected-model.json

Settings are relative to SMITHY_ROOT_DIR or the working directory.
Output defaults to SMITHY_PLUGIN_DIR or the working directory.
--openapi stages the transformed Smithy AST as model.json.";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("smithplates: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let mut args = env::args_os().skip(1);
    let mut settings = None;
    let mut output = None;
    let mut openapi = false;
    let mut inspect = None;
    while let Some(arg) = args.next() {
        let mut path = || {
            args.next()
                .filter(|s| !s.is_empty() && !s.as_encoded_bytes().starts_with(b"-"))
                .map(PathBuf::from)
                .ok_or_else(|| format!("{} needs a path\n{USAGE}", arg.display()))
        };
        match arg.to_str() {
            Some("--help" | "-h") => {
                println!("{USAGE}");
                return Ok(());
            }
            Some("--version") => {
                println!("smithplates {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            Some("--settings") if settings.is_none() => settings = Some(path()?),
            Some("--output") if output.is_none() => output = Some(path()?),
            Some("--openapi") if !openapi => openapi = true,
            Some("--inspect") if inspect.is_none() => inspect = Some(path()?),
            // Also accept the original run:: command's positional settings path.
            _ if settings.is_none()
                && !arg.is_empty()
                && !arg.as_encoded_bytes().starts_with(b"-") =>
            {
                settings = Some(PathBuf::from(arg));
            }
            _ => return Err(format!("unexpected argument: {}\n{USAGE}", arg.display())),
        }
    }

    if inspect.is_some() && (openapi || output.is_some()) {
        return Err("--inspect cannot be combined with --openapi or --output".into());
    }
    let cwd = env::current_dir().map_err(|e| format!("working directory: {e}"))?;
    let root = env::var_os("SMITHY_ROOT_DIR").map_or_else(|| cwd.clone(), |p| cwd.join(p));
    // Smithy can pass a project-relative plugin directory while already running inside it.
    let output = match output {
        Some(path) => cwd.join(path),
        None => env::var_os("SMITHY_PLUGIN_DIR").map_or(cwd, |p| root.join(p)),
    };
    let settings = match settings {
        Some(path) => {
            let path = root.join(path);
            read_settings(&path).map_err(|e| format!("settings {}: {e}", path.display()))?
        }
        None if openapi => serde_json::json!({}),
        None => return Err(format!("missing --settings\n{USAGE}")),
    };
    let mut input = Vec::new();
    io::stdin()
        .lock()
        .read_to_end(&mut input)
        .map_err(|e| format!("stdin: {e}"))?;
    let model: Value =
        serde_json::from_slice(&input).map_err(|e| format!("projected model on stdin: {e}"))?;
    drop(input);
    if model["smithy"] != "2.0" || !model["shapes"].is_object() {
        return Err("expected a Smithy 2.0 JSON AST with a shapes object on stdin".into());
    }
    if let Some(path) = inspect {
        let path = path.to_str().ok_or("expected a UTF-8 output path")?;
        let contexts = smithplates::providers::Composition::new(&settings, &root)?
            .bundled()
            .ok_or("inspection requires a bundled target")?
            .inspect_owned(model, path)
            .map_err(|e| e.to_string())?;
        return serde_json::to_writer_pretty(io::stdout().lock(), &contexts)
            .map_err(|e| format!("stdout: {e}"));
    }
    let artifacts = if openapi {
        let staged = smithplates::openapi::transform(&model, &settings)?;
        let bytes = serde_json::to_vec(&staged).map_err(|e| format!("model.json: {e}"))?;
        BTreeMap::from([(PathBuf::from("model.json"), bytes)])
    } else {
        let composition = smithplates::providers::Composition::new(&settings, &root)?;
        let mut staged = staged::Staged::new();
        let generation = composition.generate_owned(model, |request| staged.load(request))?;
        // A documented drop of the last table can leave no snapshot or forward SQL.
        if generation.artifacts.is_empty()
            && generation.warnings.is_empty()
            && composition
                .bundled()
                .is_some_and(|g| g.migration_diff_enabled())
        {
            return Ok(());
        }
        for warning in generation.warnings {
            eprintln!("smithplates: warning: {warning}");
        }
        generation.artifacts
    };
    publish(&output, &artifacts).map_err(|e| format!("output {}: {e}", output.display()))
}

fn read_settings(path: &Path) -> Result<Value, String> {
    let name = path.file_name().ok_or("expected a file")?;
    let parent = Directory::walk(path.parent().unwrap(), false).map_err(|e| e.to_string())?;
    let file = parent.path.join(name);
    let meta = fs::symlink_metadata(&file).map_err(|e| e.to_string())?;
    if !meta.is_file() || is_link(&meta) {
        return Err("expected a regular file, refusing symbolic links".into());
    }
    let mut bytes = Vec::new();
    open_no_follow(&file)
        .and_then(|mut f| f.read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    let settings: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    if !settings.is_object()
        || settings.get("plugins").is_some()
        || settings.get("smithplates").is_some()
    {
        return Err("expected the unwrapped plugins.smithplates settings object".into());
    }
    Ok(settings)
}

fn is_link(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // A junction also redirects directory traversal.
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    meta.is_symlink()
}

fn open_no_follow(path: &Path) -> io::Result<File> {
    let mut options = File::options();
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // Linux UAPI O_NOFOLLOW differs between architectures.
        const O_NOFOLLOW: i32 = if cfg!(any(
            target_arch = "aarch64",
            target_arch = "arm",
            target_arch = "powerpc",
            target_arch = "powerpc64"
        )) {
            0x8000
        } else {
            0x20000
        };
        options.custom_flags(O_NOFOLLOW);
    }
    options.read(true).open(path)
}

// On Linux, address each child through its checked, open parent. A concurrent
// replacement of an ancestor with a symlink cannot redirect a later rename.
struct Directory {
    path: PathBuf,
    #[cfg(target_os = "linux")]
    _handle: File,
}

impl Directory {
    fn open(path: &Path) -> io::Result<Self> {
        let meta = fs::symlink_metadata(path)?;
        if is_link(&meta) || !meta.is_dir() {
            return Err(io::Error::other(format!(
                "{:?}: expected a directory, refusing symbolic links",
                path.file_name().unwrap_or(path.as_os_str())
            )));
        }
        #[cfg(target_os = "linux")]
        {
            use std::os::fd::AsRawFd;
            let handle = open_no_follow(path)?;
            Ok(Self {
                path: format!("/proc/self/fd/{}", handle.as_raw_fd()).into(),
                _handle: handle,
            })
        }
        #[cfg(not(target_os = "linux"))]
        Ok(Self {
            path: path.to_owned(),
        })
    }

    fn walk(path: &Path, create: bool) -> io::Result<Self> {
        let mut components = path.components();
        let mut root = PathBuf::new();
        while matches!(
            components.clone().next(),
            Some(Component::Prefix(_) | Component::RootDir)
        ) {
            root.push(components.next().unwrap());
        }
        let mut dir = Self::open(&root)?;
        for part in components {
            let child = dir.path.join(part);
            dir = match Self::open(&child) {
                Err(e) if create && e.kind() == io::ErrorKind::NotFound => {
                    fs::create_dir(&child)?;
                    Self::open(&child)?
                }
                other => other?,
            };
        }
        Ok(dir)
    }
}

fn publish(output: &Path, artifacts: &BTreeMap<PathBuf, Vec<u8>>) -> io::Result<()> {
    if artifacts.is_empty() {
        return Err(io::Error::other(
            "No files generated; check selected services and targets",
        ));
    }
    for path in artifacts.keys() {
        if path.as_os_str().is_empty()
            || path
                .as_os_str()
                .as_encoded_bytes()
                .iter()
                .any(|b| matches!(b, b'\\' | b':' | 0))
            || !path.components().all(|c| matches!(c, Component::Normal(_)))
            || path.ancestors().skip(1).any(|p| artifacts.contains_key(p))
        {
            return Err(io::Error::other(format!(
                "unsafe or conflicting artifact path: {}",
                path.display()
            )));
        }
    }

    let (base, missing) = match Directory::walk(output, false) {
        Ok(dir) => (dir, None),
        Err(e) if e.kind() == io::ErrorKind::NotFound && output.file_name().is_some() => (
            Directory::walk(output.parent().unwrap(), true)?,
            output.file_name(),
        ),
        Err(e) => return Err(e),
    };
    let base = Rc::new(base);
    let mut builder = tempfile::Builder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o700));
    }
    let stage = builder.prefix(".smithplates-").tempdir_in(&base.path)?;
    let staging_dir = Directory::open(stage.path())?;
    let tree = staging_dir.path.join("new");
    let mut previous: Option<&Path> = None;
    for (relative, bytes) in artifacts {
        let error = |e| io::Error::other(format!("{}: {e}", relative.display()));
        let path = tree.join(relative);
        // Component order keeps each subtree contiguous, including files
        // that follow a nested directory in their shared parent.
        let parent = relative.parent().unwrap();
        if !previous.is_some_and(|p| p.starts_with(parent)) {
            fs::create_dir_all(path.parent().unwrap()).map_err(error)?;
        }
        previous = Some(relative);
        File::create_new(&path)
            .and_then(|mut file| file.write_all(bytes))
            .map_err(error)?;
    }
    if let Some(name) = missing {
        return fs::rename(tree, base.path.join(name));
    }

    // Smithy creates the artifact directory before launching us. Preserve
    // unrelated files, and check every destination before the first rename.
    let mut changes = Vec::new();
    plan_changes(
        &staging_dir.path,
        Path::new(""),
        Rc::clone(&base),
        &mut changes,
    )?;
    commit(output, stage, &tree, &changes)
}

fn commit(
    output: &Path,
    stage: tempfile::TempDir,
    tree: &Path,
    changes: &[Change],
) -> io::Result<()> {
    for (index, change) in changes.iter().enumerate() {
        if let Err(e) = fs::rename(&change.source, &change.destination) {
            for previous in changes[..index].iter().rev() {
                let result = match &previous.backup {
                    Some(path) => fs::rename(path, &previous.destination),
                    None => fs::rename(&previous.destination, &previous.source),
                };
                if let Err(rollback) = result {
                    let recovery = output.join(stage.keep().file_name().unwrap());
                    return Err(io::Error::other(format!(
                        "{e}; rollback failed: {rollback}; recover from {}",
                        recovery.display()
                    )));
                }
            }
            return Err(io::Error::other(format!(
                "{}: {e}",
                change
                    .source
                    .strip_prefix(tree)
                    .unwrap_or(&change.source)
                    .display()
            )));
        }
    }
    Ok(())
}

struct Change {
    source: PathBuf,
    destination: PathBuf,
    backup: Option<PathBuf>,
    _parent: Rc<Directory>,
}

fn plan_changes(
    stage: &Path,
    relative: &Path,
    parent: Rc<Directory>,
    changes: &mut Vec<Change>,
) -> io::Result<()> {
    for entry in fs::read_dir(stage.join("new").join(relative))? {
        let entry = entry?;
        let name = entry.file_name();
        let path = relative.join(&name);
        let destination = parent.path.join(&name);
        let backup = match fs::symlink_metadata(&destination) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(e),
            Ok(meta) if is_link(&meta) => {
                return Err(io::Error::other(format!(
                    "refusing symbolic link: {}",
                    path.display()
                )));
            }
            Ok(meta) if meta.is_dir() && entry.file_type()?.is_dir() => {
                plan_changes(
                    stage,
                    &path,
                    Rc::new(Directory::open(&destination)?),
                    changes,
                )?;
                continue;
            }
            Ok(meta) if meta.is_file() && entry.file_type()?.is_file() => {
                let backup = stage.join(format!("old-{}", changes.len()));
                fs::hard_link(&destination, &backup)
                    .map_err(|e| io::Error::other(format!("backing up {}: {e}", path.display())))?;
                Some(backup)
            }
            Ok(_) => {
                return Err(io::Error::other(format!(
                    "incompatible destination: {}",
                    path.display()
                )));
            }
        };
        changes.push(Change {
            source: entry.path(),
            destination,
            backup,
            _parent: Rc::clone(&parent),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_the_entire_plan_before_creating_output() {
        let tmp = tempfile::tempdir().unwrap();
        let out = tmp.path().join("out");
        for path in [
            "",
            ".",
            "../escape",
            "a/../../escape",
            "/escape",
            "C:/escape",
            r"..\escape",
            "file/nested",
        ] {
            let artifacts = BTreeMap::from([
                (PathBuf::from("file"), vec![1]),
                (PathBuf::from(path), vec![2]),
            ]);
            assert!(publish(&out, &artifacts).is_err(), "{path}");
            assert_eq!(tmp.path().read_dir().unwrap().count(), 0);
        }
    }

    #[test]
    fn publish_revisits_parents_between_nested_siblings() {
        let tmp = tempfile::tempdir().unwrap();
        let out = tmp.path().join("out");
        let mut artifacts = BTreeMap::new();
        for name in ["a/b/c/one", "a/b/c/two", "a/b/d", "a/bb/β/δ", "a/z", "z"] {
            artifacts.insert(PathBuf::from(name), name.as_bytes().to_vec());
        }
        publish(&out, &artifacts).unwrap();
        fs::write(out.join("a/b/keep"), b"keep").unwrap();
        fs::write(out.join("a/b/c/one"), b"old").unwrap();
        publish(&out, &artifacts).unwrap();
        for (path, bytes) in artifacts {
            assert_eq!(fs::read(out.join(path)).unwrap(), bytes);
        }
        assert_eq!(fs::read(out.join("a/b/keep")).unwrap(), b"keep");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn staging_distinguishes_non_utf8_parents() {
        use std::os::unix::ffi::OsStrExt;

        let tmp = tempfile::tempdir().unwrap();
        let artifacts = [0xfe, 0xff].map(|byte| {
            let parent = PathBuf::from(std::ffi::OsStr::from_bytes(&[byte]));
            (parent.join("file"), vec![byte])
        });
        let artifacts = BTreeMap::from(artifacts);
        publish(tmp.path(), &artifacts).unwrap();
        for (path, bytes) in artifacts {
            assert_eq!(fs::read(tmp.path().join(path)).unwrap(), bytes);
        }
    }

    #[test]
    fn a_late_rename_failure_restores_overwrites_and_removes_new_subtrees() {
        let tmp = tempfile::tempdir().unwrap();
        let out = tmp.path();
        fs::write(out.join("a"), b"original").unwrap();
        let stage = tempfile::tempdir_in(out).unwrap();
        let tree = stage.path().join("new");
        fs::create_dir_all(tree.join("b")).unwrap();
        for path in ["a", "b/nested", "c"] {
            fs::write(tree.join(path), b"replacement").unwrap();
        }
        let mut changes = Vec::new();
        let dir = Rc::new(Directory::open(out).unwrap());
        plan_changes(stage.path(), Path::new(""), dir, &mut changes).unwrap();
        changes.sort_by(|a, b| a.source.cmp(&b.source));
        // Fail after both the replacement and the new subtree have been published.
        fs::remove_file(tree.join("c")).unwrap();
        let error = commit(out, stage, &tree, &changes).unwrap_err();
        assert!(error.to_string().starts_with("c:"), "{error}");
        assert_eq!(fs::read(out.join("a")).unwrap(), b"original");
        assert_eq!(out.read_dir().unwrap().count(), 1);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn replacing_a_checked_parent_with_a_link_cannot_redirect_publication() {
        use std::os::unix::fs::symlink;

        let tmp = tempfile::tempdir().unwrap();
        let out = tmp.path().join("out");
        let outside = tmp.path().join("outside");
        fs::create_dir_all(out.join("src")).unwrap();
        fs::create_dir(&outside).unwrap();
        let stage = tempfile::tempdir_in(&out).unwrap();
        let tree = stage.path().join("new");
        fs::create_dir_all(tree.join("src")).unwrap();
        fs::write(tree.join("src/file"), b"generated").unwrap();
        let mut changes = Vec::new();
        let dir = Rc::new(Directory::open(&out).unwrap());
        plan_changes(stage.path(), Path::new(""), dir, &mut changes).unwrap();
        fs::rename(out.join("src"), out.join("original")).unwrap();
        symlink(&outside, out.join("src")).unwrap();
        commit(&out, stage, &tree, &changes).unwrap();
        assert_eq!(fs::read(out.join("original/file")).unwrap(), b"generated");
        assert_eq!(outside.read_dir().unwrap().count(), 0);
    }
}
