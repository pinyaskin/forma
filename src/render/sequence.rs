use super::*;
use std::fmt::Write;

/// Walk only the selected body. A graph traversal would lose branches,
/// merge repeated calls, and pull other scenarios into the sequence.
struct Sequence<'a> {
    index: &'a Index,
    calls: Map<&'a Token, &'a CallSite>,
    participants: Map<&'a Token, usize>,
    bodies: Map<&'a Token, &'a [Node]>,
    // Only ancestors block expansion. Repeated calls on sibling paths stay visible.
    path: Vec<&'a Token>,
    depth: usize,
    declarations: String,
    messages: String,
    rows: String,
}

impl<'a> Sequence<'a> {
    fn participant(&mut self, op: &'a Token) -> usize {
        if let Some(id) = self.participants.get(op) {
            return *id;
        }
        let id = self.participants.len();
        self.participants.insert(op, id);
        let kind = if self.index.operation_modules.contains_key(op) {
            "participant"
        } else {
            "actor"
        };
        writeln!(
            self.declarations,
            "    {kind} p{id} as {}",
            self.index.symbols[op]
        )
        .unwrap();
        id
    }

    fn steps(&mut self, body: &[ScenarioStep], level: usize) -> Result<(), String> {
        use ScenarioStep as S;
        let indent = "    ".repeat(level);
        if body.is_empty() {
            writeln!(self.messages, "{indent}Note over p0: Нет шагов").unwrap();
        }
        for step in body {
            match step {
                S::Match(r, arms) => {
                    for (i, (v, branch)) in arms.iter().enumerate() {
                        let keyword = if i == 0 { "alt" } else { "else" };
                        writeln!(self.messages, "{indent}{keyword} {r} = {v}").unwrap();
                        self.steps(branch, level + 1)?;
                    }
                    writeln!(self.messages, "{indent}end").unwrap();
                }
                S::Let(name, value) => {
                    writeln!(self.messages, "{indent}Note over p0: let {name}").unwrap();
                    writeln!(
                        self.rows,
                        "| {} | локально | — | {} |",
                        code(format!("let {name} = {value}")),
                        code(&name.pos)
                    )
                    .unwrap();
                }
                S::Draft(target) | S::Invoke(_, target, _) => {
                    let (label, statement) = match step {
                        S::Invoke(name, _, args) => {
                            let params = args
                                .iter()
                                .map(ToString::to_string)
                                .collect::<Vec<_>>()
                                .join(", ");
                            (
                                format!("{} → {name}", target.operation),
                                format!("{name} = {target}({params})"),
                            )
                        }
                        _ => (
                            format!("call {}", target.operation),
                            format!("call {target}"),
                        ),
                    };
                    self.call(&indent, target, label, statement)?;
                }
            }
        }
        Ok(())
    }
}

impl Document {
    /// Accept a fully qualified name or a unique unqualified scenario name.
    pub fn render_sequence(&self, name: &str) -> Result<String, String> {
        if !self.valid() {
            return Err("Ошибки анализа".into());
        }
        let mut matches: Vec<_> = self
            .nodes()
            .filter_map(|n| {
                let Scenario(_, steps) = &n.kind else {
                    return None;
                };
                let full = n.name.s();
                (full == name || full.rsplit('.').next() == Some(name)).then_some((&n.name, steps))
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
        let mut diagram = Sequence::new(index, origin, 0);
        diagram.steps(steps, 1)?;
        let source = if origin == scenario {
            "Внешний участник".into()
        } else {
            let executor = index
                .executor(origin)
                .map_or_else(|| "исполнитель не назначен".into(), |p| code(p.to_string()));
            format!("Источник — {} · {executor}", code(&index.symbols[origin]))
        };
        Ok(diagram.finish("Сценарий", scenario, &source, "сценарии"))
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
        if !self.valid() {
            return Err("Ошибки анализа".into());
        }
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
        let mut diagram = Sequence::new(&self.index, origin, depth);
        if depth > 0 {
            for node in self.nodes() {
                if let Implement(target, steps) = &node.kind {
                    diagram
                        .bodies
                        .insert(&self.index.uses[&target.operation], steps);
                }
            }
        }
        diagram
            .declarations
            .insert_str(0, "    actor caller as Инициатор\n");
        writeln!(diagram.messages, "    caller->>p0: {}", target.operation).unwrap();
        diagram.implementation(body, 1, false)?;
        let executor = self
            .index
            .executor(origin)
            .map_or_else(|| "не назначен".into(), |p| code(p.to_string()));
        Ok(diagram.finish(
            "Реализация",
            full,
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
    fn new(index: &'a Index, origin: &'a Token, depth: usize) -> Self {
        let mut diagram = Self {
            index,
            calls: index.calls.iter().map(|c| (&c.at, c)).collect(),
            participants: Map::new(),
            bodies: Map::new(),
            path: vec![origin],
            depth,
            declarations: String::new(),
            messages: String::new(),
            rows: String::new(),
        };
        diagram.participant(origin);
        diagram
    }

    fn call(
        &mut self,
        indent: &str,
        target: &Target,
        label: String,
        statement: String,
    ) -> Result<&'a Token, String> {
        let call = *self
            .calls
            .get(&target.module)
            .ok_or_else(|| format!("Нет связи для вызова {target}"))?;
        let from = self.current();
        let id = self.participant(&call.callee);
        let op = &self.index.symbols[&call.callee];
        let transport = self.index.transports.get(op);
        let protocol = transport.map_or("транспорт не задан", |b| {
            b.protocol.as_str()
        });
        let arrow = if protocol == "Kafka" { "-)" } else { "->>" };
        writeln!(
            self.messages,
            "{indent}p{from}{arrow}p{id}: {label} · {protocol}"
        )
        .unwrap();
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
        Ok(&call.callee)
    }

    fn current(&self) -> usize {
        self.participants[self.path.last().unwrap()]
    }

    fn expand(&mut self, op: &'a Token, level: usize) -> Result<(), String> {
        if self.path.len() > self.depth {
            return Ok(());
        }
        let Some(&steps) = self.bodies.get(op) else {
            return Ok(());
        };
        let id = self.participants[op];
        let indent = "    ".repeat(level);
        if self.path.contains(&op) {
            writeln!(self.messages, "{indent}Note over p{id}: Рекурсивный вызов").unwrap();
            return Ok(());
        }
        self.path.push(op);
        writeln!(self.messages, "{indent}activate p{id}").unwrap();
        self.implementation(steps, level, false)?;
        writeln!(self.messages, "{indent}deactivate p{id}").unwrap();
        self.path.pop();
        Ok(())
    }

    fn implementation(
        &mut self,
        body: &[Node],
        level: usize,
        conditional: bool,
    ) -> Result<(), String> {
        let id = self.current();
        let indent = "    ".repeat(level);
        if body.is_empty() {
            writeln!(self.messages, "{indent}Note over p{id}: Нет шагов").unwrap();
        }
        for node in body {
            let name = &node.name;
            let statement = match &node.kind {
                Invoke(t, args) => {
                    let params = args
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(", ");
                    let callee = self.call(
                        &indent,
                        t,
                        format!("{}({}) → {name}", t.operation, label(&params)),
                        format!("let {name} = {t}({params})"),
                    )?;
                    self.expand(callee, level)?;
                    continue;
                }
                Match(r, arms) => {
                    for (i, (v, steps)) in arms.iter().enumerate() {
                        let keyword = if i == 0 { "alt" } else { "else" };
                        writeln!(self.messages, "{indent}{keyword} {r} = {v}").unwrap();
                        self.implementation(steps, level + 1, true)?;
                    }
                    writeln!(self.messages, "{indent}end").unwrap();
                    continue;
                }
                Loop(_, steps) | When(_, steps) | Branch(Some(_), steps) => {
                    let header = match &node.kind {
                        Loop(r, _) => format!("loop for each {name} in {r}"),
                        When(e, _) => format!("opt {}", label(e)),
                        Branch(Some(r), _) => format!("opt {r} is not empty"),
                        _ => unreachable!(),
                    };
                    writeln!(self.messages, "{indent}{header}").unwrap();
                    self.implementation(steps, level + 1, true)?;
                    writeln!(self.messages, "{indent}end").unwrap();
                    continue;
                }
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
            if matches!(node.kind, Return(_)) {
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
            } else {
                writeln!(self.messages, "{indent}Note over p{id}: {text}").unwrap();
            }
            writeln!(
                self.rows,
                "| {} | локально | — | {} |",
                code(statement),
                code(&name.pos)
            )
            .unwrap();
        }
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
