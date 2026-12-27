use super::*;
use crate::sequence_text::{Text, reference};
use crate::trace::{Expansion, ResourceAction, Step};
use std::fmt::Write;
struct Sequence<'a> {
    text: Text<'a>,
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
        self.render_sequence_with_options(
            Entry::Scenario(name),
            SequenceRenderOptions {
                diagram: DiagramOptions {
                    group_by,
                    ..Default::default()
                },
                ..Default::default()
            },
        )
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
        self.render_sequence_with_options(
            Entry::Implementation(name),
            SequenceRenderOptions {
                diagram: options,
                ..Default::default()
            },
        )
    }

    pub fn render_sequence_with_options(
        &self,
        entry: Entry<'_>,
        options: SequenceRenderOptions<'_>,
    ) -> Result<String, String> {
        if !self.annotations.errors.is_empty() {
            return Err(self.annotations.errors.join("\n"));
        }
        let trace = self.interactions(entry, options.diagram)?;
        let origin = trace.origin;
        let index = &self.index;
        let lang = options.language;
        let scenario = matches!(entry, Entry::Scenario(_));
        let mut diagram = Sequence::new(
            index,
            origin,
            options.diagram.group_by,
            scenario,
            Text::new(self, &options),
        );
        let executor = index.executor(origin).map(|p| code(p.to_string()));
        let (title, source) = if scenario {
            let source = if !index.operation_modules.contains_key(origin) {
                lang.pick("Внешний участник", "External participant").into()
            } else {
                format!(
                    "{} — {} · {}",
                    lang.pick("Источник", "Source"),
                    code(&index.symbols[origin]),
                    executor.unwrap_or_else(|| lang
                        .pick("исполнитель не назначен", "executor not assigned")
                        .into())
                )
            };
            (lang.pick("Сценарий", "Scenario"), source)
        } else {
            diagram.declarations.insert_str(
                0,
                &format!("    actor caller as {}\n", lang.pick("Инициатор", "Caller")),
            );
            let action = diagram.text.operation(origin, &index.symbols[origin]);
            writeln!(diagram.messages, "    caller->>p0: {}", label(action)).unwrap();
            let title = if options.diagram.trace {
                lang.pick("Статическая трассировка", "Static trace")
            } else {
                lang.pick("Реализация", "Implementation")
            };
            (
                title,
                format!(
                    "{} — {}",
                    lang.pick("Исполнитель", "Executor"),
                    executor.unwrap_or_else(|| lang.pick("не назначен", "not assigned").into())
                ),
            )
        };
        diagram.steps(&trace.steps, 1, false)?;
        Ok(diagram.finish(title, trace.name, &source))
    }
}

fn label(value: impl Display) -> String {
    let mut result = String::new();
    for c in value.to_string().chars() {
        match c {
            '\r' | '\n' => result.push(' '),
            '#' | ';' | '<' | '>' | '&' | '%' | '\x60' => write!(result, "#{};", c as u32).unwrap(),
            _ => result.push(c),
        }
    }
    result
}

impl<'a> Sequence<'a> {
    fn new(
        index: &'a Index,
        origin: &'a Token,
        group_by: GroupBy,
        scenario: bool,
        text: Text<'a>,
    ) -> Self {
        let mut diagram = Self {
            text,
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
    fn notes(&mut self, at: &Token, indent: &str) {
        let id = self.current();
        if let Some(a) = self.text.annotations.get(at, self.text.lang) {
            for note in &a.notes {
                writeln!(self.messages, "{indent}Note over p{id}: {}", label(note)).unwrap();
            }
        }
    }

    fn call(
        &mut self,
        indent: &str,
        call: &'a CallSite,
        target: &Target,
        binding: Option<(&Token, &[Expr])>,
    ) {
        let anchor = binding.map_or(&target.module, |(name, _)| name);
        let statement = if let Some((name, args)) = binding {
            let params = args
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(", ");
            let prefix = if self.scenario { "" } else { "let " };
            format!("{prefix}{name} = {target}({params})")
        } else {
            format!("call {target}")
        };
        let from = self.current();
        let id = self.participant(&call.callee);
        let op = &self.index.symbols[&call.callee];
        let transport = self.index.transports.get(op);
        if from != id || self.group_by != GroupBy::Resource {
            self.notes(anchor, indent);
            let action = self
                .text
                .label(anchor)
                .map(str::to_owned)
                .unwrap_or_else(|| self.text.operation(&call.callee, op));
            let arrow = if transport.is_some_and(|b| b.protocol == "Kafka") {
                "-)"
            } else {
                "->>"
            };
            let suffix = transport.map_or_else(String::new, |b| format!(" · {}", b.protocol));
            writeln!(
                self.messages,
                "{indent}p{from}{arrow}p{id}: {}{suffix}",
                label(action)
            )
            .unwrap();
        }
        let lang = self.text.lang;
        let executor = self.index.executor(&call.callee).map_or_else(
            || lang.pick("не назначен", "not assigned").into(),
            |p| code(p.to_string()),
        );
        let detail = transport.map_or_else(
            || lang.pick("не задан", "not specified").into(),
            |b| code(b.sequence_summary(lang)),
        );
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
        let lang = self.text.lang;
        let indent = "    ".repeat(level);
        if body.is_empty() {
            writeln!(
                self.messages,
                "{indent}Note over p{id}: {}",
                lang.pick("Нет шагов", "No steps")
            )
            .unwrap();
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
                            "{indent}Note over p{child}: {}",
                            lang.pick("Рекурсивный вызов", "Recursive call")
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
                    if self.group_by == GroupBy::Operation {
                        self.notes(name, &indent);
                        let action = self
                            .text
                            .label(name)
                            .map(str::to_owned)
                            .unwrap_or_else(|| self.text.binding(name, value));
                        writeln!(self.messages, "{indent}Note over p{id}: {}", label(action))
                            .unwrap();
                    }
                    self.row(format!("let {name} = {value}"), name);
                }
                Step::Resource(resource, member, action, anchor) => {
                    if self.group_by != GroupBy::Resource {
                        continue;
                    }
                    let to = self.group("participant", resource.s());
                    if let Some(at) = anchor {
                        self.notes(at, &indent)
                    }
                    let text = anchor
                        .and_then(|at| self.text.label(at))
                        .map(str::to_owned)
                        .unwrap_or_else(|| match *action {
                            ResourceAction::Select => self.text.one("select", "table", member.s()),
                            ResourceAction::Update => self.text.one("update", "table", member.s()),
                            ResourceAction::Call => self.text.one("call", "operation", member.s()),
                        });
                    writeln!(self.messages, "{indent}p{id}->>p{to}: {}", label(text)).unwrap();
                }
                Step::Match(r, arms) => {
                    self.notes(&r.root, &indent);
                    for (i, (v, branch)) in arms.iter().enumerate() {
                        let keyword = if i == 0 { "alt" } else { "else" };
                        let subject = self
                            .text
                            .label(&r.root)
                            .map(str::to_owned)
                            .unwrap_or_else(|| reference(r));
                        let condition =
                            self.text.label(v).map(str::to_owned).unwrap_or_else(|| {
                                self.text
                                    .format("variant", &[("value", &subject), ("variant", v.s())])
                            });
                        writeln!(self.messages, "{indent}{keyword} {}", label(condition)).unwrap();
                        self.notes(v, &format!("{indent}    "));
                        self.steps(branch, level + 1, true)?;
                    }
                    writeln!(self.messages, "{indent}end").unwrap();
                }
                Step::Block(node, steps) => {
                    let name = &node.name;
                    let keyword = if matches!(node.kind, Loop(..)) {
                        "loop"
                    } else {
                        "opt"
                    };
                    let action = self.text.label(name).map(str::to_owned).unwrap_or_else(|| {
                        match &node.kind {
                            Loop(r, _) => self
                                .text
                                .format("loop", &[("item", name.s()), ("list", &reference(r))]),
                            When(e, _) => self.text.condition(e),
                            Branch(Some(r), _) => self.text.one("nonempty", "value", &reference(r)),
                            _ => unreachable!(),
                        }
                    });
                    let before = self.messages.len();
                    self.notes(name, &indent);
                    writeln!(self.messages, "{indent}{keyword} {}", label(action)).unwrap();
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
        let action = self
            .text
            .label(name)
            .map(str::to_owned)
            .unwrap_or_else(|| match &node.kind {
                Return(_) => self.text.format("return", &[]),
                Let(e) => self.text.binding(name, e),
                Add(r, _) => self.text.one("add", "list", &reference(r)),
                Remove(_, r) => self.text.one("remove", "list", &reference(r)),
                Update(a, _) => self.text.one("update", "table", a.table.s()),
                _ => unreachable!(),
            });
        let text = label(action);
        let internal = self.group_by == GroupBy::Resource
            && matches!(self.path.as_slice(),[..,parent,_] if self.participants[parent]==id);
        if matches!(node.kind, Return(_)) && !internal {
            self.notes(name, indent);
            let caller = match self.path.as_slice() {
                [.., parent, _] => format!("p{}", self.participants[parent]),
                _ => "caller".into(),
            };
            if conditional {
                writeln!(
                    self.messages,
                    "{indent}break {}\n{indent}    p{id}-->>{caller}: {text}\n{indent}end",
                    self.text.lang.pick("Досрочный возврат", "Early return")
                )
                .unwrap();
            } else {
                writeln!(self.messages, "{indent}p{id}-->>{caller}: {text}").unwrap();
            }
        } else if self.group_by == GroupBy::Operation {
            self.notes(name, indent);
            writeln!(self.messages, "{indent}Note over p{id}: {text}").unwrap();
        }
        self.row(statement, name);
        Ok(())
    }
    fn row(&mut self, statement: String, name: &Token) {
        writeln!(
            self.rows,
            "| {} | {} | — | {} |",
            code(statement),
            self.text.lang.pick("локально", "local"),
            code(&name.pos)
        )
        .unwrap();
    }
    fn finish(self, title: &str, name: impl Display, source: &str) -> String {
        let mut out = format!(
            "# {title} {}\n\n{source}\n\n```mermaid\nsequenceDiagram\n{}{}```\n",
            code(name),
            self.declarations,
            self.messages
        );
        if !self.rows.is_empty() {
            let lang = self.text.lang;
            let location = if self.scenario {
                lang.pick("Место в сценарии", "Scenario location")
            } else {
                lang.pick("Место в реализации", "Implementation location")
            };
            let columns = lang.pick(
                "Шаг | Исполнитель | Транспорт и гарантии",
                "Step | Executor | Transport and guarantees",
            );
            out.push_str(&format!(
                "\n| {columns} | {location} |\n|---|---|---|---|\n"
            ));
            out.push_str(&self.rows);
        }
        out
    }
}
