use super::*;
impl Node {
    fn key(&self) -> String {
        let k = match self.kind {
            Alias(..) => "alias",
            Entity(_) => "entity",
            Input(_) => "input",
            Resource(..) => "resource",
            Contract(..) => "contract",
            Let(_) => "let",
            _ => unreachable!(),
        };
        format!("{k} {}", self.name)
    }
    fn membership(&self) -> Option<Set<String>> {
        if let Let(e) = &self.kind
            && let Expr::Filter(_, _, op, vs, _) = e.as_ref()
            && op.s() == "in"
        {
            Some(vs.iter().map(Token::canonical).collect())
        } else {
            None
        }
    }
    fn normalize(&mut self) {
        match &mut self.kind {
            Contract(_, _, _, steps) | Branch(_, steps) | Loop(_, steps) => {
                for s in steps {
                    s.normalize()
                }
            }
            Let(e) => {
                if let Expr::Filter(_, _, op, vs, _) = e.as_mut()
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
    if !old.valid() || !new.valid() {
        return Err("Ошибки анализа");
    }
    let mut out = vec![];
    let mut changed = Set::new();
    let a: Map<_, _> = old.nodes().map(|n| (n.key(), n)).collect();
    let b: Map<_, _> = new.nodes().map(|n| (n.key(), n)).collect();
    for key in old
        .nodes()
        .map(Node::key)
        .chain(new.nodes().map(Node::key).filter(|k| !a.contains_key(k)))
    {
        match (a.get(&key), b.get(&key)) {
            (None, _) => out.push(format!("Добавлено {key}")),
            (_, None) => out.push(format!("Удалено {key}")),
            (Some(l), Some(r)) if l.shape() != r.shape() => {
                out.push(format!("Изменено {key}{}", delta(l, r)));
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
    let mut affected = vec![];
    for d in [old, new] {
        let mut roots = Set::new();
        for n in d.nodes().filter(|n| changed.contains(&n.key())) {
            roots.insert(n.name.clone());
            match &n.kind {
                Resource(_, m) => roots.extend(m.iter().map(|m| m.name.clone())),
                Entity(fs) | Input(fs) => roots.extend(fs.iter().map(|f| f.name.clone())),
                _ => (),
            }
        }
        let consumers = d.index.affected(&roots);
        for n in d.nodes() {
            if consumers.contains(&n.name)
                && !changed.contains(&n.key())
                && !affected.contains(&n.name.s())
            {
                affected.push(n.name.s())
            }
        }
    }
    if !affected.is_empty() {
        out.push(format!("Зависимые правила {}", affected.join(", ")))
    }
    if prose(old) != prose(new) {
        out.push("Изменён текст Markdown".into())
    }
    Ok(out)
}
