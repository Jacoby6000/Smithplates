use super::{Context, Data, Result, Scope, Source, Type, View, schema};
use askama_parser::{Expr, Num, WithSpan};
use std::cmp::Ordering;

type Expression<'s> = WithSpan<Box<Expr<'s>>>;
// The checked program owns only literals and instructions. Each invocation
// borrows its own projection, typed page and locals.
type Eval = dyn for<'a> Fn(&'a Context<'a>, &[Data<'a>]) -> Result<Data<'a>>;

pub(super) struct Term {
    pub ty: Type,
    run: Box<Eval>,
}

impl Term {
    pub fn new(
        ty: Type,
        f: impl for<'a> Fn(&'a Context<'a>, &[Data<'a>]) -> Result<Data<'a>> + 'static,
    ) -> Self {
        Self {
            ty,
            run: Box::new(f),
        }
    }

    pub fn constant(ty: Type, value: Data<'static>) -> Self {
        Self::new(ty, move |_, _| Ok(value.clone()))
    }

    pub fn map(self, ty: Type, f: impl for<'a> Fn(Data<'a>) -> Data<'a> + 'static) -> Self {
        Self::new(ty, move |v, locals| self.eval(v, locals).map(&f))
    }

    pub fn project(
        self,
        ty: Type,
        f: impl for<'a> Fn(&'a View<'a>, Data<'a>) -> Data<'a> + 'static,
    ) -> Self {
        Self::new(ty, move |v, locals| Ok(f(v, self.eval(v, locals)?)))
    }

    pub fn eval<'a>(&self, v: &'a Context<'a>, locals: &[Data<'a>]) -> Result<Data<'a>> {
        let value = (self.run)(v, locals)?;
        if let Data::Text(s) = &value
            && s.len() > 4 * 1024 * 1024
        {
            return Err("template expression exceeds 4 MiB".into());
        }
        Ok(value)
    }
}

impl Source<'_> {
    pub fn expect(
        &self,
        expr: &Expression<'_>,
        got: Type,
        expected: Type,
        context: &str,
    ) -> Result<()> {
        if got == expected {
            return Ok(());
        }
        Err(self.err(
            expr.span(),
            format!("`{context}` expected {expected:?}, got {got:?}"),
        ))
    }

    pub fn term(
        &self,
        bindings: schema::Bindings,
        scope: &Scope,
        expr: &Expression<'_>,
    ) -> Result<Term> {
        use Type::*;
        let compile = |e| self.term(bindings, scope, e);
        let error = |msg: &str| self.err(expr.span(), msg);
        Ok(match &***expr {
            Expr::Var(var) => {
                if let Some((i, (_, ty))) = scope
                    .iter()
                    .enumerate()
                    .rev()
                    .find(|(_, (key, _))| key == var)
                {
                    Term::new(*ty, move |_, locals| Ok(locals[i].clone()))
                } else if let Some((_, ty @ Record(_))) = scope.first() {
                    let page = Term::new(*ty, |_, locals| Ok(locals[0].clone()));
                    schema::property(page, var).map_err(|e| error(&e))?
                } else {
                    schema::root(bindings, var).map_err(|e| error(&e))?
                }
            }
            Expr::BoolLit(b) => Term::constant(Bool, Data::Bool(*b)),
            Expr::NumLit(_, Num::Int(n, None)) => Term::constant(
                Int,
                Data::Int(
                    n.parse()
                        .map_err(|_| error("expected a nonnegative decimal integer"))?,
                ),
            ),
            Expr::StrLit(lit) if lit.prefix.is_none() => {
                let text: String = serde_json::from_str(&format!("\"{}\"", lit.content))
                    .map_err(|_| error("expected a string with JSON escapes"))?;
                Term::constant(Text, Data::text(text))
            }
            Expr::Group(inner) | Expr::Unary("&", inner) => compile(inner)?,
            Expr::Unary("!", inner) => {
                let val = compile(inner)?;
                self.expect(inner, val.ty, Bool, "!")?;
                val.map(Bool, |d| Data::Bool(matches!(d, Data::Bool(false))))
            }
            Expr::AssociatedItem(inner, field) if field.generics.is_none() => {
                schema::property(compile(inner)?, &field.name)
                    .map_err(|e| self.err(field.name.span(), e))?
            }
            Expr::BinOp(op) => {
                let lhs = compile(&op.lhs)?;
                let rhs = compile(&op.rhs)?;
                if matches!(op.op, "&&" | "||") {
                    self.expect(&op.lhs, lhs.ty, Bool, op.op)?;
                    self.expect(&op.rhs, rhs.ty, Bool, op.op)?;
                    let short = op.op == "||";
                    Term::new(Bool, move |v, locals| {
                        if matches!(lhs.eval(v, locals)?, Data::Bool(b) if b == short) {
                            Ok(Data::Bool(short))
                        } else {
                            rhs.eval(v, locals)
                        }
                    })
                } else {
                    let compare: fn(Ordering) -> bool = match op.op {
                        "==" => Ordering::is_eq,
                        "!=" => Ordering::is_ne,
                        "<" => Ordering::is_lt,
                        "<=" => Ordering::is_le,
                        ">" => Ordering::is_gt,
                        ">=" => Ordering::is_ge,
                        _ => return Err(error(&format!("unsupported operator `{}`", op.op))),
                    };
                    if !lhs.ty.scalar() {
                        return Err(error("comparisons require scalar values"));
                    }
                    self.expect(&op.rhs, rhs.ty, lhs.ty, op.op)?;
                    Term::new(Bool, move |v, locals| {
                        let order = match (lhs.eval(v, locals)?, rhs.eval(v, locals)?) {
                            (Data::Text(l), Data::Text(r)) => l.cmp(&r),
                            (Data::Bool(l), Data::Bool(r)) => l.cmp(&r),
                            (Data::Int(l), Data::Int(r)) => l.cmp(&r),
                            _ => unreachable!("checked comparison"),
                        };
                        Ok(Data::Bool(compare(order)))
                    })
                }
            }
            Expr::Call(call) if call.generics.is_none() => {
                let (base, name) = match &**call.path {
                    Expr::Var(name) => (None, *name),
                    Expr::Path(parts)
                        if let [prefix, ident] = parts.as_slice()
                            && *prefix.name == "crate"
                            && prefix.generics.is_none()
                            && ident.generics.is_none() =>
                    {
                        (None, *ident.name)
                    }
                    Expr::AssociatedItem(obj, field) if field.generics.is_none() => {
                        (Some(compile(obj)?), *field.name)
                    }
                    _ => return Err(error("only named template helpers and methods are allowed")),
                };
                let receiver = base.as_ref().map(|t| t.ty);
                let (ty, params, func) = if let Some(Record(def)) = receiver {
                    let &(method, params, ty) = def
                        .methods
                        .iter()
                        .find(|&&(method, _, _)| method == name)
                        .ok_or_else(|| error(&format!("no method `{name}` on {}", def.name)))?;
                    (ty, params, Callable::Method(method))
                } else {
                    let (ty, params, func) = signature(receiver, name).ok_or_else(|| {
                        error(&match &base {
                            Some(t) => format!("no method `{name}` on {:?}", t.ty),
                            None => format!("unknown template helper `{name}`"),
                        })
                    })?;
                    (ty, params, Callable::Function(func))
                };
                if params.len() != call.args.len() {
                    return Err(error(&format!(
                        "`{name}` expected {} arguments, got {}",
                        params.len(),
                        call.args.len()
                    )));
                }
                let mut args: Vec<_> = base.into_iter().collect();
                for (arg, &expected) in call.args.iter().zip(params) {
                    let val = compile(arg)?;
                    self.expect(arg, val.ty, expected, name)?;
                    args.push(val);
                }
                Term::new(ty, move |v, locals| {
                    let values = args
                        .iter()
                        .map(|arg| arg.eval(v, locals))
                        .collect::<Result<Vec<_>>>()?;
                    Ok(match func {
                        Callable::Function(f) => f(v, &values),
                        Callable::Method(key) => {
                            let Data::Record(obj) = values[0] else {
                                unreachable!("checked receiver")
                            };
                            obj.call(key, &values[1..])
                        }
                    })
                })
            }
            _ => return Err(error("unsupported expression in checked template")),
        })
    }
}

// The receiver, when present, is argument zero of the implementation.
type Function = for<'a> fn(&'a View<'a>, &[Data<'a>]) -> Data<'a>;
type Signature = (Type, &'static [Type], Function);
enum Callable {
    Function(Function),
    Method(&'static str),
}

fn signature(receiver: Option<Type>, name: &str) -> Option<Signature> {
    use Type::*;
    Some(match (receiver, name) {
        (Some(Optional(inner)), "iter") => (List(inner), &[], |_, a| {
            let Data::Optional(option) = &a[0] else {
                unreachable!("checked option")
            };
            Data::list(option.iter().map(|v| (**v).clone()))
        }),
        (None, "quote") => (Text, &[Text], |_, a| {
            Data::text(format!("{:?}", a[0].as_str()))
        }),
        (None, "json_quote") => (Text, &[Text], |_, a| {
            Data::text(serde_json::Value::from(a[0].as_str()).to_string())
        }),
        (None, "name") => (Text, &[Text], |_, a| Data::text(crate::name(a[0].as_str()))),
        (None, "namespace") => (Text, &[Text], |_, a| {
            Data::text(crate::namespace(a[0].as_str()))
        }),
        (None, "class") => (Text, &[Text], |v, a| {
            Data::text(v.strategy.class(a[0].as_str()))
        }),
        (None, "member") => (Text, &[Text], |v, a| {
            Data::text(v.strategy.member(a[0].as_str()))
        }),
        (None, "constant") => (Text, &[Text], |v, a| {
            Data::text(v.strategy.constant(a[0].as_str()))
        }),
        (None, "function") => (Text, &[Text], |v, a| {
            Data::text(v.strategy.function(a[0].as_str()))
        }),
        (None, "file") => (Text, &[Text], |v, a| {
            Data::text(v.strategy.file(a[0].as_str()))
        }),
        (None, "package") => (Text, &[Text], |v, a| {
            Data::text(v.strategy.package(a[0].as_str()))
        }),
        (None, "render_type") => (Text, &[Text, Bool], |v, a| {
            Data::text(v.strategy.render_type(
                v.model,
                a[0].as_str(),
                matches!(a[1], Data::Bool(true)),
            ))
        }),
        (Some(Optional(_)), "is_some") => (Bool, &[], |_, a| {
            Data::Bool(matches!(a[0], Data::Optional(Some(_))))
        }),
        (Some(Optional(_)), "is_none") => (Bool, &[], |_, a| {
            Data::Bool(matches!(a[0], Data::Optional(None)))
        }),
        (Some(List(_) | Text), "is_empty") => (Bool, &[], |_, a| Data::Bool(len(&a[0]) == 0)),
        (Some(List(_) | Text), "len") => (Int, &[], |_, a| Data::Int(len(&a[0]) as u64)),
        (Some(Text), "contains") => (Bool, &[Text], |_, a| {
            Data::Bool(a[0].as_str().contains(a[1].as_str()))
        }),
        (Some(Service | Operation | Model | Field), "has_trait") => (Bool, &[Text], |v, a| {
            Data::Bool(a[0].node(v)["traits"].get(a[1].as_str()).is_some())
        }),
        (Some(Service | Operation | Model | Field), "get_trait") => {
            (Optional(&Node), &[Text], |v, a| {
                Data::optional(a[0].node(v)["traits"].get(a[1].as_str()).map(Data::Node))
            })
        }
        (Some(Node), "get") => (Optional(&Node), &[Text], |v, a| {
            Data::optional(a[0].node(v).get(a[1].as_str()).map(Data::Node))
        }),
        (Some(Node), "as_str") => (Optional(&Text), &[], |v, a| {
            Data::optional(a[0].node(v).as_str().map(Data::text))
        }),
        (Some(Node), "as_bool") => (Optional(&Bool), &[], |v, a| {
            Data::optional(a[0].node(v).as_bool().map(Data::Bool))
        }),
        (Some(Node), "as_array") => (Optional(&List(&Node)), &[], |v, a| {
            Data::optional(
                a[0].node(v)
                    .as_array()
                    .map(|items| Data::list(items.iter().map(Data::Node))),
            )
        }),
        _ => return None,
    })
}

fn len(data: &Data<'_>) -> usize {
    match data {
        Data::Text(s) => s.len(),
        Data::List(list) => list.len(),
        _ => unreachable!("checked length"),
    }
}
