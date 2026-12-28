use std::{env, fs, path::Path};

fn collect(dir: &Path, root: &Path, assets: &mut Vec<String>) {
    println!("cargo:rerun-if-changed={}", dir.display());
    for entry in fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        let ty = entry.file_type().unwrap();
        if ty.is_dir() {
            collect(&path, root, assets);
        } else if ty.is_file() {
            let ext = path
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or_default();
            if !matches!(ext, "json" | "py" | "pyi" | "ts" | "rs")
                && !(root == Path::new("templates") && matches!(ext, "txt" | "askama"))
            {
                continue;
            }
            let key = path
                .strip_prefix(root)
                .unwrap()
                .to_str()
                .unwrap()
                .replace('\\', "/");
            assets.push(format!(
                "{key:?} => Some(include_bytes!({:?})),",
                path.canonicalize().unwrap()
            ));
        }
    }
}

fn main() {
    let local = Path::new("resources");
    let root = if local.is_dir() {
        local
    } else {
        Path::new("../../templates")
    };
    let mut assets = Vec::new();
    for language in ["java", "python", "typescript", "rust"] {
        let dir = root.join(language);
        collect(&dir.join("src"), root, &mut assets);
        let config = dir.join("base_config.json");
        println!("cargo:rerun-if-changed={}", config.display());
        assets.push(format!(
            "\"{language}/base_config.json\" => Some(include_bytes!({:?})),",
            config.canonicalize().unwrap()
        ));
    }
    assets.sort();
    let pages = Path::new("templates");
    let mut http = Vec::new();
    for group in [
        "fastapi",
        "httpx",
        "py_bindings",
        "py_models",
        "ts_client",
        "ts_models",
        "reqwest",
    ] {
        collect(&pages.join(group), pages, &mut http);
    }
    http.sort();
    fs::write(
        Path::new(&env::var_os("OUT_DIR").unwrap()).join("assets.rs"),
        format!(
            "pub fn asset(key:&str)->Option<&'static [u8]> {{match key {{ {} _ => None }} }}
             pub fn http_page(key:&str)->Option<&'static [u8]> {{match key {{ {} _ => None }} }}",
            assets.join("\n"),
            http.join("\n")
        ),
    )
    .unwrap();
}
