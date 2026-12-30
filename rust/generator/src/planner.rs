use crate::{
    Generation, Strategy, View,
    deck::{self, Artifact, Source},
    external::Programs,
    model::{self, Service, selector},
    name, namespace,
};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    ops::Bound::{Included, Unbounded},
    path::{Path, PathBuf},
    rc::Rc,
};

type Result<T> = std::result::Result<T, String>;

impl Generation {
    pub(crate) fn insert(&mut self, path: &str, data: Vec<u8>) -> Result<()> {
        deck::relative(path)?;
        let path = PathBuf::from(path);
        // A path and its descendants are contiguous in component order.
        if let Some((next, previous)) = self.artifacts.range::<PathBuf, _>(&path..).next()
            && next.starts_with(&path)
        {
            if next != &path {
                return Err(format!("file and directory conflict: {}", path.display()));
            }
            if previous != &data {
                return Err(format!(
                    "path collision: {} has different content",
                    path.display()
                ));
            }
            return Ok(());
        }
        // An ancestor file cannot have descendants, so it would be the last
        // key at or before the parent. Often even the first key sorts later.
        let parent = path.parent().unwrap();
        if let Some((first, _)) = self.artifacts.first_key_value()
            && first.as_path() <= parent
            && self
                .artifacts
                .range::<Path, _>((Unbounded, Included(parent)))
                .next_back()
                .is_some_and(|(prev, _)| parent.starts_with(prev))
        {
            return Err(format!("file and directory conflict: {}", path.display()));
        }
        self.artifacts.insert(path, data);
        Ok(())
    }
}

pub type Inspection<'a> = Option<(&'a str, &'a mut Vec<Value>)>;

#[derive(Default)]
struct OutputNames {
    enum_modules: BTreeSet<PathBuf>,
    java_names: BTreeMap<String, crate::jpa::Names>,
}

pub fn generate(
    model: &Value,
    config: &Value,
    root: &Path,
    mut inspect: Inspection<'_>,
    include: impl FnOnce(&mut Generation) -> Result<()>,
) -> Result<Generation> {
    let mut result = Generation::default();
    let mut output_names = OutputNames::default();
    for (language, settings) in config.as_object().ok_or("invalid language settings")? {
        let strategy = Strategy::configured(language, settings, root)?;
        // HTTP-specific naming must not affect the SQL deck.
        let http_strategy = if language == "python" && settings["http"].is_object() {
            Some(Strategy::python_http(model)?)
        } else if language == "java"
            && crate::settings::java_entities(settings)
            && settings["http"].is_object()
        {
            // A pre-existing Java HTTP deck owns its conventions independently
            // of the built-in SQL target.
            let http = serde_json::json!({
                "http": settings["http"],
                "enableExternalTemplates": settings["enableExternalTemplates"]
            });
            Some(Strategy::configured(language, &http, root)?)
        } else {
            None
        };
        // A SQL deck can supply the only copy of a protected HTTP model.
        // Validate both features before loading or caching any pages.
        let mut features = Vec::new();
        let mut sql_schema = crate::sql_ir::Schema::default();
        let mut protected_http = false;
        for (feature, marker) in [("sql", model::SQL), ("http", model::HTTP)] {
            let section = &settings[feature];
            if section.is_null() {
                continue;
            }
            let available = model::services(model, marker)?;
            let mut warnings = Vec::new();
            let schema = if feature == "sql" {
                let (ir, ddl) = crate::sql_ir::extract_with_ddl(model, &available)?;
                sql_schema = ir;
                for (path, content) in ddl.migrations(section)? {
                    result.insert(&path, content.into_bytes())?;
                }
                if section.get("migrationDiff").is_some() {
                    for (path, content) in ddl.incremental(model, section, root)? {
                        result.insert(&path, content.into_bytes())?;
                    }
                }
                Some(ddl)
            } else {
                for service in &available {
                    let (service_warnings, protected) = crate::http_validate::validate(
                        model,
                        &service.id,
                        &service.operations,
                        language,
                        settings,
                        root,
                    )?;
                    warnings.extend(service_warnings);
                    protected_http |= protected;
                }
                None
            };
            features.push((feature, marker, available, warnings, schema));
        }
        let mut programs = Programs::new(protected_http);
        for (feature, marker, available, warnings, schema) in features {
            if let Some(ddl) = &schema {
                programs.sql.sources = ddl.sources.clone();
                programs.sql.schema = Some(&sql_schema);
            }
            result.warnings.extend(warnings);
            let section = &settings[feature];
            let sql = feature == "sql";
            for (index, entry) in section["outputs"]
                .as_array()
                .ok_or("missing outputs")?
                .iter()
                .enumerate()
            {
                let selected = model::select(model, &available, entry);
                let allow_without_service = sql
                    && language == "java"
                    && crate::settings::java_entities(settings)
                    && selector(entry, "services").is_empty();
                if selected.is_empty() && !allow_without_service {
                    if !selector(entry, "services").is_empty() && selector(entry, "tags").is_empty()
                    {
                        let all = available.iter().map(|s| s.id.as_str()).collect::<Vec<_>>();
                        result.warnings.push(format!("{language}.{feature}.outputs[{index}]: no @{} matches filter; available services: {}",name(marker),all.join(", ")));
                    }
                    if available.is_empty() || selector(entry, "tags").is_empty() {
                        continue;
                    }
                }
                if language == "rust" && selected.len() > 1 {
                    return Err(
                        "bundled Rust client requires exactly one selected service per output"
                            .into(),
                    );
                }
                let models = model::reachable(model, &selected, sql)?;
                let system = crate::neutral::lower(model, &selected, &models)?;
                let aliases: Vec<_> = system
                    .models
                    .values()
                    .filter(|m| matches!(m.kind, crate::neutral::ModelKind::Alias(_)))
                    .map(|m| m.id.to_string())
                    .collect();
                let mut emit_models = true;
                for role in if sql {
                    &["sql"][..]
                } else {
                    &["server", "client"][..]
                } {
                    let target = if sql { section } else { &section[*role] };
                    if !target.is_object() {
                        continue;
                    }
                    let outputs =
                        deck::compose(language, settings, entry, role, root, emit_models)?;
                    if target["templateDirectory"]
                        .as_str()
                        .is_none_or(|d| d.starts_with("classpath:"))
                    {
                        emit_models = false;
                    }
                    if selected.is_empty() && !allow_without_service {
                        continue;
                    }
                    let plan = Plan {
                        model,
                        settings,
                        language,
                        entry,
                        services: &selected,
                        models: &models,
                        aliases: &aliases,
                        root,
                        strategy: if sql {
                            &strategy
                        } else {
                            http_strategy.as_ref().unwrap_or(&strategy)
                        },
                        section,
                        target,
                        tables: schema.as_ref().map_or(&[], crate::ddl::Schema::tables),
                    };
                    plan.run(
                        &mut result,
                        &outputs,
                        sql,
                        &mut inspect,
                        &mut programs,
                        &mut output_names,
                    )
                    .map_err(|e| format!("{language}.{feature}.outputs[{index}] {role}: {e}"))?;
                }
            }
        }
    }
    include(&mut result)?;
    // A later output can add a namespace package beside an earlier enum
    // module, or vice versa. Check the complete tree before publication.
    for module in output_names.enum_modules {
        let package = module.with_extension("");
        if result
            .artifacts
            .range(package.clone()..)
            .take_while(|(path, _)| path.starts_with(&package))
            .any(|(path, _)| path.extension().is_some_and(|ext| ext == "py"))
        {
            return Err(format!(
                "SQL enum module '{}' shadows package '{}'",
                module.display(),
                package.display()
            ));
        }
    }
    Ok(result)
}

struct Plan<'a> {
    model: &'a Value,
    settings: &'a Value,
    language: &'a str,
    entry: &'a Value,
    services: &'a [Service],
    models: &'a [String],
    aliases: &'a [String],
    root: &'a Path,
    strategy: &'a Strategy,
    section: &'a Value,
    target: &'a Value,
    tables: &'a [crate::ddl::schema::Table<'a>],
}

struct Group<'a> {
    service: &'a Service,
    subject: Option<&'a str>,
    tag: Option<&'a str>,
    members: Option<Vec<String>>,
}

impl<'a> Group<'a> {
    fn service(service: &'a Service) -> Self {
        Self {
            service,
            subject: None,
            tag: None,
            members: None,
        }
    }
}

impl Plan<'_> {
    fn run(
        &self,
        result: &mut Generation,
        outputs: &[Artifact],
        sql: bool,
        inspect: &mut Inspection<'_>,
        programs: &mut Programs,
        output_names: &mut OutputNames,
    ) -> Result<()> {
        let mut paths = BTreeMap::new();
        let mut jobs = vec![];
        let mut entities = vec![];
        for artifact in outputs {
            // Entity jobs have a physical table context, even without a service.
            if sql && self.language == "java" && matches!(artifact.source, Source::Bundled) {
                if artifact.template != "entity.ssp"
                    || artifact.binding.kind != "model"
                    || artifact.binding.group_by.is_some()
                {
                    return Err(format!(
                        "unsupported bundled Java SQL template: {}",
                        artifact.template
                    ));
                }
                for entity in crate::jpa::entities(
                    self.model,
                    self.tables,
                    self.strategy,
                    |ns| self.package(ns),
                    self.section["postgres"]["enable"] == true,
                )? {
                    if !artifact.binding.matches(&self.model["shapes"][entity.id]) {
                        continue;
                    }
                    let file = artifact
                        .path
                        .replace("{{packageDir}}", &entity.package.replace('.', "/"))
                        .replace("{{modelFileName}}", &self.strategy.file(name(entity.id)));
                    let path = self.destination(artifact.test, &file)?;
                    let root = self.entry["sourceOutputDir"]
                        .as_str()
                        .unwrap_or_default()
                        .trim_end_matches('/');
                    output_names
                        .java_names
                        .entry(root.into())
                        .or_default()
                        .register(&entity)?;
                    if paths.insert(path.clone(), &artifact.id).is_some() {
                        return Err(format!("Duplicate resolved output path '{path}'"));
                    }
                    entities.push((path, entity));
                }
                continue;
            }
            for group in self.expand(artifact) {
                let path = self.path(artifact, &group)?;
                if let Some(id) = paths.insert(path.clone(), &artifact.id) {
                    return Err(format!(
                        "Duplicate resolved output path '{path}': {id}, {}",
                        artifact.id
                    ));
                }
                jobs.push((path, artifact, group));
            }
        }
        if inspect.is_none() {
            for (path, entity) in entities {
                result.insert(&path, entity.source()?.into_bytes())?;
            }
        }
        let mut cache = RenderCache::new(self.model);
        if inspect.is_none()
            && sql
            && self.language == "python"
            && self.target["templateDirectory"]
                .as_str()
                .is_none_or(|d| d.trim_end_matches('/') == "classpath:python/src/db")
        {
            for service in self.services {
                let package = self.package(namespace(&service.id));
                let view = self.view(service, &package);
                for (file, text) in cache.sql_models.enums(&view, programs)? {
                    let path = self.destination(false, &file)?;
                    if paths.contains_key(&path) {
                        return Err(format!("Duplicate resolved output path '{path}'"));
                    }
                    output_names.enum_modules.insert(PathBuf::from(&path));
                    result.insert(&path, text.into_bytes())?;
                }
            }
        }
        for (path, a, g) in jobs {
            let package = self.package(namespace(&g.service.id));
            let mut v = self.view(g.service, &package);
            v.id = &a.id;
            v.template = &a.template;
            v.role = &a.role;
            v.variant = &a.variant;
            v.subject = g.subject;
            v.tag = g.tag;
            if let Some(group) = &g.members {
                if a.binding.kind == "operation" {
                    v.operations = group
                } else {
                    v.models = group
                }
            }
            if sql
                && self.language == "python"
                && a.id == "python.sql.db.postgres.testcontainers_stub"
                && crate::sql_support::should_skip(&v, &cache.sql_support)
            {
                continue;
            }
            if let Some((wanted, contexts)) = inspect {
                if path == *wanted && !matches!(a.source, Source::Copy(_)) {
                    contexts.push(crate::external::inspect(&v, &programs.sql)?);
                }
                continue;
            }
            let data = match &a.source {
                Source::Copy(bytes) => bytes.clone(),
                Source::Template(dir) => programs
                    .render(&v, dir)
                    .map_err(|e| format!("{}: {e}", a.id))?
                    .into_bytes(),
                Source::Bundled => {
                    // A model group can narrow the set of reserved class names.
                    let text = if a.binding.kind == "model" && g.members.is_some() {
                        render(&v, &mut RenderCache::new(self.model), programs)
                    } else {
                        render(&v, &mut cache, programs)
                    }
                    .map_err(|e| format!("{} ({}): {e}", a.id, g.service.id))?;
                    if text.is_empty() && sql {
                        continue;
                    }
                    text.into_bytes()
                }
            };
            result.insert(&path, data)?;
        }
        Ok(())
    }

    fn view<'a>(&'a self, service: &'a Service, package: &'a str) -> View<'a> {
        View {
            model: self.model,
            language: self.language,
            settings: self.settings,
            output: self.entry,
            service: &service.id,
            operations: &service.operations,
            models: self.models,
            subject: None,
            tag: None,
            role: "sql",
            variant: "",
            template: "",
            id: "",
            package,
            strategy: self.strategy,
            root: self.root,
        }
    }

    fn expand<'a>(&'a self, a: &Artifact) -> Vec<Group<'a>> {
        let namespaces = selector(self.entry, "namespaces");
        let matches = |id: &str| namespaces.is_empty() || namespaces.contains(namespace(id));
        let mut result = vec![];
        let mut emitted = BTreeSet::new();
        for service in self.services {
            let ids = match a.binding.kind.as_str() {
                "once" => {
                    let first = self.services.iter().min_by_key(|s| name(&s.id)).unwrap();
                    result.push(Group::service(first));
                    break;
                }
                "service" => {
                    if a.template.starts_with("models/") && !matches(&service.id) {
                        continue;
                    }
                    if a.path.contains("{{service") || emitted.insert(namespace(&service.id)) {
                        result.push(Group::service(service));
                    }
                    continue;
                }
                "model" if a.binding.filters.iter().any(|f| f["kind"] == "alias") => self.aliases,
                "model" => self.models,
                _ => &service.operations,
            };
            let mut groups: BTreeMap<Option<&str>, Vec<String>> = BTreeMap::new();
            for id in ids {
                if a.binding.kind == "model" && !matches(id) {
                    continue;
                }
                let shape = &self.model["shapes"][id];
                if !a.binding.matches(shape) {
                    continue;
                }
                match a.binding.group_by.as_deref() {
                    Some("tag") => {
                        for tag in model::tags(shape) {
                            groups.entry(Some(tag)).or_default().push(id.clone());
                        }
                    }
                    Some("all") => groups.entry(None).or_default().push(id.clone()),
                    _ => result.push(Group {
                        subject: Some(id),
                        ..Group::service(service)
                    }),
                }
            }
            for (tag, ids) in groups {
                result.push(Group {
                    tag,
                    members: Some(ids),
                    ..Group::service(service)
                });
            }
            if a.binding.kind == "model" {
                break;
            }
        }
        result
    }

    fn package(&self, ns: &str) -> String {
        if let Some(package) = self.entry["packageName"]
            .as_str()
            .or_else(|| self.target["packageName"].as_str())
        {
            return package.to_string();
        }
        let mut parts: Vec<_> = self
            .root_namespace()
            .split('.')
            .filter(|s| !s.is_empty())
            .collect();
        let package = self.strategy.package(ns);
        if !package.is_empty() {
            parts.push(&package)
        }
        parts.join(self.strategy.separator())
    }

    fn root_namespace(&self) -> &str {
        self.section["rootNamespace"].as_str().unwrap_or_default()
    }

    fn destination(&self, test: bool, path: &str) -> Result<String> {
        if path.contains("{{") || path.contains("}}") {
            return Err(format!("unresolved path placeholder: {path}"));
        }
        let base = self.entry[if test {
            "testOutputDir"
        } else {
            "sourceOutputDir"
        }]
        .as_str()
        .ok_or("missing output directory")?;
        if base.starts_with('/') || base.is_empty() {
            return Err(format!("unsafe output directory: {base:?}"));
        }
        let base = base.trim_end_matches('/');
        deck::relative(path)?;
        if base == "." {
            return Ok(path.to_owned());
        }
        let path = format!("{base}/{path}");
        deck::relative(&path)?;
        Ok(path)
    }

    fn path(&self, a: &Artifact, g: &Group<'_>) -> Result<String> {
        let mut path = a.path.clone();
        let mut set =
            |key: &str, value: &str| path = path.replace(&format!("{{{{{key}}}}}"), value);
        let service = &g.service.id;
        let mut ns = Some(namespace(service));
        if a.binding.kind == "model" {
            ns = g.subject.map(namespace).or_else(|| {
                g.members.as_ref().and_then(|ids| {
                    let first = namespace(ids.first()?);
                    ids.iter().all(|id| namespace(id) == first).then_some(first)
                })
            });
        } else if a.binding.kind == "once" {
            if !self
                .services
                .iter()
                .all(|s| namespace(&s.id) == namespace(service))
            {
                ns = None
            }
        } else {
            set("serviceName", name(service));
            set("serviceClassName", &self.strategy.base_class(name(service)));
            set("serviceFileName", &self.strategy.base_file(name(service)));
            set("serviceModuleName", &self.strategy.member(name(service)));
            set("serviceShapeId", service);
            set("serviceNamespace", namespace(service));
            set(
                "serviceVersion",
                self.model["shapes"][service]["version"]
                    .as_str()
                    .unwrap_or_default(),
            );
        }
        if let Some(ns) = ns {
            set("packageName", &self.package(ns));
            set("smithyNamespaceDir", &ns.replace('.', "/"));
            if matches!(a.binding.kind.as_str(), "model" | "once") {
                set("modelNamespace", ns)
            }
        } else if [
            "{{packageName}}",
            "{{modelNamespace}}",
            "{{smithyNamespaceDir}}",
        ]
        .iter()
        .any(|token| a.path.contains(token))
        {
            return Err(format!(
                "{}: {} binding spans multiple namespaces",
                a.id, a.binding.kind
            ));
        }
        if let Some(id) = g.subject {
            let kind = &a.binding.kind;
            set(&format!("{kind}Name"), name(id));
            let (class, file) = if kind == "model" {
                (self.strategy.class(name(id)), self.strategy.file(name(id)))
            } else {
                (
                    self.strategy.base_class(name(id)),
                    self.strategy.base_file(name(id)),
                )
            };
            set(&format!("{kind}ClassName"), &class);
            set(&format!("{kind}FileName"), &file);
            set(&format!("{kind}ShapeId"), id);
            set(&format!("{kind}Namespace"), namespace(id));
        }
        if let Some(tag) = g.tag {
            set("tagName", &self.strategy.member(tag))
        }
        let root = self.root_namespace().replace('.', "/");
        if root.is_empty() {
            path = path.replace("{{rootNamespaceDir}}/", "")
        }
        path = path.replace("{{rootNamespaceDir}}", &root);
        self.destination(a.test, &path)
            .map_err(|e| format!("{}: {e}", a.id))
    }
}

/// One renderer in one output plan. Operations can belong to several services
/// with different auth and errors, and a group can select a subset of them.
pub(crate) struct OperationCache<'a, T> {
    shapes: &'a Value,
    services: BTreeMap<String, ServiceOperations<'a, T>>,
}

struct ServiceOperations<'a, T> {
    by_id: HashMap<&'a str, Rc<T>>,
    ordered: BTreeMap<Vec<String>, Vec<Rc<T>>>,
}

impl<'a, T> OperationCache<'a, T> {
    pub(crate) fn new(model: &'a Value) -> Self {
        Self {
            shapes: &model["shapes"],
            services: BTreeMap::new(),
        }
    }

    pub(crate) fn select(
        &mut self,
        v: &View<'_>,
        build: impl Fn(&'a Value, &'a str) -> Result<T>,
        key: impl Fn(&T) -> (&'a str, &'a str),
    ) -> Result<&[Rc<T>]> {
        let service = self
            .services
            .entry(v.service.to_owned())
            .or_insert_with(|| ServiceOperations {
                by_id: HashMap::new(),
                ordered: BTreeMap::new(),
            });
        if !service.ordered.contains_key(v.operations) {
            // Build in the first requesting view's order so failures precede sorting.
            let shapes = self.shapes.as_object().ok_or("missing shapes")?;
            let mut ops = Vec::with_capacity(v.operations.len());
            for id in v.operations {
                if let Some(op) = service.by_id.get(id.as_str()) {
                    ops.push(Rc::clone(op));
                } else {
                    let (id, _) = shapes
                        .get_key_value(id)
                        .ok_or_else(|| format!("{}: unresolved operation {id}", v.service))?;
                    let op = Rc::new(build(self.shapes, id)?);
                    service.by_id.insert(id, Rc::clone(&op));
                    ops.push(op);
                }
            }
            ops.sort_by_key(|op| key(op));
            service.ordered.insert(v.operations.to_vec(), ops);
        }
        Ok(&service.ordered[v.operations])
    }
}

struct RenderCache<'a> {
    py_models: crate::py_models::ValidationCache,
    fastapi: crate::fastapi::Cache<'a>,
    httpx: crate::httpx::Cache<'a>,
    sql_models: crate::sql_models::Cache<'a>,
    sql_support: crate::sql_support::Cache<'a>,
}

impl<'a> RenderCache<'a> {
    fn new(model: &'a Value) -> Self {
        Self {
            py_models: Default::default(),
            fastapi: crate::fastapi::Cache::new(model),
            httpx: crate::httpx::Cache::new(model),
            sql_models: crate::sql_models::Cache::new(model),
            sql_support: crate::sql_support::Cache::new(model),
        }
    }
}

fn render(v: &View<'_>, cache: &mut RenderCache<'_>, programs: &mut Programs) -> Result<String> {
    let sql = programs
        .sql
        .schema
        .ok_or("missing SQL schema for Python SQL");
    match (v.language, v.role, v.template) {
        ("rust", _, _) => crate::reqwest::render(v, programs),
        ("typescript", "models", _) => crate::ts_models::render(v, programs),
        ("typescript", "client", _) => crate::ts_client::render(v, programs),
        ("python", "sql", "models/models.ssp" | "service_protocol.ssp") => {
            cache.sql_models.render(v, programs, sql?)
        }
        ("python", "sql", "postgres/service_psycopg.ssp" | "sqlite/service_aiosqlite.ssp") => {
            crate::sql_repo::render(v, programs, sql?)
        }
        ("python", "sql", _) => crate::sql_support::render(v, &mut cache.sql_support, programs),
        ("python", "models", _) | ("python", _, "models/model_validation.ssp") => {
            crate::py_models::render(v, &mut cache.py_models, programs)
        }
        ("python", _, "operation_bindings.ssp") => crate::py_bindings::render(v, programs),
        ("python", "server", _) => crate::fastapi::render(v, &mut cache.fastapi, programs),
        ("python", "client", _) => crate::httpx::render(v, &mut cache.httpx, programs),
        _ => Err(format!("no bundled renderer for {}", v.id)),
    }
}

#[cfg(test)]
mod path_tests {
    use super::*;

    #[test]
    fn nested_siblings_keep_component_order_and_reject_conflicts_and_aliases() {
        let paths = ["a/b/c", "a/b.txt", "a/bb", "a.txt", "aa/file", "β"];
        let mut reversed = paths;
        reversed.reverse();
        for order in [paths, reversed] {
            let mut result = Generation::default();
            for path in order {
                result.insert(path, vec![1]).unwrap();
            }
            for path in ["a", "a/b", "a/b/c/d", "aa/file/x/y", "β/child"] {
                assert_eq!(
                    result.insert(path, vec![1]).unwrap_err(),
                    format!("file and directory conflict: {path}")
                );
            }
            for alias in ["a//b/c", "a/./b/c", "a/b/c/", r"a\b\c"] {
                assert_eq!(
                    result.insert(alias, vec![1]).unwrap_err(),
                    format!("unsafe relative path: {alias:?}")
                );
            }
            assert!(result.artifacts.keys().eq(paths.map(Path::new)));
        }
    }

    #[test]
    fn paths_conflict_in_both_orders_but_shared_directories_and_identical_files_are_valid() {
        for (first, second) in [("src/a", "src/a/b/c"), ("src/a/b/c", "src/a")] {
            let mut result = Generation::default();
            for path in ["src/a.py", "src/aa", "src/b", first, first] {
                result.insert(path, vec![1]).unwrap();
            }
            assert!(
                result
                    .insert(first, vec![2])
                    .unwrap_err()
                    .contains("path collision")
            );
            assert!(
                result
                    .insert(second, vec![1])
                    .unwrap_err()
                    .contains("file and directory conflict")
            );
            assert_eq!(result.artifacts.len(), 4);
        }
    }
}
