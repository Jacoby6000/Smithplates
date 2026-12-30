//! Source-only templates. The planner authorizes a deck; this module confines
//! its files to that directory and checks the whole program before running it.
use crate::View;
use askama_parser::node::{Lit, Whitespace, Ws};
use askama_parser::{Ast, LetValueOrBlock, Node, Span, Syntax, Target};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

mod expression;
mod inspect;
pub use inspect::inspect;
pub(crate) mod record;
mod schema;
mod sql;
#[cfg(test)]
mod tests;

use expression::Term;
use schema::{Data, Type};

type Result<T> = std::result::Result<T, String>;
type Block = Vec<Step>;
type Scope = Vec<(String, Type)>;

/// One language in one generation. The planner groups jobs by artifact,
/// so keep only the last custom deck program and the fixed set of pages.
#[derive(Default)]
pub(crate) struct Programs<'a> {
    deck: Option<DeckProgram>,
    pages: HashMap<&'static str, (Type, Block)>,
    protected_http: bool,
    pub(crate) sql: crate::sql_models::SqlContext<'a>,
}

struct Context<'a> {
    view: &'a View<'a>,
    sql: &'a crate::sql_models::SqlContext<'a>,
}

impl<'a> std::ops::Deref for Context<'a> {
    type Target = View<'a>;

    fn deref(&self) -> &Self::Target {
        self.view
    }
}

struct DeckProgram {
    root: PathBuf,
    name: String,
    bindings: schema::Bindings,
    block: Block,
}

#[cfg(test)]
pub(crate) fn compare_pages(
    view: View<'_>,
    render: fn(&View<'_>, &mut Programs) -> Result<String>,
) -> Result<String> {
    let bundled = render(&view, &mut Programs::default())?;
    let mut settings = view.settings.clone();
    settings["enableExternalTemplates"] = true.into();
    settings["templateSourcesDirectory"] = "templates".into();
    let checked = View {
        settings: &settings,
        ..view
    };
    assert_eq!(
        render(&checked, &mut Programs::default())?,
        bundled,
        "{}",
        view.template
    );
    Ok(bundled)
}

impl Programs<'_> {
    pub fn new(protected_http: bool) -> Self {
        Self {
            protected_http,
            ..Self::default()
        }
    }

    pub(crate) fn protect_http(&mut self) {
        if !self.protected_http {
            // A public service may have cached pages and includes without byte checks.
            self.pages.clear();
            self.protected_http = true;
        }
    }

    /// `root` is the canonical directory authorized by the planner.
    pub fn render(&mut self, v: &View<'_>, root: &Path) -> Result<String> {
        if v.settings["enableExternalTemplates"] != true {
            return Err(format!(
                "{}: enableExternalTemplates required for filesystem templates",
                v.language
            ));
        }
        let bindings = schema::Bindings::new(v);
        let program = match &self.deck {
            Some(p) if p.root == root && p.name == v.template && p.bindings == bindings => p,
            _ => self.deck.insert(DeckProgram {
                root: root.into(),
                name: v.template.into(),
                bindings,
                block: compile(bindings, root, v.template, None, false)?,
            }),
        };
        let ctx = Context {
            view: v,
            sql: &self.sql,
        };
        execute(&ctx, &program.block, vec![]).map_err(|e| format!("{}: {e}", v.template))
    }

    /// Use the same typed view and postprocessing for both sources of a page.
    pub(crate) fn page<T: askama::Template + record::Expose>(
        &mut self,
        v: &View<'_>,
        name: &'static str,
        page: &T,
    ) -> Result<String> {
        if v.settings["templateSourcesDirectory"].is_null() {
            return page.render().map_err(|e| e.to_string());
        }
        let (ty, block) = match self.pages.entry(name) {
            std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::hash_map::Entry::Vacant(entry) => {
                let root = sources(v)?.ok_or("expected templateSourcesDirectory")?;
                let program = compile(
                    schema::Bindings::new(v),
                    &root,
                    name,
                    Some(T::TYPE),
                    self.protected_http,
                )?;
                entry.insert((T::TYPE, program))
            }
        };
        if *ty != T::TYPE {
            return Err(format!("inconsistent view type for {name}"));
        }
        let ctx = Context {
            view: v,
            sql: &self.sql,
        };
        execute(&ctx, block, vec![page.data()]).map_err(|e| format!("{name}: {e}"))
    }

    pub fn verbatim(&self, v: &View<'_>, name: &str, bundled: &str) -> Result<String> {
        let Some(root) = sources(v)? else {
            return Ok(bundled.to_owned());
        };
        let path = Path::new(name);
        let full = resolve(&root, path)?;
        let text =
            fs::read_to_string(full).map_err(|e| format!("cannot read template {name}: {e}"))?;
        if self.protected_http {
            check_http_source(path, &text)?;
        }
        Ok(text)
    }
}

fn sources(v: &View<'_>) -> Result<Option<PathBuf>> {
    let Some(path) = v.settings["templateSourcesDirectory"].as_str() else {
        return Ok(None);
    };
    if v.settings["enableExternalTemplates"] != true {
        return Err("templateSourcesDirectory requires enableExternalTemplates".into());
    }
    let root = v
        .root
        .join(path)
        .canonicalize()
        .map_err(|e| format!("{path}: {e}"))?;
    if !root.is_dir() {
        return Err(format!("expected a template source directory: {path}"));
    }
    Ok(Some(root))
}

fn check_http_source(path: &Path, text: &str) -> Result<()> {
    let name = path.to_string_lossy().replace('\\', "/");
    if let Some(bundled) = crate::resources::http_page(&name)
        && bundled != text.as_bytes()
    {
        return Err(format!(
            "{name}: authenticated or signed operations require unmodified bundled HTTP sources"
        ));
    }
    Ok(())
}

fn resolve(root: &Path, path: &Path) -> Result<PathBuf> {
    let full = root
        .join(path)
        .canonicalize()
        .map_err(|e| format!("cannot resolve template {}: {e}", path.display()))?;
    if !full.starts_with(root) || !full.is_file() {
        return Err(format!(
            "{} must be a regular file inside the deck directory",
            path.display()
        ));
    }
    Ok(full)
}

fn compile(
    bindings: schema::Bindings,
    root: &Path,
    name: &str,
    page: Option<Type>,
    protected: bool,
) -> Result<Block> {
    let mut compiler = Compiler {
        root,
        bindings,
        page: page.is_some(),
        protected,
        sources: HashMap::new(),
        stack: vec![],
        remaining: 4 * 1024 * 1024,
    };
    let mut scope = vec![];
    if let Some(ty) = page {
        scope.push((String::new(), ty));
    }
    compiler.file(Path::new(""), name, &mut scope, 0)
}

fn execute<'a>(v: &'a Context<'a>, program: &Block, locals: Vec<Data<'a>>) -> Result<String> {
    let mut run = Run {
        view: v,
        locals,
        out: String::new(),
        remaining: 2_000_000,
    };
    run.block(program)?;
    Ok(run.out)
}

struct Compiler<'a> {
    root: &'a Path,
    bindings: schema::Bindings,
    page: bool,
    protected: bool,
    sources: HashMap<PathBuf, Rc<str>>,
    stack: Vec<PathBuf>,
    remaining: usize,
}

struct Source<'s> {
    path: &'s Path,
    text: &'s str,
}

impl Source<'_> {
    fn err(&self, span: Span, msg: impl std::fmt::Display) -> String {
        self.error_at(span.byte_range().map_or(0, |r| r.start), msg)
    }

    fn error_at(&self, offset: usize, msg: impl std::fmt::Display) -> String {
        let prefix = &self.text[..self.text.floor_char_boundary(offset)];
        let line = prefix.matches('\n').count() + 1;
        let current = prefix.rsplit_once('\n').map_or(prefix, |(_, tail)| tail);
        let col = current.chars().count() + 1;
        format!("{}:{line}:{col}: {msg}", self.path.display())
    }
}

// Terms contain only checked projections and allowlisted operations. Locals
// occupy the same slots in the type environment and in the runtime stack.
enum Step {
    Text(String),
    Print(Term),
    Bind(Term),
    Include(PathBuf, Rc<Block>),
    If(Vec<(Option<Term>, Block)>),
    For(Term, Block, Block),
}

fn identifier<'s>(target: &Target<'s>) -> Option<&'s str> {
    match target {
        Target::Name(n) if **n != "loop" => Some(**n),
        _ => None,
    }
}

fn some_binding<'s>(target: &Target<'s>) -> Option<&'s str> {
    if let Target::Tuple(t) = target
        && let [part] = t.0.as_slice()
        && *part.name == "Some"
        && part.generics.is_none()
        && let [var] = t.1.as_slice()
    {
        return identifier(var);
    }
    None
}

impl Compiler<'_> {
    fn file(
        &mut self,
        parent: &Path,
        name: &str,
        scope: &mut Scope,
        depth: usize,
    ) -> Result<Block> {
        crate::deck::relative(name)?;
        let path = parent.join(name);
        let full = resolve(self.root, &path)?;
        if self.stack.contains(&full) {
            return Err(format!("include cycle at {}", path.display()));
        }
        if self.stack.len() >= 16 {
            return Err("template include depth exceeds 16 files".into());
        }
        let text = if let Some(text) = self.sources.get(&full) {
            Rc::clone(text)
        } else {
            if full.metadata().map_err(|e| e.to_string())?.len() > self.remaining as u64 {
                return Err(format!(
                    "{} exceeds the template source budget",
                    path.display()
                ));
            }
            let text: Rc<str> = fs::read_to_string(&full)
                .map_err(|e| format!("cannot read template {}: {e}", path.display()))?
                .into();
            self.sources.insert(full.clone(), text.clone());
            text
        };
        if self.protected {
            check_http_source(&path, &text)?;
        }
        // Count repeated includes too, including empty fragments.
        self.remaining = self
            .remaining
            .checked_sub(text.len() + 256)
            .ok_or("expanded template source exceeds 4 MiB")?;
        // Match Askama's default keep_trailing_newline=false on page sources.
        // Standalone external decks retain their literal final newline.
        let text = if self.page {
            text.strip_suffix('\n').unwrap_or(&text)
        } else {
            &text
        };
        let src = Source { path: &path, text };
        let ast = Ast::from_str(text, None, &Syntax::default()).map_err(|e| {
            src.error_at(
                e.offset,
                e.message.as_deref().unwrap_or("invalid Askama syntax"),
            )
        })?;
        self.stack.push(full);
        let block = self.block(&src, ast.nodes(), scope, depth, Ws(None, None))?;
        self.stack.pop();
        Ok(block)
    }

    fn block(
        &mut self,
        src: &Source<'_>,
        nodes: &[Box<Node<'_>>],
        scope: &mut Scope,
        depth: usize,
        edges: Ws,
    ) -> Result<Block> {
        if depth > 48 {
            return Err(format!(
                "{}: template nesting exceeds 48 blocks",
                src.path.display()
            ));
        }
        let base = scope.len();
        let mut steps = Vec::new();
        // A block fixes the source directory, include stack and nesting depth.
        // Only a local binding changes the slots visible to later includes.
        let mut includes = HashMap::<&str, (usize, Rc<Block>)>::new();
        for (i, node) in nodes.iter().enumerate() {
            let error = |msg: &str| src.err(node.span(), msg);
            let term = |expr| src.term(self.bindings, scope, expr);
            steps.push(match node.as_ref() {
                Node::Lit(lit) => {
                    if let Some(pos) = lit.val.find("<%") {
                        let start = lit.val.span().byte_range().map_or(0, |range| range.start);
                        return Err(src.error_at(
                            start + pos,
                            "Scala SSP is unsupported; use checked Askama syntax",
                        ));
                    }
                    let before = if i == 0 {
                        edges.0
                    } else {
                        whitespace(&nodes[i - 1]).1
                    };
                    let after = nodes.get(i + 1).map_or(edges.1, |n| whitespace(n).0);
                    Step::Text(literal(lit, before, after))
                }
                Node::Raw(raw) => Step::Text(literal(&raw.lit, raw.ws1.1, raw.ws2.0)),
                Node::Comment(_) => continue,
                Node::Expr(_, expr) => {
                    let value = term(expr)?;
                    if !value.ty.scalar() {
                        return Err(src.err(
                            expr.span(),
                            format!("cannot print {:?}; expected Text, Bool or Int", value.ty),
                        ));
                    }
                    Step::Print(value)
                }
                Node::Let(bind) => {
                    let LetValueOrBlock::Value(expr) = &bind.val else {
                        return Err(error("block assignments are unsupported"));
                    };
                    if bind.ty.is_some() || bind.is_mutable {
                        return Err(error("expected an immutable, inferred binding"));
                    }
                    let var =
                        identifier(&bind.var).ok_or_else(|| error("expected a local name"))?;
                    let value = term(expr)?;
                    scope.push((var.into(), value.ty));
                    includes.clear();
                    Step::Bind(value)
                }
                Node::Include(inc) => {
                    let dir = if self.page {
                        Path::new("")
                    } else {
                        src.path.parent().unwrap_or(Path::new(""))
                    };
                    let body = if let Some((cost, body)) = includes.get(inc.path)
                        && *cost <= self.remaining
                    {
                        self.remaining -= cost;
                        Rc::clone(body)
                    } else {
                        // Charge the entire subtree on each use. On overflow,
                        // walk it again to report the precise failing include.
                        let before = self.remaining;
                        let body = self
                            .file(dir, inc.path, scope, depth + 1)
                            .map_err(|e| format!("{e}\n  {}", error("included here")))?;
                        let body = Rc::new(body);
                        includes.insert(inc.path, (before - self.remaining, Rc::clone(&body)));
                        body
                    };
                    Step::Include(dir.join(inc.path), body)
                }
                Node::If(branches) => {
                    let mut checked = Vec::new();
                    for (idx, branch) in branches.branches.iter().enumerate() {
                        let outer = scope.len();
                        let test = if let Some(cond) = &branch.cond {
                            let value = src.term(self.bindings, scope, &cond.expr)?;
                            if let Some(target) = &cond.target {
                                let var = some_binding(target).ok_or_else(|| {
                                    src.err(cond.span(), "expected `if let Some(name) = optional`")
                                })?;
                                let Type::Optional(inner) = value.ty else {
                                    return Err(src.err(
                                        cond.expr.span(),
                                        format!("expected Optional, got {:?}", value.ty),
                                    ));
                                };
                                scope.push((var.into(), *inner));
                            } else {
                                src.expect(&cond.expr, value.ty, Type::Bool, "if")?;
                            }
                            Some(value)
                        } else {
                            None
                        };
                        let end = branches
                            .branches
                            .get(idx + 1)
                            .map_or(branches.ws.0, |b| b.ws.0);
                        let body =
                            self.block(src, &branch.nodes, scope, depth + 1, Ws(branch.ws.1, end))?;
                        scope.truncate(outer);
                        checked.push((test, body));
                    }
                    Step::If(checked)
                }
                Node::Loop(l) => {
                    if l.cond.is_some() {
                        return Err(error("filtered loops are unsupported; use an inner if"));
                    }
                    let list = term(&l.iter)?;
                    let Type::List(item) = list.ty else {
                        return Err(
                            src.err(l.iter.span(), format!("expected List, got {:?}", list.ty))
                        );
                    };
                    let outer = scope.len();
                    if let Type::Pair(left, right) = *item {
                        let Target::Tuple(pair) = &l.var else {
                            return Err(error("expected two loop variables"));
                        };
                        let [first, second] = pair.1.as_slice() else {
                            return Err(error("expected two loop variables"));
                        };
                        if !pair.0.is_empty() {
                            return Err(error("expected a tuple pattern"));
                        }
                        for (var, ty) in [(first, left), (second, right)] {
                            let var =
                                identifier(var).ok_or_else(|| error("expected a loop variable"))?;
                            scope.push((var.into(), *ty));
                        }
                    } else {
                        let var =
                            identifier(&l.var).ok_or_else(|| error("expected a loop variable"))?;
                        scope.push((var.into(), *item));
                    }
                    scope.push(("loop".into(), Type::Loop));
                    let body = self.block(src, &l.body, scope, depth + 1, Ws(l.ws1.1, l.ws2.0))?;
                    scope.truncate(outer);
                    let empty =
                        self.block(src, &l.else_nodes, scope, depth + 1, Ws(l.ws2.1, l.ws3.0))?;
                    Step::For(list, body, empty)
                }
                _ => {
                    return Err(error(
                        "unsupported tag; expected if, for, let, include or raw",
                    ));
                }
            });
        }
        scope.truncate(base);
        Ok(steps)
    }
}

fn whitespace(node: &Node<'_>) -> Ws {
    match node {
        Node::Comment(c) => c.ws,
        Node::Expr(ws, _) => *ws,
        Node::Let(b) => b.ws,
        Node::If(b) => Ws(b.branches[0].ws.0, b.ws.1),
        Node::Loop(l) => Ws(l.ws1.0, l.ws3.1),
        Node::Raw(r) => Ws(r.ws1.0, r.ws2.1),
        Node::Include(i) => i.ws,
        _ => Ws(None, None),
    }
}

fn literal(lit: &Lit<'_>, before: Option<Whitespace>, after: Option<Whitespace>) -> String {
    use Whitespace::*;
    fn trim(s: &str, mode: Option<Whitespace>) -> &str {
        match mode {
            Some(Suppress) => "",
            Some(Minimize) if s.contains('\n') => "\n",
            Some(Minimize) if !s.is_empty() => " ",
            _ => s,
        }
    }
    if lit.val.is_empty() {
        let mode = [Suppress, Minimize, Preserve]
            .into_iter()
            .find(|m| Some(*m) == before || Some(*m) == after);
        return trim(&lit.lws, mode).into();
    }
    format!(
        "{}{}{}",
        trim(&lit.lws, before),
        *lit.val,
        trim(&lit.rws, after)
    )
}

struct Run<'a> {
    view: &'a Context<'a>,
    locals: Vec<Data<'a>>,
    out: String,
    remaining: usize,
}

impl Run<'_> {
    fn block(&mut self, steps: &[Step]) -> Result<()> {
        let base = self.locals.len();
        self.remaining = self
            .remaining
            .checked_sub(steps.len() + 1)
            .ok_or("template step limit exceeded")?;
        for step in steps {
            match step {
                Step::Text(s) => self.out.push_str(s),
                Step::Print(t) => t.eval(self.view, &self.locals)?.append_to(&mut self.out),
                Step::Bind(t) => self.locals.push(t.eval(self.view, &self.locals)?),
                Step::Include(path, body) => self
                    .block(body)
                    .map_err(|e| format!("{}: {e}", path.display()))?,
                Step::If(branches) => {
                    for (test, body) in branches {
                        let outer = self.locals.len();
                        if let Some(test) = test {
                            match test.eval(self.view, &self.locals)? {
                                Data::Bool(false) | Data::Optional(None) => continue,
                                Data::Optional(Some(item)) => self.locals.push((*item).clone()),
                                Data::Bool(true) => {}
                                _ => unreachable!("checked condition"),
                            }
                        }
                        self.block(body)?;
                        self.locals.truncate(outer);
                        break;
                    }
                }
                Step::For(list, body, empty) => {
                    let Data::List(values) = list.eval(self.view, &self.locals)? else {
                        unreachable!("checked iteration")
                    };
                    if values.is_empty() {
                        self.block(empty)?;
                    }
                    let outer = self.locals.len();
                    for (index, value) in values.iter().enumerate() {
                        if let Data::Pair(pair) = value {
                            self.locals.extend([pair.0.clone(), pair.1.clone()]);
                        } else {
                            self.locals.push(value.clone());
                        }
                        self.locals.push(Data::Loop(index, values.len()));
                        self.block(body)?;
                        self.locals.truncate(outer);
                    }
                }
            }
            if self.out.len() > 32 * 1024 * 1024 {
                return Err("template output exceeds 32 MiB".into());
            }
        }
        self.locals.truncate(base);
        Ok(())
    }
}
