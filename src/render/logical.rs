use super::*;

fn fields(fs: &[Field]) -> String {
    if fs.is_empty() {
        return "∅".into();
    }
    fs.iter()
        .map(|f| {
            code(format!(
                "{}: {}{}",
                f.name,
                Type::new(f.ty.s(), f.depth),
                if f.optional { "?" } else { "" }
            ))
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn steps(body: &[ScenarioStep], level: usize) -> String {
    use ScenarioStep as S;
    let indent = "  ".repeat(level);
    let mut out = String::new();
    for step in body {
        out.push_str(&format!("{indent}- "));
        match step {
            S::Draft(t) => out.push_str(&format!("Вызвать {} (черновик)\n", code(t))),
            S::Invoke(name, t, args) => {
                let params = args
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(", ");
                out.push_str(&format!("{}\n", code(format!("{name} = {t}({params})"))))
            }
            S::Let(t, e) => out.push_str(&format!("{}\n", code(format!("{t} = {e}")))),
            S::Match(r, arms) => {
                out.push_str(&format!("Проверить {}\n", code(r)));
                for (variant, branch) in arms {
                    out.push_str(&format!("{indent}  - {}", code(variant)));
                    if branch.is_empty() {
                        out.push_str(" — завершить ветку")
                    }
                    out.push('\n');
                    out.push_str(&steps(branch, level + 2));
                }
            }
        }
    }
    out
}

pub(super) fn describe(n: &Node) -> String {
    let id = code(&n.name);
    match &n.kind {
        Enum(v) => format!(
            "Перечисление {id} — {}",
            v.iter().map(code).collect::<Vec<_>>().join(", ")
        ),
        Module(ops) => {
            let mut out =
                format!("### Модуль {id}\n\n| Операция | Вход | Результат |\n|---|---|---|");
            for op in ops {
                let (input, output) = op.signature.as_ref().map_or_else(
                    || ("не задан".into(), "не задан".into()),
                    |s| (fields(&s.input), fields(&s.output)),
                );
                out.push_str(&format!("\n| {} | {input} | {output} |", code(&op.name)));
            }
            out
        }
        Scenario(origin, body) => {
            let actor = origin
                .as_ref()
                .map_or_else(|| "внешний участник".into(), code);
            format!(
                "### Сценарий {id} — {actor}\n\n{}",
                steps(body, 0).trim_end()
            )
        }
        _ => unreachable!(),
    }
}

impl Document {
    pub fn render_logical(&self) -> Result<String, &'static str> {
        if !self.valid() {
            return Err("Ошибки анализа");
        }
        let mut labels = Set::new();
        let mut sections = Map::new();
        for n in self.nodes() {
            match &n.kind {
                Module(ops) => {
                    for op in ops {
                        labels.insert(&self.index.symbols[&op.name]);
                    }
                }
                Scenario(None, _) => {
                    labels.insert(&self.index.symbols[&n.name]);
                }
                Scenario(Some(_), _) | Enum(_) => (),
                Entity(..) | Alias(..) => {
                    sections.insert((0, n.name.s()), self.node(n));
                    continue;
                }
                _ => continue,
            }
            sections.insert(
                (
                    if matches!(n.kind, Scenario(..)) { 2 } else { 1 },
                    n.name.s(),
                ),
                describe(n),
            );
        }
        let mut out = String::from("# Логическая модель\n");
        if !labels.is_empty() {
            out.push_str("\n```mermaid\nflowchart LR\n");
            let mut ids = Map::new();
            for (id, label) in labels.into_iter().enumerate() {
                ids.insert(label, id);
                out.push_str(&format!("    n{id}[\"{label}\"]\n"));
            }
            let edges: Set<_> = self
                .index
                .calls
                .iter()
                .map(|c| {
                    (
                        ids[&self.index.symbols[&c.caller]],
                        ids[&self.index.symbols[&c.callee]],
                    )
                })
                .collect();
            for (from, to) in edges {
                out.push_str(&format!("    n{from} --> n{to}\n"))
            }
            out.push_str("```\n");
        }
        for s in sections.values() {
            out.push_str(&format!("\n{s}\n"))
        }
        Ok(out)
    }
}
