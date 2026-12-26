use super::*;
impl Node {
    fn key(&self) -> String {
        match &self.kind {
            Transport(t, _) => return format!("contract {t}"),
            Implement(t, _) => return format!("implement {t}"),
            _ => (),
        }
        let k = match self.kind {
            Service { .. } => "service",
            Enum(..) => "enum",
            Module(..) => "module",
            Scenario(..) => "scenario",
            Alias(..) => "alias",
            Entity(_) => "entity",
            Input(_) => "input",
            Resource(..) => "resource",
            Contract(..) => "contract",
            Let(_) => "let",
            Loop(..) => "for",
            Add(..) => "add",
            Json(..) => "json",
            _ => unreachable!(),
        };
        format!("{k} {}", self.name)
    }
    fn membership(&self) -> Option<Set<String>> {
        if let Let(e) = &self.kind
            && let Expr::Filter(_, _, op, vs, None) = e.as_ref()
            && op.s() == "in"
        {
            Some(vs.iter().map(Token::canonical).collect())
        } else {
            None
        }
    }
    fn normalize(&mut self) {
        match &mut self.kind {
            Match(_, arms) => {
                for (_, body) in arms {
                    for step in body {
                        step.normalize()
                    }
                }
            }
            Service { modules, .. } => modules.sort_by(|a, b| a.text.cmp(&b.text)),
            Implement(_, steps)
            | When(_, steps)
            | Contract(_, _, _, steps)
            | Branch(_, steps)
            | Loop(_, steps) => {
                for s in steps {
                    s.normalize()
                }
            }
            Let(e) => {
                if let Expr::Filter(_, _, op, vs, None) = e.as_mut()
                    && op.s() == "in"
                {
                    for v in vs.iter_mut() {
                        v.text = v.canonical()
                    }
                    vs.sort_by(|a, b| a.text.cmp(&b.text));
                    vs.dedup_by(|a, b| a.text == b.text)
                }
            }
            _ => (),
        }
    }
    fn shape(&self) -> String {
        let mut n = self.clone();
        n.normalize();
        serde_json::to_string(&n).unwrap()
    }
}
fn delta(a: &Node, b: &Node) -> String {
    let (Some(x), Some(y)) = (a.membership(), b.membership()) else {
        return String::new();
    };
    x.difference(&y)
        .map(|s| format!(" -{s}"))
        .chain(y.difference(&x).map(|s| format!(" +{s}")))
        .collect()
}
fn local(a: &[Node], b: &[Node], out: &mut Vec<String>) {
    for n in b {
        if n.membership().is_some()
            && let Some(old) = a
                .iter()
                .find(|m| m.name.text == n.name.text && matches!(m.kind, Let(_)))
        {
            let change = delta(old, n);
            if !change.is_empty() {
                out.push(format!("  let {}{change}", n.name))
            }
        }
    }
    for (x, y) in a.iter().zip(b) {
        match (&x.kind, &y.kind) {
            (Branch(l, s), Branch(r, t))
                if l.as_ref().map(ToString::to_string) == r.as_ref().map(ToString::to_string) =>
            {
                local(s, t, out)
            }
            (Loop(_, s), Loop(_, t)) if x.name.text == y.name.text => local(s, t, out),
            _ => (),
        }
    }
}
fn prose(d: &Document) -> String {
    let mut out = String::new();
    let mut prev = 0;
    for b in &d.blocks {
        out.push_str(&d.source[prev..b.start]);
        prev = b.end
    }
    out.push_str(&d.source[prev..]);
    out
}
pub fn diff(old: &Document, new: &Document) -> Result<Vec<String>, &'static str> {
    Ok(compare(old, new)?.lines)
}
pub(super) fn changes(old: &Document, new: &Document) -> Result<Vec<String>, &'static str> {
    if !old.valid() || !new.valid() {
        return Err("Ошибки анализа");
    }
    let mut out = deployment::compare(old, new);
    transport::changes(old, new, &mut out);
    let mut changed = Set::new();
    fn indexed(d: &Document) -> Vec<(String, &Node)> {
        let mut count = Map::new();
        d.nodes()
            .map(|n| {
                let mut key = n.key();
                let i = count.entry(key.clone()).or_insert(0);
                *i += 1;
                if *i > 1 {
                    key.push_str(&format!(" #{i}"))
                }
                (key, n)
            })
            .collect()
    }
    let left = indexed(old);
    let right = indexed(new);
    let a: Map<_, _> = left.iter().cloned().collect();
    let b: Map<_, _> = right.iter().cloned().collect();
    for key in left.iter().map(|p| p.0.clone()).chain(
        right
            .iter()
            .map(|p| p.0.clone())
            .filter(|k| !a.contains_key(k)),
    ) {
        match (a.get(&key), b.get(&key)) {
            (None, _) => out.push(format!("Добавлено {key}")),
            (_, None) => out.push(format!("Удалено {key}")),
            (Some(l), Some(r)) if l.shape() != r.shape() => {
                if matches!(l.kind, Implement(..)) {
                    out.push(format!(
                        "Изменено тело {key}. Эквивалентность поведения не проверена"
                    ));
                } else if !matches!(l.kind, Transport(..)) {
                    out.push(format!("Изменено {key}{}", delta(l, r)));
                }
                if let (Contract(_, _, _, s), Contract(_, _, _, t)) = (&l.kind, &r.kind) {
                    local(s, t, &mut out)
                }
            }
            _ => continue,
        }
        changed.insert(key);
    }
    let order = |d: &Document| {
        d.nodes()
            .filter(|n| matches!(n.kind, Let(_)))
            .map(Node::key)
            .filter(|k| a.contains_key(k) && b.contains_key(k))
            .collect::<Vec<_>>()
    };
    if order(old) != order(new) {
        out.push("Изменён порядок расчётов".into())
    }
    fn assignments(d: &Document) -> Map<&str, Vec<&str>> {
        let mut values = Map::<&str, Vec<&str>>::new();
        for (k, v) in &d.index.assignments {
            values.entry(&d.index.symbols[k]).or_default().push(v)
        }
        values
    }
    let before = assignments(old);
    let after = assignments(new);
    let changed_fields: Set<_> = before
        .keys()
        .chain(after.keys())
        .copied()
        .filter(|k| before.get(k) != after.get(k))
        .collect();
    if !changed_fields.is_empty() {
        out.push(format!(
            "Изменены поля {}",
            changed_fields
                .iter()
                .copied()
                .collect::<Vec<_>>()
                .join(", ")
        ))
    }
    let mut affected = vec![];
    let mut fields = Set::new();
    for (d, other_nodes) in [(old, &b), (new, &a)] {
        let mut roots = Set::new();
        for t in d.index.assignments.keys() {
            if changed_fields.contains(d.index.symbols[t].as_str()) {
                roots.insert(t.clone());
            }
        }
        for (_, n) in indexed(d)
            .into_iter()
            .filter(|(key, _)| changed.contains(key))
        {
            roots.insert(n.name.clone());
            match &n.kind {
                Resource(_, m) => roots.extend(m.iter().map(|m| m.name.clone())),
                Entity(fs) | Input(fs) => {
                    let other = other_nodes.get(&n.key());
                    for f in fs {
                        let unchanged = other.is_some_and(|m| match &m.kind {
                            Entity(fields) | Input(fields) => fields.iter().any(|v| {
                                v.name.text == f.name.text
                                    && serde_json::to_string(v).unwrap()
                                        == serde_json::to_string(f).unwrap()
                            }),
                            _ => false,
                        });
                        if !unchanged {
                            roots.insert(f.name.clone());
                        }
                    }
                }
                _ => (),
            }
        }
        let consumers = d.index.affected(&roots);
        // A schema change can affect the whole loop, but only report fields
        // reached through value references, excluding containment edges.
        let field_roots = roots
            .iter()
            .filter(|t| {
                !d.nodes().any(|n| {
                    n.name == **t && matches!(n.kind, Entity(..) | Loop(..) | Contract(..))
                })
            })
            .cloned()
            .collect();
        for token in &Index::reachable(&d.index.references, &field_roots) {
            if let Some(name) = d.index.symbols.get(token)
                && d.index.assignments.contains_key(token)
            {
                fields.insert(name.clone());
            }
        }
        for n in d.nodes() {
            let label = d
                .index
                .symbols
                .get(&n.name)
                .map_or(n.name.s(), String::as_str);
            if consumers.contains(&n.name)
                && !changed.contains(&n.key())
                && !affected.contains(&label)
            {
                affected.push(label)
            }
        }
    }
    if !affected.is_empty() {
        out.push(format!("Зависимые правила {}", affected.join(", ")))
    }
    if !fields.is_empty() {
        out.push(format!(
            "Зависимые поля {}",
            fields.into_iter().collect::<Vec<_>>().join(", ")
        ))
    }
    if prose(old) != prose(new) {
        out.push("Изменён текст Markdown".into())
    }
    Ok(out)
}
