//! Ordered, renderer-independent interactions. Keep call sites distinct until projection.
use super::*;
mod facts;
use facts::{Fact, Facts};

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum GroupBy {
    #[default]
    Operation,
    Module,
    Service,
    Resource,
}

#[derive(Clone, Copy, Default, Debug)]
pub struct DiagramOptions {
    pub group_by: GroupBy,
    pub trace: bool,
    /// Defaults to zero, or full expansion for a trace.
    pub depth: Option<usize>,
}

#[derive(Clone, Copy, Debug)]
pub enum Entry<'a> {
    Implementation(&'a str),
    Scenario(&'a str),
}

pub(crate) struct Trace<'a> {
    pub name: String,
    pub origin: &'a Token,
    pub steps: Vec<Step<'a>>,
}

pub(crate) enum Expansion<'a> {
    Leaf,
    Recursive,
    Body(Vec<Step<'a>>),
}
#[derive(Clone, Copy)]
pub(crate) enum ResourceAction {
    Call,
    Select,
    Update,
}

pub(crate) enum Step<'a> {
    Call(
        &'a CallSite,
        &'a Target,
        Option<(&'a Token, &'a [Expr])>,
        Expansion<'a>,
    ),
    Resource(&'a Token, &'a Token, ResourceAction, Option<&'a Token>),
    Local(&'a Node),
    Binding(&'a Token, &'a Expr),
    Match(&'a Ref, Vec<(&'a Token, Vec<Step<'a>>)>),
    Block(&'a Node, Vec<Step<'a>>),
}

impl Index {
    pub(crate) fn participant<'a>(&'a self, op: &Token, group: GroupBy) -> (&'static str, &'a str) {
        let name = &self.symbols[op];
        match self.operation_modules.get(op) {
            None => ("actor", name),
            Some(module) => (
                "participant",
                match group {
                    GroupBy::Operation => name,
                    GroupBy::Module => module,
                    GroupBy::Service | GroupBy::Resource => {
                        self.executor(op).map_or(module.as_str(), |p| p.service.s())
                    }
                },
            ),
        }
    }
}

pub(crate) struct Walker<'a> {
    index: &'a Index,
    calls: Map<&'a Token, &'a CallSite>,
    resources: Map<&'a Token, &'a Token>,
    inputs: Map<&'a Token, &'a [Field]>,
    bodies: Map<&'a Token, &'a [Node]>,
    path: Vec<&'a Token>,
    trace: bool,
    depth: usize,
}
impl<'a> Walker<'a> {
    pub fn new(doc: &'a Document, options: DiagramOptions) -> Self {
        let index = &doc.index;
        let mut walker = Self {
            index,
            trace: options.trace,
            depth: options
                .depth
                .unwrap_or(if options.trace { usize::MAX } else { 0 }),
            calls: index.calls.iter().map(|c| (&c.at, c)).collect(),
            resources: Map::new(),
            inputs: Map::new(),
            bodies: Map::new(),
            path: vec![],
        };
        for n in doc.nodes() {
            match &n.kind {
                Implement(t, body) => {
                    walker.bodies.insert(&index.uses[&t.operation], body);
                }
                Module(ops) if options.trace => {
                    for op in ops {
                        if let Some(sig) = &op.signature {
                            walker.inputs.insert(&op.name, &sig.input);
                        }
                    }
                }
                Resource(_, members) => {
                    for m in members {
                        walker.resources.insert(&m.name, &n.name);
                    }
                }
                _ => (),
            }
        }
        walker
    }
    fn site(&self, t: &Target) -> Result<&'a CallSite, String> {
        self.calls
            .get(&t.module)
            .copied()
            .ok_or_else(|| format!("Нет связи для вызова {t}"))
    }
    pub fn implementation(
        &mut self,
        origin: &'a Token,
        body: &'a [Node],
    ) -> Result<Vec<Step<'a>>, String> {
        self.path.push(origin);
        let mut out = vec![];
        self.block(body, false, Facts::default(), &mut None, &mut out)?;
        self.path.pop();
        Ok(out)
    }
    pub fn scenario(&self, body: &'a [ScenarioStep]) -> Result<Vec<Step<'a>>, String> {
        use ScenarioStep as S;
        let mut out = vec![];
        for step in body {
            match step {
                S::Match(r, arms) => {
                    let mut choices = vec![];
                    for (v, b) in arms {
                        choices.push((v, self.scenario(b)?));
                    }
                    out.push(Step::Match(r, choices));
                }
                S::Let(name, value) => {
                    let start = out.len();
                    self.resource_expr(value, &mut out, &Facts::default());
                    Self::mark_resource(&mut out[start..], name);
                    out.push(Step::Binding(name, value));
                }
                S::Draft(t) => out.push(Step::Call(self.site(t)?, t, None, Expansion::Leaf)),
                S::Invoke(n, t, args) => {
                    for e in args {
                        self.resource_expr(e, &mut out, &Facts::default());
                    }
                    out.push(Step::Call(
                        self.site(t)?,
                        t,
                        Some((n, args)),
                        Expansion::Leaf,
                    ));
                }
            }
        }
        Ok(out)
    }
    // When grouping hides the local statement, its first resource edge carries the description.
    fn mark_resource(steps: &mut [Step<'a>], name: &'a Token) {
        if let Some(Step::Resource(_, _, _, anchor)) = steps.first_mut() {
            *anchor = Some(name)
        }
    }

    fn resource(&self, member: &'a Token, out: &mut Vec<Step<'a>>, action: ResourceAction) {
        let Some(target) = self.index.uses.get(member) else {
            return;
        };
        let Some(&resource) = self.resources.get(target) else {
            return;
        };
        out.push(Step::Resource(resource, member, action, None));
    }

    fn resource_expr(&self, expr: &'a Expr, out: &mut Vec<Step<'a>>, facts: &Facts) {
        match expr {
            Expr::Call(t, ..) => self.resource(t, out, ResourceAction::Call),
            Expr::Select(a) => self.resource(&a.table, out, ResourceAction::Select),
            Expr::Array(args) | Expr::Function(_, args, _) => {
                for e in args {
                    self.resource_expr(e, out, facts);
                }
            }
            Expr::Object(_, fields) => {
                for field in fields {
                    if let Some(c) = &field.condition {
                        self.resource_expr(c, out, facts);
                        if self.trace && matches!(facts.eval(c), Fact::Bool(false)) {
                            continue;
                        }
                    }
                    self.resource_expr(&field.value, out, facts);
                }
            }
            _ => (),
        }
    }

    fn resource_steps(&self, kind: &'a Kind, out: &mut Vec<Step<'a>>, facts: &Facts) {
        match kind {
            Let(e) | Return(e) | When(e, _) | Add(_, e) => self.resource_expr(e, out, facts),
            Invoke(_, args) => {
                for e in args {
                    self.resource_expr(e, out, facts);
                }
            }
            Update(a, _) => self.resource(&a.table, out, ResourceAction::Update),
            _ => (),
        }
    }

    fn expand(
        &mut self,
        op: &'a Token,
        args: &[Expr],
        outer: &Facts,
    ) -> Result<(Expansion<'a>, Fact), String> {
        if self.path.len() > self.depth {
            return Ok((Expansion::Leaf, Fact::Unknown));
        }
        let Some(&steps) = self.bodies.get(op) else {
            return Ok((Expansion::Leaf, Fact::Unknown));
        };
        if self.path.contains(&op) {
            return Ok((Expansion::Recursive, Fact::Unknown));
        }
        let mut facts = Facts::default();
        if let Some(inputs) = self.inputs.get(op) {
            for (field, arg) in inputs.iter().zip(args) {
                facts.bind(&field.name, outer.eval(arg));
            }
        }

        self.path.push(op);
        let mut result = None;
        let mut body = vec![];
        self.block(steps, false, facts, &mut result, &mut body)?;
        self.path.pop();
        Ok((Expansion::Body(body), result.unwrap_or_default()))
    }
    // True only if every reachable path through this block returns.
    fn block(
        &mut self,
        body: &'a [Node],
        conditional: bool,
        mut facts: Facts,
        result: &mut Option<Fact>,
        out: &mut Vec<Step<'a>>,
    ) -> Result<bool, String> {
        for node in body {
            if !self.resources.is_empty() {
                let start = out.len();
                self.resource_steps(&node.kind, out, &facts);
                if matches!(node.kind, Let(_) | Update(..)) {
                    Self::mark_resource(&mut out[start..], &node.name);
                }
            }
            match &node.kind {
                Invoke(t, args) => {
                    let site = self.site(t)?;
                    let (nested, value) = self.expand(&site.callee, args, &facts)?;
                    if self.trace {
                        facts.bind(&node.name, value);
                    }
                    out.push(Step::Call(site, t, Some((&node.name, args)), nested));
                }
                Match(r, arms) => {
                    if let Fact::Variant(value) = facts.reference(r)
                        && let Some((_, steps)) = arms.iter().find(|(v, _)| v.s() == value)
                    {
                        if self.block(steps, conditional, facts.clone(), result, out)? {
                            return Ok(true);
                        }
                        continue;
                    }
                    let mut choices = vec![];
                    let mut all_return = true;
                    for (v, steps) in arms {
                        let mut branch = vec![];
                        all_return &=
                            self.block(steps, true, facts.clone(), result, &mut branch)?;
                        choices.push((v, branch));
                    }
                    out.push(Step::Match(r, choices));
                    if self.trace && all_return {
                        return Ok(true);
                    }
                }
                Loop(_, steps) | When(_, steps) | Branch(Some(_), steps) => {
                    if self.trace
                        && let When(e, _) = &node.kind
                        && let Fact::Bool(test) = facts.eval(e)
                    {
                        if test && self.block(steps, conditional, facts.clone(), result, out)? {
                            return Ok(true);
                        }
                        continue;
                    }
                    let mut inner = facts.clone();
                    if matches!(node.kind, Loop(..)) {
                        inner.bind(&node.name, Fact::Unknown);
                    }
                    let mut branch = vec![];
                    self.block(steps, true, inner, result, &mut branch)?;
                    out.push(Step::Block(node, branch));
                }
                _ => {
                    out.push(Step::Local(node));
                    if self.trace {
                        match &node.kind {
                            Let(e) => facts.bind(&node.name, facts.eval(e)),
                            Return(e) => {
                                *result = Some(if conditional || result.is_some() {
                                    Fact::Unknown
                                } else {
                                    facts.eval(e)
                                });
                                return Ok(true);
                            }
                            _ => (),
                        }
                    }
                }
            }
        }
        Ok(false)
    }
}
impl Document {
    pub(crate) fn interactions(
        &self,
        entry: Entry,
        options: DiagramOptions,
    ) -> Result<Trace<'_>, String> {
        if !self.valid() {
            return Err("Ошибки анализа".into());
        }
        let mut walker = Walker::new(self, options);
        match entry {
            Entry::Scenario(name) => {
                let mut matches: Vec<_> = self
                    .nodes()
                    .filter_map(|n| {
                        let Scenario(_, steps) = &n.kind else {
                            return None;
                        };
                        let full = n.name.s();
                        (full == name || full.rsplit('.').next() == Some(name))
                            .then_some((&n.name, steps))
                    })
                    .collect();
                matches.sort_by_key(|(t, _)| t.s());
                let (scenario, steps) = match matches.as_slice() {
                    [] => return Err(format!("Неизвестный сценарий {name}")),
                    [single] => *single,
                    _ => {
                        return Err(format!(
                            "Неоднозначный сценарий {name}. Укажите полное имя из списка {}",
                            matches
                                .iter()
                                .map(|(t, _)| t.s())
                                .collect::<Vec<_>>()
                                .join(", ")
                        ));
                    }
                };
                let index = &self.index;
                let origin = index.origins.get(scenario).unwrap_or(scenario);

                Ok(Trace {
                    name: scenario.to_string(),
                    origin,
                    steps: walker.scenario(steps)?,
                })
            }
            Entry::Implementation(name) => {
                let mut candidates: Vec<_> = self
                    .nodes()
                    .filter_map(|node| {
                        let Implement(target, body) = &node.kind else {
                            return None;
                        };
                        let full = target.to_string();
                        let short = target.module.s().rsplit('.').next().unwrap();
                        (full == name || format!("{short}.{}", target.operation) == name)
                            .then_some((full, target, body))
                    })
                    .collect();
                candidates.sort_by(|a, b| a.0.cmp(&b.0));
                let (full, target, body) = match candidates.as_slice() {
                    [] => return Err(format!("Неизвестная реализация {name}")),
                    [single] => single,
                    _ => {
                        return Err(format!(
                            "Неоднозначная реализация {name}. Укажите полное имя из списка {}",
                            candidates
                                .iter()
                                .map(|c| c.0.as_str())
                                .collect::<Vec<_>>()
                                .join(", ")
                        ));
                    }
                };
                let origin = &self.index.uses[&target.operation];

                Ok(Trace {
                    name: full.clone(),
                    origin,
                    steps: walker.implementation(origin, body)?,
                })
            }
        }
    }
}
