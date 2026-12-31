//! Import files already generated under host supervision. No provider is
//! resolved from a project path or started by the generator.

use smithplates::providers::{Files, Request};
use smithplates_codegen_core::cli::files::{Directory, is_link, open_no_follow};
use std::{
    collections::BTreeSet,
    env, fs,
    io::{self, Read},
    path::PathBuf,
};

// Aggregate limits across the whole composition, including empty directories.
pub(super) struct Staged {
    bytes: u64,
    entries: usize,
}

impl Staged {
    pub(super) fn new() -> Self {
        Self {
            bytes: 128 * 1024 * 1024,
            entries: 16_384,
        }
    }

    pub(super) fn load(&mut self, request: &Request<'_>) -> Result<Files, String> {
        let root = env::var_os("SMITHY_PROVIDER_OUTPUTS")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .ok_or(
                "missing staged outputs; select this provider through a supporting build host",
            )?;
        let root = Directory::walk(&root.join(request.id), false).map_err(|e| e.to_string())?;
        let mut files = Vec::new();
        self.read(&root, "", 0, &mut files)
            .map_err(|e| e.to_string())?;
        files.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        Ok(files)
    }

    fn read(
        &mut self,
        directory: &Directory,
        parent: &str,
        depth: usize,
        files: &mut Files,
    ) -> io::Result<()> {
        let mut names = BTreeSet::new();
        for item in fs::read_dir(directory.path())? {
            self.entries = self
                .entries
                .checked_sub(1)
                .ok_or_else(|| io::Error::other("too many provider files"))?;
            let item = item?;
            let name = item
                .file_name()
                .into_string()
                .map_err(|_| io::Error::other("non-UTF-8 provider file name"))?;
            if !names.insert(name.to_lowercase()) {
                return Err(io::Error::other(format!("provider path collision: {name}")));
            }
            let path = if parent.is_empty() {
                name
            } else {
                format!("{parent}/{name}")
            };
            let meta = item.metadata()?;
            if is_link(&meta) {
                return Err(io::Error::other(format!("refusing provider link: {path}")));
            }
            if meta.is_dir() {
                if depth >= 128 {
                    return Err(io::Error::other("provider directory nesting exceeds 128"));
                }
                self.read(&Directory::open(&item.path())?, &path, depth + 1, files)?;
                continue;
            }
            if !meta.is_file() {
                return Err(io::Error::other(format!("invalid provider file: {path}")));
            }
            let file = open_no_follow(&item.path())?;
            #[cfg(unix)]
            let links = std::os::unix::fs::MetadataExt::nlink(&file.metadata()?);
            #[cfg(windows)]
            let links = winapi_util::file::information(&file)?.number_of_links();
            #[cfg(not(any(unix, windows)))]
            let links = 0;
            if links != 1 {
                return Err(io::Error::other(format!(
                    "refusing provider hard link: {path}"
                )));
            }
            let mut data = Vec::new();
            let len = file.take(self.bytes + 1).read_to_end(&mut data)?;
            self.bytes = self
                .bytes
                .checked_sub(len as u64)
                .ok_or_else(|| io::Error::other("provider files exceed 128 MiB"))?;
            files.push((path, data));
        }
        Ok(())
    }
}
