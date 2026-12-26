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
mod schema;
mod sql;
#[cfg(test)]
mod tests;

use expression::Term;
use schema::{Data, Type};

type Result<T> = std::result::Result<T, String>;
type Block<'a> = Vec<Step<'a>>;
type Scope = Vec<(String, Type)>;

/// `root` must be the trusted canonical directory selected by the planner.
pub fn render(v: &View<'_>, root: &Path) -> Result<String> {
    if v.settings["enableExternalTemplates"] != true {
        return Err(format!(
            "{}: enableExternalTemplates required for filesystem templates",
            v.language
        ));
    }
    let mut compiler = Compiler {
        root,
        view: v,
        sources: HashMap::new(),
        stack: vec![],
        remaining: 4 * 1024 * 1024,
    };
    let program = compiler.file(Path::new(""), v.template, &mut vec![], 0)?;
    let mut run = Run {
        locals: vec![],
        out: String::new(),
        remaining: 2_000_000,
    };
    run.block(&program)?;
    Ok(run.out)
}

struct Compiler<'a> {
    root: &'a Path,
    view: &'a View<'a>,
    sources: HashMap<PathBuf, Rc<str>>,
    stack: Vec<PathBuf>,
    remaining: usize,
}

struct Source<'s> {
    path: &'s Path,
    text: &'s str,
    lines: Vec<usize>,
}

impl Source<'_> {
    fn err(&self, span: Span, msg: impl std::fmt::Display) -> String {
        self.error_at(span.byte_range().map_or(0, |r| r.start), msg)
    }

    fn error_at(&self, offset: usize, msg: impl std::fmt::Display) -> String {
        let offset = self.text.floor_char_boundary(offset);
        let line = self.lines.partition_point(|&start| start <= offset);
        let col = self.text[self.lines[line - 1]..offset].chars().count() + 1;
        format!("{}:{line}:{col}: {msg}", self.path.display())
    }
}

// Terms contain only checked projections and allowlisted operations. Locals
// occupy the same slots in the type environment and in the runtime stack.
enum Step<'a> {
    Text(String),
    Print(Term<'a>),
    Bind(Term<'a>),
    Include(Block<'a>),
    If(Vec<(Option<Term<'a>>, Block<'a>)>),
    For(Term<'a>, Block<'a>, Block<'a>),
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

impl<'a> Compiler<'a> {
    fn file(
        &mut self,
        parent: &Path,
        name: &str,
        scope: &mut Scope,
        depth: usize,
    ) -> Result<Block<'a>> {
        crate::deck::relative(name)?;
        let path = parent.join(name);
        let full = self
            .root
            .join(&path)
            .canonicalize()
            .map_err(|e| format!("cannot resolve template {}: {e}", path.display()))?;
        if !full.starts_with(self.root) || !full.is_file() {
            return Err(format!(
                "{} must be a regular file inside the deck directory",
                path.display()
            ));
        }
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
        // Count repeated includes too, including empty fragments.
        self.remaining = self
            .remaining
            .checked_sub(text.len() + 256)
            .ok_or("expanded template source exceeds 4 MiB")?;
        let src = Source {
            path: &path,
            text: &text,
            lines: std::iter::once(0)
                .chain(text.match_indices('\n').map(|(i, _)| i + 1))
                .collect(),
        };
        let ast = Ast::from_str(&text, None, &Syntax::default()).map_err(|e| {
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
    ) -> Result<Block<'a>> {
        if depth > 48 {
            return Err(format!(
                "{}: template nesting exceeds 48 blocks",
                src.path.display()
            ));
        }
        let base = scope.len();
        let mut steps = Vec::new();
        for (i, node) in nodes.iter().enumerate() {
            let error = |msg: &str| src.err(node.span(), msg);
            let term = |expr| src.term(self.view, scope, expr);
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
                    Step::Bind(value)
                }
                Node::Include(inc) => {
                    let dir = src.path.parent().unwrap_or(Path::new(""));
                    Step::Include(
                        self.file(dir, inc.path, scope, depth + 1)
                            .map_err(|e| format!("{e}\n  {}", error("included here")))?,
                    )
                }
                Node::If(branches) => {
                    let mut checked = Vec::new();
                    for (idx, branch) in branches.branches.iter().enumerate() {
                        let outer = scope.len();
                        let test = if let Some(cond) = &branch.cond {
                            let value = src.term(self.view, scope, &cond.expr)?;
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
                    let var =
                        identifier(&l.var).ok_or_else(|| error("expected a loop variable"))?;
                    let list = term(&l.iter)?;
                    let Type::List(item) = list.ty else {
                        return Err(
                            src.err(l.iter.span(), format!("expected List, got {:?}", list.ty))
                        );
                    };
                    let outer = scope.len();
                    scope.push((var.into(), *item));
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
    locals: Vec<Data<'a>>,
    out: String,
    remaining: usize,
}

impl<'a> Run<'a> {
    fn block(&mut self, steps: &[Step<'a>]) -> Result<()> {
        let base = self.locals.len();
        self.remaining = self
            .remaining
            .checked_sub(steps.len() + 1)
            .ok_or("template step limit exceeded")?;
        for step in steps {
            match step {
                Step::Text(s) => self.out.push_str(s),
                Step::Print(t) => self.out.push_str(&t.eval(&self.locals)?.display()),
                Step::Bind(t) => self.locals.push(t.eval(&self.locals)?),
                Step::Include(body) => self.block(body)?,
                Step::If(branches) => {
                    for (test, body) in branches {
                        let outer = self.locals.len();
                        if let Some(test) = test {
                            match test.eval(&self.locals)? {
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
                    let Data::List(values) = list.eval(&self.locals)? else {
                        unreachable!("checked iteration")
                    };
                    if values.is_empty() {
                        self.block(empty)?;
                    }
                    let outer = self.locals.len();
                    for (index, value) in values.iter().enumerate() {
                        self.locals.push(value.clone());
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
