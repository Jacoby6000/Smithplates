#[cfg(feature = "askama")]
use askama_parser::{Ast, Node, Syntax};

#[cfg(feature = "askama")]
fn check(file: &str, source: &str, nodes: &[Box<Node<'_>>]) {
    for node in nodes {
        match node.as_ref() {
            Node::Lit(_) | Node::Comment(_) | Node::Expr(..) => {}
            Node::Include(include) => {
                assert!(
                    include.path.ends_with(".txt") && !include.path.contains(['/', '\\']),
                    "{file}: use a .txt include in the same directory"
                );
            }
            Node::Loop(body) => {
                check(file, source, &body.body);
                check(file, source, &body.else_nodes);
            }
            Node::If(branches) => {
                for branch in &branches.branches {
                    if let Some(test) = &branch.cond
                        && test.contains_bool_lit_or_is_defined
                    {
                        let range = test.expr.span().byte_range().unwrap();
                        let condition = &source[range];
                        panic!(
                            "{file}: Askama can prune `{condition}` before type checking; use a typed field or predicate"
                        );
                    }
                    check(file, source, &branch.nodes);
                }
            }
            _ => panic!("{file}: unsupported tag in the checked template subset"),
        }
    }
}

fn main() {
    println!("cargo::rerun-if-changed=templates");
    #[cfg(feature = "askama")]
    for entry in std::fs::read_dir("templates").unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|ext| ext == "txt") {
            let source = std::fs::read_to_string(&path).unwrap();
            let ast = Ast::from_str(&source, Some(path.clone().into()), &Syntax::default())
                .unwrap_or_else(|err| panic!("{err}"));
            check(path.to_str().unwrap(), &source, ast.nodes());
        }
    }
}
