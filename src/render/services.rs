use super::*;

pub(super) fn describe(name: &Token, owners: &[Token], modules: &[Token]) -> String {
    let owner = owners.first().map_or_else(|| "не задан".into(), code);
    let names = modules.iter().map(code).collect::<Vec<_>>().join(", ");
    format!(
        "### Сервис {}\n\nВладелец — {owner}\n\nМодули — {}",
        code(name),
        if names.is_empty() { "нет" } else { &names }
    )
}

impl Document {
    pub fn render_services(&self) -> Result<String, &'static str> {
        if !self.valid() {
            return Err("Ошибки анализа");
        }
        let mut services = Map::new();
        let mut unassigned = Set::new();
        for n in self.nodes() {
            match &n.kind {
                Service { owners, modules } => {
                    let mut names = modules.iter().map(Token::s).collect::<Vec<_>>();
                    names.sort();
                    let owner = owners.first().map_or("не задан", Token::s);
                    services.insert(n.name.s(), (owner, names));
                }
                Module(_) if !self.index.placements.contains_key(n.name.s()) => {
                    unassigned.insert(n.name.s());
                }
                _ => (),
            }
        }
        let mut out = String::from("# Карта сервисов\n");
        if !services.is_empty() {
            out.push_str("\n```mermaid\nflowchart LR\n");
            let mut ids = Map::new();
            for (id, (&name, (owner, modules))) in services.iter().enumerate() {
                ids.insert(name, id);
                let mut lines = vec![name, owner];
                lines.extend(modules);
                out.push_str(&format!("    s{id}[\"{}\"]\n", lines.join("<br/>")));
            }
            let mut edges = Set::new();
            for c in &self.index.calls {
                if self.index.boundary(c) == Boundary::CrossService {
                    let from = self.index.executor(&c.caller).unwrap();
                    let to = self.index.executor(&c.callee).unwrap();
                    edges.insert((ids[from.service.s()], ids[to.service.s()]));
                }
            }
            for (a, b) in edges {
                out.push_str(&format!("    s{a} --> s{b}\n"))
            }
            out.push_str("```\n");
        }
        out.push_str("\n| Сервис | Владелец | Модули |\n|---|---|---|\n");
        for (name, (owner, modules)) in services {
            let list = modules.into_iter().map(code).collect::<Vec<_>>().join(", ");
            out.push_str(&format!(
                "| {} | {} | {} |\n",
                code(name),
                code(owner),
                if list.is_empty() { "—" } else { &list }
            ));
        }
        for module in unassigned {
            out.push_str(&format!("| не назначен | — | {} |\n", code(module)))
        }
        Ok(out)
    }
}
