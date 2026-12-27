//! Forma compiler and dependency index.
mod analyze;
mod compatibility;
pub use compatibility::{Comparison, compare};
mod deployment;
pub use deployment::{Boundary, Placement};
mod diff;
mod example;
mod parser;
mod project;
mod transport;
pub mod workspace;
pub use project::{Project, load_project};
pub use transport::*;
mod render;
mod sequence_text;
pub use diff::diff;
pub use parser::compile;
pub use sequence_text::{Language, SequenceDictionary, SequenceRenderOptions};
mod trace;
pub use trace::{DiagramOptions, Entry, GroupBy};
pub type SequenceOptions = DiagramOptions;
use serde::Serialize;
use std::collections::{BTreeMap as Map, BTreeSet as Set};
use std::fmt::{self, Display};

#[derive(Clone, Debug, Serialize, PartialEq, Eq, PartialOrd, Ord)]
pub struct Pos {
    pub file: String,
    pub line: usize,
    pub column: usize,
}
impl Display for Pos {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}:{}:{}", self.file, self.line, self.column)
    }
}
#[derive(Clone, Debug, Serialize)]
pub struct Diagnostic {
    pub code: &'static str,
    pub severity: &'static str,
    pub message: String,
    #[serde(flatten)]
    pub pos: Pos,
    pub related: Vec<Pos>,
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Token {
    pub pos: Pos,
    pub text: String,
}
impl Display for Token {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.text)
    }
}
impl Token {
    fn s(&self) -> &str {
        &self.text
    }
    fn decoded(&self) -> String {
        serde_json::from_str(self.s()).unwrap_or_else(|_| self.text.clone())
    }
    fn canonical(&self) -> String {
        let s = self.s();
        if s.starts_with('"') {
            return serde_json::to_string(&self.decoded()).unwrap();
        }
        if matches!(s, "true" | "false") {
            return s.into();
        }
        let unsigned = s.trim_start_matches('-');
        let (int, frac) = unsigned.split_once('.').unwrap_or((unsigned, ""));
        let mut v = int.trim_start_matches('0').to_owned();
        if v.is_empty() {
            v.push('0')
        }
        let frac = frac.trim_end_matches('0');
        if !frac.is_empty() {
            v.push('.');
            v.push_str(frac)
        }
        if v != "0" && s.starts_with('-') {
            v.insert(0, '-')
        }
        v
    }
}
// Semantic comparison ignores positions and JSON escape spelling.
impl Serialize for Token {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        if self.s().starts_with('"') {
            s.serialize_str(&self.canonical())
        } else {
            s.serialize_str(self.s())
        }
    }
}
#[derive(Clone, Debug, Serialize)]
pub struct Field {
    pub name: Token,
    pub ty: Token,
    pub depth: usize,
    pub title: Option<Token>,
    pub optional: bool,
    pub json: Option<Token>,
    pub sources: Vec<Token>,
    pub default: Option<Token>,
    pub pk: bool,
    pub storage: Option<Token>,
    pub width: Option<Token>,
}
#[derive(Clone, Debug, Serialize)]
pub struct Ref {
    pub root: Token,
    pub path: Vec<Token>,
}
impl Display for Ref {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, ":{}", self.root)?;
        for t in &self.path {
            write!(f, ".{t}")?
        }
        Ok(())
    }
}
#[derive(Clone, Debug, Serialize)]
pub struct Access {
    pub table: Token,
    pub column: Token,
    pub key: Token,
    pub by: Ref,
}
#[derive(Clone, Debug, Serialize)]
pub struct Assignment {
    pub name: Token,
    pub value: Expr,
    pub condition: Option<Expr>,
}
#[derive(Clone, Debug, Serialize)]
pub enum Expr {
    Variant(Token),
    Literal(Token),
    Array(Vec<Expr>),
    Object(Option<Token>, Vec<Assignment>),
    Function(Token, Vec<Expr>, Vec<Token>),
    Value(Ref, Option<Token>, Option<Ref>),
    Filter(Ref, Token, Token, Vec<Token>, Option<Ref>),
    Call(Token, Vec<Ref>, Vec<Token>),
    Select(Access),
}
#[derive(Clone, Debug, Serialize)]
pub struct Node {
    pub name: Token,
    pub kind: Kind,
}
#[derive(Clone, Debug, Serialize)]
pub struct Signature {
    pub input: Vec<Field>,
    pub output: Vec<Field>,
}
/// A schema declares the result, while an autonomous HTTP contract computes it.
pub struct SignatureView<'a> {
    pub input: &'a [Field],
    pub output: ResultSpec<'a>,
}
pub enum ResultSpec<'a> {
    Fields(&'a [Field]),
    Computed(Option<&'a Expr>),
}
impl Signature {
    pub fn view(&self) -> SignatureView<'_> {
        SignatureView {
            input: &self.input,
            output: ResultSpec::Fields(&self.output),
        }
    }
}
impl Node {
    pub fn signature(&self) -> Option<SignatureView<'_>> {
        match &self.kind {
            Endpoint(_, _, input, output) => Some(SignatureView {
                input,
                output: ResultSpec::Fields(output),
            }),
            Contract(_, _, input, steps) => {
                let Response(_, body, _) = &steps.last()?.kind else {
                    return None;
                };
                Some(SignatureView {
                    input,
                    output: ResultSpec::Computed(body.as_deref()),
                })
            }
            _ => None,
        }
    }
}
#[derive(Clone, Debug, Serialize)]
pub struct Operation {
    pub name: Token,
    pub signature: Option<Signature>,
}
#[derive(Clone, Debug, Serialize)]
pub struct Target {
    pub module: Token,
    pub operation: Token,
}
impl Display for Target {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}.{}", self.module, self.operation)
    }
}
#[derive(Clone, Debug, Serialize)]
pub enum ScenarioStep {
    Draft(Target),
    Invoke(Token, Target, Vec<Expr>),
    Let(Token, Box<Expr>),
    Match(Ref, Vec<(Token, Vec<ScenarioStep>)>),
}
#[derive(Debug)]
pub struct CallSite {
    /// None for a draft call, Some(0) for a checked call with no arguments.
    pub argument_count: Option<usize>,
    pub caller: Token,
    pub callee: Token,
    pub scenario: Token,
    pub at: Token,
    pub operation: Token,
}
#[derive(Clone, Debug, Serialize)]
pub enum Kind {
    Transport(Target, Box<WireSpec>),
    Implement(Target, Vec<Node>),
    Invoke(Target, Vec<Expr>),
    Return(Box<Expr>),
    Match(Ref, Vec<(Token, Vec<Node>)>),
    Service {
        owners: Vec<Token>,
        modules: Vec<Token>,
    },
    Enum(Vec<Token>),
    Module(Vec<Operation>),
    Scenario(Option<Target>, Vec<ScenarioStep>),
    Alias(Token, usize, Option<Token>),
    Entity(Vec<Field>),
    Input(Vec<Field>),
    Table(Vec<Field>),
    Resource(Token, Vec<Node>),
    Endpoint(Token, Token, Vec<Field>, Vec<Field>),
    Contract(Token, Token, Vec<Field>, Vec<Node>),
    Let(Box<Expr>),
    Update(Box<Access>, Ref),
    Loop(Ref, Vec<Node>),
    Remove(Ref, Ref),
    Branch(Option<Ref>, Vec<Node>),
    Response(Token, Option<Box<Expr>>, Option<Box<Expr>>),
    Add(Ref, Box<Expr>),
    Json(Box<Expr>),
    When(Box<Expr>, Vec<Node>),
}
use Kind::*;
#[derive(Default, Debug)]
pub struct Index {
    pub transports: Map<String, Binding>,
    pub implementations: Map<String, Token>,
    pub placements: Map<String, Placement>,
    pub operation_modules: Map<Token, String>,
    pub calls: Vec<CallSite>,
    pub origins: Map<Token, Token>,
    pub imports: Map<Token, Token>,
    pub assignments: Map<Token, String>,
    pub symbols: Map<Token, String>,
    pub uses: Map<Token, Token>,
    pub type_uses: Set<Token>,
    references: Map<Token, Set<Token>>,
    pub consumers: Map<Token, Set<Token>>,
    pub conditions: Map<Token, Vec<Ref>>,
}
impl Index {
    pub fn project_refs(&self, name: &str) -> Vec<(&'static str, &Pos)> {
        let mut refs = vec![];
        let calls: Map<_, _> = self.calls.iter().map(|c| (&c.operation, &c.at)).collect();
        for (at, target) in self.imports.iter().chain(&self.uses) {
            if self.symbols.get(target).is_none_or(|s| s != name) {
                continue;
            }
            let entry = if self.imports.contains_key(at) {
                ("Импорт", &at.pos)
            } else if self.type_uses.contains(at) {
                ("Использование типа", &at.pos)
            } else if self.transports.get(name).is_some_and(|b| b.at == *at) {
                ("Транспорт", &at.pos)
            } else if self.implementations.get(name) == Some(at) {
                ("Реализация", &at.pos)
            } else if self.placements.get(name).is_some_and(|p| p.at == *at) {
                ("Размещение", &at.pos)
            } else if let Some(site) = calls.get(at) {
                ("Вызов", &site.pos)
            } else if self.origins.values().any(|t| t == target) {
                ("Источник сценария", &at.pos)
            } else {
                ("Использование", &at.pos)
            };
            refs.push(entry);
        }
        refs.sort();
        refs
    }
    fn connect(&mut self, target: &Token, owner: &Token) {
        if target != owner {
            self.consumers
                .entry(target.clone())
                .or_default()
                .insert(owner.clone());
        }
    }
    fn bind(&mut self, at: &Token, target: &Token, owner: &Token) {
        self.uses.insert(at.clone(), target.clone());
        self.references
            .entry(target.clone())
            .or_default()
            .insert(owner.clone());
        self.connect(target, owner)
    }
    pub fn refs(&self, name: &str) -> Vec<&Pos> {
        let mut refs: Vec<_> = self
            .uses
            .iter()
            .chain(&self.imports)
            .filter(|(_, t)| self.symbols.get(t).is_some_and(|s| s == name))
            .map(|(t, _)| &t.pos)
            .collect();
        refs.sort();
        refs
    }
    pub fn affected(&self, start: &Set<Token>) -> Set<Token> {
        Self::reachable(&self.consumers, start)
    }
    fn reachable(edges: &Map<Token, Set<Token>>, start: &Set<Token>) -> Set<Token> {
        let mut queue: Vec<_> = start.iter().collect();
        let mut seen = start.clone();
        while let Some(t) = queue.pop() {
            for n in edges.get(t).into_iter().flatten() {
                if seen.insert(n.clone()) {
                    queue.push(n)
                }
            }
        }
        seen.retain(|t| !start.contains(t));
        seen
    }
}
#[derive(Debug)]
pub struct Block {
    pub start: usize,
    pub end: usize,
    pub nodes: Vec<Node>,
}
#[derive(Default, Debug)]
pub struct Document {
    pub(crate) annotations: sequence_text::Annotations,
    pub packages: Map<String, String>,
    pub(crate) imports: Vec<project::Import>,
    pub file: String,
    pub source: String,
    pub blocks: Vec<Block>,
    pub diagnostics: Vec<Diagnostic>,
    pub index: Index,
    pub examples: Map<Token, String>,
    pub wire_names: Map<Token, String>,
    pub limits: Map<String, i32>,
    pub types: Map<Token, Type>,
}
impl Document {
    pub fn valid(&self) -> bool {
        self.diagnostics.iter().all(|d| d.severity != "error")
    }
    pub fn nodes(&self) -> impl Iterator<Item = &Node> {
        self.blocks.iter().flat_map(|b| &b.nodes)
    }
    fn report(
        &mut self,
        code: &'static str,
        t: &Token,
        message: impl Into<String>,
        related: Option<&Token>,
    ) {
        self.diagnostics.push(Diagnostic {
            code,
            severity: if code.starts_with('E') {
                "error"
            } else {
                "warning"
            },
            message: message.into(),
            pos: t.pos.clone(),
            related: related.iter().map(|t| t.pos.clone()).collect(),
        })
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Type {
    pub base: String,
    pub depth: usize,
}
impl Display for Type {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(
            f,
            "{}{}{}",
            "list[".repeat(self.depth),
            self.base,
            "]".repeat(self.depth)
        )
    }
}

fn arity(name: &str) -> Option<usize> {
    Some(match name {
        "missing" | "is_null" | "present" | "empty" | "one" | "first" | "last" | "date"
        | "datetime" | "has_zone" | "calendar_date" | "attempt" | "not" | "distinct" => 1,
        "eq" | "lt" | "and" | "or" | "contains" | "all_in" | "coalesce" | "concat" | "group_by"
        | "truncate" | "money" | "with_zone" => 2,
        "choose" | "sort_by" => 3,
        _ => return None,
    })
}
fn builtin(name: &str) -> bool {
    arity(name).is_some()
}
