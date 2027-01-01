//! Compiled as an independent application against the unpacked path dependencies.
use std::{error::Error, fs, io, path::Path};

fn main() -> Result<(), Box<dyn Error>> {
    let models = Path::new("/opt/Smithplates CLI/models");
    let traits = smithplates_traits::MODELS;
    if smithplates_traits::VERSION != env!("CARGO_PKG_VERSION") {
        return Err("traits version differs from the distribution version".into());
    }
    if traits.is_empty() || fs::read_dir(models)?.count() != traits.len() {
        return Err("shipped and embedded trait inventories differ".into());
    }
    for (name, source) in traits {
        if fs::read(models.join(name))? != source.as_bytes() {
            return Err(format!("shipped and embedded versions of {name} differ").into());
        }
    }

    let model = serde_json::from_reader(io::stdin().lock())?;
    let settings: serde_json::Value = serde_json::from_slice(&fs::read("settings.json")?)?;
    // Check borrowed and owned strategy access against the public source package.
    let _: for<'a> fn(smithplates::View<'a>) -> &'a smithplates::Strategy = |view| view.strategy;
    let strategy: smithplates::Strategy = smithplates::strategy::Strategy::python_http(&model)?;
    let _: String = strategy.comment_prefix;
    let root = Path::new("/project");
    for (language, block) in settings.as_object().ok_or("expected language settings")? {
        let _ = smithplates::Strategy::configured(language, block, root)?;
    }
    let generation = smithplates::generate(&model, &settings, root)?;
    for (relative, bytes) in generation.artifacts {
        let file = Path::new("/output").join(relative);
        fs::create_dir_all(file.parent().ok_or("missing artifact parent")?)?;
        fs::write(file, bytes)?;
    }
    Ok(())
}
