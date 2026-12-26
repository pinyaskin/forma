use super::*;
use std::fmt::Write;

/// Walk only the selected scenario. A graph traversal would lose branches,
/// merge repeated calls, and pull other scenarios into the sequence.
struct Sequence<'a> {
    index: &'a Index,
    calls: Map<&'a Token, &'a CallSite>,
    participants: Map<&'a Token, usize>,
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
                    let call = *self
                        .calls
                        .get(&target.module)
                        .ok_or_else(|| format!("Нет связи для вызова {target}"))?;
                    let id = self.participant(&call.callee);
                    let op = &self.index.symbols[&call.callee];
                    let transport = self.index.transports.get(op);
                    let protocol = transport.map_or("транспорт не задан", |b| {
                        b.protocol.as_str()
                    });
                    let arrow = if protocol == "Kafka" { "-)" } else { "->>" };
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
                    writeln!(
                        self.messages,
                        "{indent}p0{arrow}p{id}: {label} · {protocol}"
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
        let mut diagram = Sequence {
            index,
            calls: index
                .calls
                .iter()
                .filter(|c| &c.scenario == scenario)
                .map(|c| (&c.at, c))
                .collect(),
            participants: Map::new(),
            declarations: String::new(),
            messages: String::new(),
            rows: String::new(),
        };
        diagram.participant(origin);
        diagram.steps(steps, 1)?;
        let source = if origin == scenario {
            "Внешний участник".into()
        } else {
            let executor = index
                .executor(origin)
                .map_or_else(|| "исполнитель не назначен".into(), |p| code(p.to_string()));
            format!("Источник — {} · {executor}", code(&index.symbols[origin]))
        };
        let mut out = format!(
            "# Сценарий {}\n\n{source}\n\n```mermaid\nsequenceDiagram\n{}{}```\n",
            code(scenario),
            diagram.declarations,
            diagram.messages
        );
        if !diagram.rows.is_empty() {
            out.push_str("\n| Шаг | Исполнитель | Транспорт и гарантии | Место в сценарии |\n|---|---|---|---|\n");
            out.push_str(&diagram.rows);
        }
        Ok(out)
    }
}
