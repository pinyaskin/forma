use super::*;

impl Document {
    pub fn render_integrations(&self) -> Result<String, &'static str> {
        if !self.valid() {
            return Err("Ошибки анализа");
        }
        let mut out = String::from("# Интеграции\n");
        let mut edges = Set::new();
        let mut nodes = Set::new();
        let mut rows = Set::new();
        let mut used = Set::new();
        let describe = |op: &Token| {
            let name = &self.index.symbols[op];
            if let Some(p) = self.index.executor(op) {
                format!("{name} · {p}")
            } else if self.index.operation_modules.contains_key(op) {
                format!("{name} · исполнитель не задан")
            } else {
                format!("{name} · внешний участник")
            }
        };
        for c in &self.index.calls {
            let left = &self.index.symbols[&c.caller];
            let right = &self.index.symbols[&c.callee];
            nodes.insert(left);
            nodes.insert(right);
            used.insert(right);
            let b = self.index.transports.get(right);
            let protocol = b.map_or("не задан", |v| v.protocol.as_str());
            edges.insert((left, right, protocol));
            let transport = b.map_or_else(|| "не задан".into(), Binding::summary);
            rows.insert((describe(&c.caller), describe(&c.callee), transport));
        }
        for (op, name) in &self.index.symbols {
            if self.index.operation_modules.contains_key(op)
                && !used.contains(name)
                && let Some(b) = self.index.transports.get(name)
            {
                rows.insert(("не указан".into(), describe(op), b.summary()));
            }
        }
        if !nodes.is_empty() {
            out.push_str("\n```mermaid\nflowchart LR\n");
            let mut ids = Map::new();
            for (i, name) in nodes.into_iter().enumerate() {
                ids.insert(name, i);
                out.push_str(&format!("    n{i}[\"{name}\"]\n"));
            }
            for (left, right, protocol) in edges {
                out.push_str(&format!(
                    "    n{} -->|{protocol}| n{}\n",
                    ids[left], ids[right]
                ));
            }
            out.push_str("```\n");
        }
        out.push_str("\n| Потребитель | Операция | Транспорт и гарантии |\n|---|---|---|\n");
        for (left, right, transport) in rows {
            out.push_str(&format!(
                "| {} | {} | {} |\n",
                code(left),
                code(right),
                code(transport)
            ));
        }
        Ok(out)
    }
}
