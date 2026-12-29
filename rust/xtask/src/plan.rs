use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Lint,
    Test,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    All,
    Core,
    Generator,
    Templates,
    Python,
    Database(Option<&'static str>),
    TypeScript,
    Rust,
    Examples(&'static str),
}

impl Target {
    pub fn parse(name: &str) -> Result<Self, String> {
        Ok(match name.to_ascii_lowercase().as_str() {
            "all" => Self::All,
            "core" => Self::Core,
            "generator" | "plugin" => Self::Generator,
            "templates" => Self::Templates,
            "python" => Self::Python,
            "python/db" => Self::Database(None),
            "python/db/sqlite" => Self::Database(Some("sqlite")),
            "python/db/postgres" => Self::Database(Some("postgres")),
            "typescript" => Self::TypeScript,
            "rust" => Self::Rust,
            "examples" => Self::Examples("all"),
            "examples/python" => Self::Examples("python"),
            "examples/typescript" => Self::Examples("typescript"),
            _ => return Err(format!("unknown target: {name}")),
        })
    }
}

pub fn actions(spec: &str) -> Result<Vec<Action>, String> {
    let mut actions = Vec::new();
    for part in spec.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let action = match part.to_ascii_lowercase().as_str() {
            "lint" | "build" => Action::Lint,
            "test" => Action::Test,
            _ => return Err(format!("unknown action: {part}")),
        };
        if !actions.contains(&action) {
            actions.push(action);
        }
    }
    if actions.is_empty() {
        return Err("expected lint, test or lint,test".into());
    }
    Ok(actions)
}

#[derive(Debug, PartialEq, Eq)]
pub enum Task {
    Docs,
    Generator(Action),
    BuildCli,
    Project,
    Compare(String),
    Fresh(&'static [&'static str]),
    Tracked(Action, &'static str, Option<&'static str>),
    BuildExample(&'static str),
    Example(Action, &'static str),
}

#[derive(Default)]
pub struct Plan {
    pub tasks: Vec<Task>,
}

impl Plan {
    fn once(&mut self, task: Task) {
        if !self.tasks.contains(&task) {
            self.tasks.push(task);
        }
    }

    pub fn golden(&mut self, pattern: &str) {
        self.once(Task::BuildCli);
        self.once(Task::Project);
        self.tasks.push(Task::Compare(pattern.to_owned()));
    }

    pub fn examples(&mut self, project: &'static str, action: Action, lint_only: bool) {
        self.once(Task::BuildCli);
        self.once(Task::BuildExample(project));
        if project == "python" && action == Action::Test {
            self.once(Task::BuildExample("openapi-reference-python"));
        }
        if matches!(project, "all" | "python") {
            self.tasks.push(Task::Example(action, "python"));
        }
        // The TypeScript test runner calls its linter first.
        if matches!(project, "all" | "typescript") && (lint_only || action == Action::Test) {
            self.tasks.push(Task::Example(action, "typescript"));
        }
    }

    pub fn validation(target: Target, actions: &[Action]) -> Self {
        use Target::*;
        let mut plan = Self::default();
        let lint_only = !actions.contains(&Action::Test);
        for &action in actions {
            if matches!(target, All | Core | Generator) {
                plan.tasks.push(Task::Generator(action));
            }
            let (pattern, languages): (_, &'static [&str]) = match target {
                All | Core | Templates => (
                    "*",
                    &["java", "python", "typescript", "rust", "python-otel"],
                ),
                Python => ("python/*", &["python", "python-otel"]),
                TypeScript => ("typescript/*", &["typescript"]),
                Rust => ("rust/*", &["rust"]),
                Database(dialect) => {
                    // Dialect filters exercise tracked files after comparing every SQL case.
                    if action == Action::Test {
                        plan.golden("python/sql-*");
                    }
                    plan.tasks.push(Task::Tracked(action, "python/db", dialect));
                    continue;
                }
                Examples(project) => {
                    plan.examples(project, action, lint_only);
                    continue;
                }
                Generator => continue,
            };
            if action == Action::Test {
                plan.golden(pattern);
                plan.tasks.push(Task::Fresh(languages));
            } else if lint_only {
                // The fresh harness already runs lint before testing each generated tree.
                for &language in languages {
                    if !matches!(language, "java" | "python-otel") {
                        plan.tasks.push(Task::Tracked(action, language, None));
                    }
                }
            }
            if target == All {
                plan.examples("all", action, lint_only);
            }
        }
        plan
    }

    pub fn tools(&self) -> BTreeSet<&'static str> {
        use Task::*;
        let mut tools = BTreeSet::from(["cargo", "rustc"]);
        for task in &self.tasks {
            match task {
                Docs => tools.extend(["java", "smithy", "uv", "python3", "git", "bash"]),
                Generator(Action::Lint) => tools.extend(["rustfmt", "cargo-clippy"]),
                Generator(Action::Test) | BuildCli => (),
                Project => {
                    tools.extend(["bash", "git", "python3", "java", "javac", "coursier", "jq"])
                }
                Compare(pattern) => {
                    tools.extend(["diff", "sha256sum", "find", "sort"]);
                    if pattern == "*" || pattern.starts_with("python/") {
                        tools.insert("uv");
                    }
                    if pattern == "*" || pattern.starts_with("rust/") {
                        tools.insert("rustfmt");
                    }
                }
                Fresh(languages) => {
                    tools.extend(["tar", "realpath"]);
                    for lang in *languages {
                        language_tools(&mut tools, lang, true);
                    }
                }
                Tracked(action, lang, dialect) => {
                    language_tools(
                        &mut tools,
                        lang,
                        *action == Action::Test && *dialect != Some("sqlite"),
                    );
                }
                BuildExample(project) => {
                    tools.extend(["bash", "git", "python3", "java", "smithy"]);
                    if matches!(*project, "all" | "openapi-reference-python") {
                        tools.insert("curl");
                    }
                }
                Example(action, lang) => language_tools(&mut tools, lang, *action == Action::Test),
            }
        }
        tools
    }
}

fn language_tools(tools: &mut BTreeSet<&'static str>, lang: &str, test: bool) {
    tools.extend(["bash", "git"]);
    match lang {
        "python" | "python/db" | "python-otel" => {
            tools.insert("uv");
            if test {
                tools.insert("docker");
            }
        }
        "typescript" => tools.extend(["node", "npm"]),
        "java" => {
            tools.insert("javac");
        }
        "rust" => tools.extend([
            "client/rustc",
            "client/rustfmt",
            "client/cargo-clippy",
            "client/cargo",
        ]),
        _ => unreachable!("unknown harness {lang}"),
    };
}
