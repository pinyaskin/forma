use super::*;
use crate::trace::{Expansion, Step};
use std::fmt::Write;
struct Sequence<'a> {
    index: &'a Index,
    participants: Map<&'a Token, usize>,
    groups: Map<String, usize>,
    path: Vec<&'a Token>,
    group_by: GroupBy,
    scenario: bool,
    declarations: String,
    messages: String,
    rows: String,
}
impl Document {
    /// Accept a fully qualified name or a unique unqualified scenario name.
    pub fn render_sequence(&self, name: &str) -> Result<String, String> {
        self.render_grouped_sequence(name, GroupBy::Operation)
    }

    pub fn render_grouped_sequence(&self, name: &str, group_by: GroupBy) -> Result<String, String> {
        let trace = self.interactions(
            Entry::Scenario(name),
            DiagramOptions {
                group_by,
                ..Default::default()
            },
        )?;
        let origin = trace.origin;
        let index = &self.index;
        let mut diagram = Sequence::new(index, origin, group_by, true);
        diagram.steps(&trace.steps, 1, false)?;
        let source = if !index.operation_modules.contains_key(origin) {
            "Внешний участник".into()
        } else {
            let executor = index
                .executor(origin)
                .map_or_else(|| "исполнитель не назначен".into(), |p| code(p.to_string()));
            format!("Источник — {} · {executor}", code(&index.symbols[origin]))
        };
        Ok(diagram.finish("Сценарий", trace.name, &source, "сценарии"))
    }

    /// Render one implement body by Module.operation or its qualified name.
    pub fn render_implementation_sequence(&self, name: &str) -> Result<String, String> {
        self.render_implementation_sequence_with_depth(name, 0)
    }

    /// Depth counts additional call edges from the selected implementation.
    pub fn render_implementation_sequence_with_depth(
        &self,
        name: &str,
        depth: usize,
    ) -> Result<String, String> {
        self.render_implementation_sequence_with_options(
            name,
            SequenceOptions {
                depth: Some(depth),
                ..Default::default()
            },
        )
    }

    pub fn render_implementation_sequence_with_options(
        &self,
        name: &str,
        options: SequenceOptions,
    ) -> Result<String, String> {
        let trace = self.interactions(Entry::Implementation(name), options)?;
        let origin = trace.origin;
        let mut diagram = Sequence::new(&self.index, origin, options.group_by, false);
        diagram
            .declarations
            .insert_str(0, "    actor caller as Инициатор\n");
        writeln!(diagram.messages, "    caller->>p0: {}", origin).unwrap();
        diagram.steps(&trace.steps, 1, false)?;
        let executor = self
            .index
            .executor(origin)
            .map_or_else(|| "не назначен".into(), |p| code(p.to_string()));
        Ok(diagram.finish(
            if options.trace {
                "Статическая трассировка"
            } else {
                "Реализация"
            },
            trace.name,
            &format!("Исполнитель — {executor}"),
            "реализации",
        ))
    }
}

fn label(value: impl Display) -> String {
    value
        .to_string()
        .replace(';', "#59;")
        .replace('<', "#60;")
        .replace('>', "#62;")
        .replace('`', "#96;")
        .replace(['\r', '\n'], " ")
}

impl<'a> Sequence<'a> {
    fn new(index: &'a Index, origin: &'a Token, group_by: GroupBy, scenario: bool) -> Self {
        let mut diagram = Self {
            index,
            group_by,
            scenario,
            participants: Map::new(),
            groups: Map::new(),
            path: vec![origin],
            declarations: String::new(),
            messages: String::new(),
            rows: String::new(),
        };
        diagram.participant(origin);
        diagram
    }
    fn participant(&mut self, op: &'a Token) -> usize {
        if let Some(id) = self.participants.get(op) {
            return *id;
        }

        let (kind, group) = self.index.participant(op, self.group_by);
        let id = self.group(kind, group);
        self.participants.insert(op, id);
        id
    }

    fn group(&mut self, kind: &str, name: &str) -> usize {
        let key = format!("{kind}:{name}");
        if let Some(id) = self.groups.get(&key) {
            return *id;
        }
        let id = self.groups.len();
        self.groups.insert(key, id);
        writeln!(self.declarations, "    {kind} p{id} as {name}").unwrap();
        id
    }

    fn current(&self) -> usize {
        self.participants[self.path.last().unwrap()]
    }
    fn call(
        &mut self,
        indent: &str,
        call: &'a CallSite,
        target: &Target,
        binding: Option<(&Token, &[Expr])>,
    ) {
        let (label, statement) = if let Some((name, args)) = binding {
            let params = args
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(", ");
            if self.scenario {
                (
                    format!("{} → {name}", target.operation),
                    format!("{name} = {target}({params})"),
                )
            } else {
                (
                    format!("{}({}) → {name}", target.operation, label(&params)),
                    format!("let {name} = {target}({params})"),
                )
            }
        } else {
            (
                format!("call {}", target.operation),
                format!("call {target}"),
            )
        };
        let from = self.current();
        let id = self.participant(&call.callee);
        let op = &self.index.symbols[&call.callee];
        let label = match self.group_by {
            GroupBy::Operation => label,
            GroupBy::Module => target.operation.to_string(),
            GroupBy::Service | GroupBy::Resource => op.clone(),
        };
        let transport = self.index.transports.get(op);
        let protocol = transport.map_or("транспорт не задан", |b| {
            b.protocol.as_str()
        });
        let arrow = if protocol == "Kafka" { "-)" } else { "->>" };
        if from != id || self.group_by != GroupBy::Resource {
            let suffix = if transport.is_some() || self.group_by == GroupBy::Operation {
                format!(" · {protocol}")
            } else {
                String::new()
            };
            writeln!(
                self.messages,
                "{indent}p{from}{arrow}p{id}: {label}{suffix}"
            )
            .unwrap();
        }
        let executor = self
            .index
            .executor(&call.callee)
            .map_or_else(|| "не назначен".into(), |p| code(p.to_string()));
        let detail = transport.map_or_else(|| "не задан".into(), |b| code(b.summary()));
        writeln!(
            self.rows,
            "| {} | {executor} | {detail} | {} |",
            code(statement),
            code(&call.at.pos)
        )
        .unwrap();
    }
    fn steps(&mut self, body: &[Step<'a>], level: usize, conditional: bool) -> Result<(), String> {
        let id = self.current();
        let indent = "    ".repeat(level);
        if body.is_empty() {
            writeln!(self.messages, "{indent}Note over p{id}: Нет шагов").unwrap();
        }
        for step in body {
            match step {
                Step::Call(site, t, binding, expansion) => {
                    self.call(&indent, site, t, *binding);
                    let op = &site.callee;
                    let child = self.participants[op];
                    match expansion {
                        Expansion::Leaf => (),
                        Expansion::Recursive => writeln!(
                            self.messages,
                            "{indent}Note over p{child}: Рекурсивный вызов"
                        )
                        .unwrap(),
                        Expansion::Body(steps) => {
                            let show = self.group_by != GroupBy::Resource || id != child;
                            self.path.push(op);
                            if show {
                                writeln!(self.messages, "{indent}activate p{child}").unwrap();
                            }
                            self.steps(steps, level, false)?;
                            if show {
                                writeln!(self.messages, "{indent}deactivate p{child}").unwrap();
                            }
                            self.path.pop();
                        }
                    }
                }
                Step::Binding(name, value) => {
                    writeln!(self.messages, "{indent}Note over p0: let {name}").unwrap();
                    writeln!(
                        self.rows,
                        "| {} | локально | — | {} |",
                        code(format!("let {name} = {value}")),
                        code(&name.pos)
                    )
                    .unwrap();
                }
                Step::Resource(resource, member, action) => {
                    if self.group_by != GroupBy::Resource {
                        continue;
                    }
                    let to = self.group("participant", resource.s());
                    writeln!(self.messages, "{indent}p{id}->>p{to}: {action}{member}").unwrap();
                }
                Step::Match(r, arms) => {
                    for (i, (v, branch)) in arms.iter().enumerate() {
                        let keyword = if i == 0 { "alt" } else { "else" };
                        writeln!(self.messages, "{indent}{keyword} {r} = {v}").unwrap();
                        self.steps(branch, level + 1, true)?;
                    }
                    writeln!(self.messages, "{indent}end").unwrap();
                }
                Step::Block(node, steps) => {
                    let name = &node.name;
                    let header = match &node.kind {
                        Loop(r, _) => format!("loop for each {name} in {r}"),
                        When(e, _) => format!("opt {}", label(e)),
                        Branch(Some(r), _) => format!("opt {r} is not empty"),
                        _ => unreachable!(),
                    };
                    let before = self.messages.len();
                    writeln!(self.messages, "{indent}{header}").unwrap();
                    let start = self.messages.len();

                    self.steps(steps, level + 1, true)?;
                    if self.messages.len() == start && self.group_by != GroupBy::Operation {
                        self.messages.truncate(before);
                    } else {
                        writeln!(self.messages, "{indent}end").unwrap();
                    }
                }
                Step::Local(node) => self.local(node, &indent, conditional)?,
            }
        }
        Ok(())
    }
    fn local(&mut self, node: &Node, indent: &str, conditional: bool) -> Result<(), String> {
        let id = self.current();
        let name = &node.name;
        let statement = match &node.kind {
            Return(e) => format!("return {e}"),
            Let(e) => format!("let {name} = {e}"),
            Add(r, e) => format!("add to {r} {e}"),
            Remove(ids, r) => format!("remove {ids} from {r}"),
            Update(a, v) => format!(
                "update {} set {} = {v} where {} = {}",
                a.table, a.column, a.key, a.by
            ),
            _ => return Err(format!("Неизвестный шаг реализации {name}")),
        };
        let text = label(&statement);
        let internal = self.group_by == GroupBy::Resource
            && matches!(self.path.as_slice(),[..,parent,_] if self.participants[parent]==id);
        if matches!(node.kind, Return(_)) && !internal {
            let caller = match self.path.as_slice() {
                [.., parent, _] => format!("p{}", self.participants[parent]),
                _ => "caller".into(),
            };
            if conditional {
                writeln!(
                    self.messages,
                    "{indent}break return\n{indent}    p{id}-->>{caller}: {text}\n{indent}end"
                )
                .unwrap();
            } else {
                writeln!(self.messages, "{indent}p{id}-->>{caller}: {text}").unwrap();
            }
        } else if self.group_by == GroupBy::Operation {
            writeln!(self.messages, "{indent}Note over p{id}: {text}").unwrap();
        }
        writeln!(
            self.rows,
            "| {} | локально | — | {} |",
            code(statement),
            code(&name.pos)
        )
        .unwrap();

        Ok(())
    }
    fn finish(self, title: &str, name: impl Display, source: &str, location: &str) -> String {
        let mut out = format!(
            "# {title} {}\n\n{source}\n\n```mermaid\nsequenceDiagram\n{}{}```\n",
            code(name),
            self.declarations,
            self.messages
        );
        if !self.rows.is_empty() {
            out.push_str(&format!("\n| Шаг | Исполнитель | Транспорт и гарантии | Место в {location} |\n|---|---|---|---|\n"));
            out.push_str(&self.rows);
        }
        out
    }
}
