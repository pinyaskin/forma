use super::*;
use crate::trace::{Expansion, ResourceAction, Step, Walker};
use std::fmt::Write;

struct Graph<'a> {
    index: &'a Index,
    group: GroupBy,
    nodes: Set<&'a str>,
    show_operations: bool,
    edges: Map<(&'a str, &'a str), Set<String>>,
}

impl<'a> Graph<'a> {
    fn node(&mut self, op: &Token) -> &'a str {
        let name = self.index.participant(op, self.group).1;
        self.nodes.insert(name);
        name
    }

    fn edge(&mut self, from: &'a str, to: &'a str, label: impl FnOnce() -> String) {
        let labels = self.edges.entry((from, to)).or_default();
        if self.show_operations {
            labels.insert(label());
        }
    }

    fn collect(&mut self, from: &'a str, steps: &[Step<'a>]) {
        for step in steps {
            match step {
                Step::Call(site, _, _, nested) => {
                    let to = self.node(&site.callee);
                    if from != to || self.group == GroupBy::Operation {
                        let name = match self.group {
                            GroupBy::Service | GroupBy::Resource => {
                                &self.index.symbols[&site.callee]
                            }
                            _ => site.callee.s(),
                        };
                        self.edge(from, to, || name.to_owned());
                    }
                    // Even a folded call can lead to another group.
                    if let Expansion::Body(body) = nested {
                        self.collect(to, body);
                    }
                }
                Step::Resource(resource, member, action, _) => {
                    if self.group != GroupBy::Resource {
                        continue;
                    }
                    self.nodes.insert(resource.s());
                    self.edge(from, resource.s(), || match action {
                        ResourceAction::Call => member.to_string(),
                        ResourceAction::Select => format!("select {member}"),
                        ResourceAction::Update => format!("update {member}"),
                    });
                }
                Step::Block(_, body) => self.collect(from, body),
                Step::Match(_, arms) => {
                    for (_, body) in arms {
                        self.collect(from, body);
                    }
                }
                Step::Local(_) | Step::Binding(..) => (),
            }
        }
    }

    fn render(self, title: &str, root: Option<&str>) -> String {
        let mut out = format!("# Связи {title}\n\n```mermaid\nflowchart LR\n");
        let mut ids = Map::new();
        for (i, name) in self.nodes.into_iter().enumerate() {
            ids.insert(name, i);
            writeln!(out, "    n{i}[\"{name}\"]").unwrap();
        }
        for ((from, to), operations) in self.edges {
            let label = if operations.is_empty() {
                String::new()
            } else {
                format!(
                    "|\"{}\"|",
                    operations.into_iter().collect::<Vec<_>>().join("<br/>")
                )
            };
            writeln!(out, "    n{} -->{label} n{}", ids[from], ids[to]).unwrap();
        }
        if let Some(root) = root {
            writeln!(out, "    style n{} stroke-width:3px", ids[root]).unwrap();
        }
        out.push_str("```\n");
        out
    }
}

impl Document {
    /// Studio's static operation graph. Follow outgoing calls only, using
    /// explicitly attached scenarios where an implementation is missing.
    pub fn render_context_flowchart(&self, entry: Entry) -> Result<String, String> {
        let trace = self.interactions(entry, DiagramOptions::default())?;
        let mut graph = Graph {
            index: &self.index,
            group: GroupBy::Operation,
            nodes: Set::new(),
            show_operations: false,
            edges: Map::new(),
        };
        let root = graph.node(trace.origin);
        let mut implemented = Set::new();
        for node in self.nodes() {
            if let Implement(target, _) = &node.kind {
                implemented.insert(&self.index.uses[&target.operation]);
            }
        }
        let mut outgoing = Map::<_, Vec<_>>::new();
        for site in &self.index.calls {
            outgoing.entry(&site.caller).or_default().push(site);
        }

        // Visit each operation once, even for recursion and shared subgraphs.
        let mut pending = vec![trace.origin];
        let mut visited = Set::new();
        while let Some(op) = pending.pop() {
            if !visited.insert(op) {
                continue;
            }
            let from = graph.node(op);
            for site in outgoing.get(op).into_iter().flatten() {
                let scenario = self.index.origins.contains_key(&site.scenario);
                if op == trace.origin && matches!(entry, Entry::Scenario(_)) {
                    if site.scenario.s() != trace.name {
                        continue;
                    }
                } else if scenario && implemented.contains(op) {
                    continue;
                }
                let to = graph.node(&site.callee);
                let labels = graph.edges.entry((from, to)).or_default();
                if scenario && op != trace.origin {
                    labels.insert(format!("сценарий {}", site.scenario));
                }
                pending.push(&site.callee);
            }
        }
        Ok(graph.render(&code(trace.name), Some(root)))
    }

    /// With no entry point, visit each declared body once, without expanding callees.
    pub fn render_flowchart(
        &self,
        entry: Option<Entry>,
        options: DiagramOptions,
    ) -> Result<String, String> {
        self.render_flowchart_with_operations(entry, options, false)
    }

    /// Optionally label each directed edge with its distinct target operations.
    pub fn render_flowchart_with_operations(
        &self,
        entry: Option<Entry>,
        options: DiagramOptions,
        show_operations: bool,
    ) -> Result<String, String> {
        if !self.valid() {
            return Err("Ошибки анализа".into());
        }
        if !matches!(entry, Some(Entry::Implementation(_)))
            && (options.trace || options.depth.is_some())
        {
            return Err("Для --trace и --depth укажите --implement".into());
        }
        let mut graph = Graph {
            index: &self.index,
            group: options.group_by,
            nodes: Set::new(),
            show_operations,
            edges: Map::new(),
        };
        if let Some(entry) = entry {
            let trace = self.interactions(entry, options)?;
            let from = graph.node(trace.origin);
            graph.collect(from, &trace.steps);
            return Ok(graph.render(&code(trace.name), Some(from)));
        }
        let mut walker = Walker::new(self, options);
        for op in self.index.operation_modules.keys() {
            graph.node(op);
        }
        for node in self.nodes() {
            match &node.kind {
                Implement(t, body) => {
                    let origin = &self.index.uses[&t.operation];
                    let from = graph.node(origin);
                    graph.collect(from, &walker.implementation(origin, body)?);
                }
                Scenario(_, body) => {
                    let from = graph.node(self.index.origins.get(&node.name).unwrap_or(&node.name));
                    graph.collect(from, &walker.scenario(body)?);
                }
                _ => (),
            }
        }
        Ok(graph.render("системы", None))
    }
}
