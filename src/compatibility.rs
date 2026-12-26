//! Recheck linked, position-preserving consumer trees independently of either build.
use super::*;

#[derive(Debug)]
pub struct Comparison {
    pub lines: Vec<String>,
    pub breaking: bool,
}

pub(super) struct Catalog<'a> {
    types: Map<&'a str, &'a Node>,
    operations: Map<&'a str, &'a Operation>,
}

impl<'a> Catalog<'a> {
    pub(super) fn new(d: &'a Document) -> Self {
        let mut types = Map::new();
        let mut operations = Map::new();
        for n in d.nodes() {
            match &n.kind {
                Alias(..) | Entity(..) | Enum(..) => {
                    types.insert(n.name.s(), n);
                }
                Module(ops) => {
                    for op in ops {
                        operations.insert(d.index.symbols[&op.name].as_str(), op);
                    }
                }
                _ => (),
            }
        }
        Self { types, operations }
    }

    fn dependencies(&self, sig: &Signature) -> Map<&'a str, &'a Node> {
        let mut pending: Vec<_> = sig
            .input
            .iter()
            .chain(&sig.output)
            .map(|f| f.ty.s())
            .collect();
        let mut used = Map::new();
        while let Some(name) = pending.pop() {
            let Some(&node) = self.types.get(name) else {
                continue;
            };
            if used.insert(node.name.s(), node).is_some() {
                continue;
            }
            match &node.kind {
                Alias(t, ..) => pending.push(t.s()),
                Entity(fields) => pending.extend(fields.iter().map(|f| f.ty.s())),
                _ => (),
            }
        }
        used
    }

    pub(super) fn fingerprints(&self) -> Map<&'a str, String> {
        self.operations
            .iter()
            .filter_map(|(&name, op)| {
                let sig = op.signature.as_ref()?;
                Some((
                    name,
                    serde_json::to_string(&(sig, self.dependencies(sig))).unwrap(),
                ))
            })
            .collect()
    }

    // Both source documents have passed the cycle check.
    fn underlying(&self, name: &str) -> Type {
        let mut ty = Type::new(name, 0);
        while let Some(Alias(target, depth, _)) = self.types.get(ty.base.as_str()).map(|n| &n.kind)
        {
            ty = Type::new(target.s(), ty.depth + depth);
        }
        ty
    }
}

#[derive(Default)]
struct Findings {
    logical: Set<String>,
    transport: Set<String>,
    review: Set<String>,
    unknown: Set<String>,
    context: Set<String>,
}

impl Findings {
    fn append(self, lines: &mut Vec<String>) -> bool {
        let breaking = !self.logical.is_empty() || !self.transport.is_empty();
        if !breaking && self.review.is_empty() && self.unknown.is_empty() && self.context.is_empty()
        {
            return false;
        }
        lines.push("Совместимость со старыми потребителями".into());
        for (label, group) in [
            ("Логика · несовместимо", self.logical),
            ("Транспорт · несовместимо", self.transport),
            ("Ревью", self.review),
            ("Не проверено", self.unknown),
            ("Контекст", self.context),
        ] {
            for message in group {
                lines.push(format!("  {label}    {message}"));
            }
        }
        breaking
    }
}

fn describe(d: &Document, op: &Token) -> String {
    let name = &d.index.symbols[op];
    d.index
        .executor(op)
        .map_or_else(|| name.clone(), |p| format!("{name} · {p}"))
}

fn consumers(d: &Document, op: &Token, f: &mut Findings) {
    let mut pending = vec![op];
    let mut seen = Set::from([op]);
    while let Some(target) = pending.pop() {
        for call in d.index.calls.iter().filter(|c| c.callee == *target) {
            if target == op {
                f.context.insert(format!(
                    "{} → {} · {}",
                    describe(d, &call.caller),
                    describe(d, op),
                    call.at.pos
                ));
            }
            if seen.insert(&call.caller) {
                if target != op {
                    f.context.insert(format!(
                        "Косвенный потребитель {}",
                        describe(d, &call.caller)
                    ));
                }
                pending.push(&call.caller);
            }
        }
    }
}

// Rebinding a nominal type in the replay must not make old objects magically
// acquire new required fields. Compare their declared shapes at the call site.
fn input_changes(
    old: &Catalog<'_>,
    new: &Catalog<'_>,
    key: &str,
    call: &CallSite,
    f: &mut Findings,
) {
    let Some(count) = call.argument_count else {
        return;
    };
    let (Some(a), Some(b)) = (
        &old.operations[key].signature,
        &new.operations[key].signature,
    ) else {
        return;
    };
    let mut pending = Vec::new();
    for (prev, next) in a.input.iter().zip(&b.input).take(count) {
        if prev.ty.text == next.ty.text {
            pending.push((format!("{key}.{}", next.name), prev.ty.s()));
        }
    }
    let mut seen = Set::new();
    while let Some((path, ty)) = pending.pop() {
        if !seen.insert(ty) {
            continue;
        }
        let (a, b) = (old.underlying(ty), new.underlying(ty));
        if a != b {
            f.logical.insert(format!(
                "Изменён базовый тип входа {path} · {a} → {b} · {}",
                call.at.pos
            ));
            continue;
        }
        let ty = a.base.as_str();
        let (Some(Entity(fields)), Some(Entity(required))) = (
            old.types.get(ty).map(|n| &n.kind),
            new.types.get(ty).map(|n| &n.kind),
        ) else {
            continue;
        };
        for field in required {
            let name = format!("{path}.{}", field.name);
            let before = fields.iter().find(|v| v.name.text == field.name.text);
            if !field.optional && before.is_none_or(|v| v.optional) {
                f.logical.insert(format!(
                    "Старый вход не гарантирует обязательное поле {name} · {} (см. {})",
                    call.at.pos, field.name.pos
                ));
            }
            if let Some(prev) = before {
                if prev.ty.text != field.ty.text || prev.depth != field.depth {
                    f.logical.insert(format!(
                        "Изменён тип входного поля {name} · {} → {} · {}",
                        Type::new(prev.ty.s(), prev.depth),
                        Type::new(field.ty.s(), field.depth),
                        call.at.pos
                    ));
                } else {
                    pending.push((name, prev.ty.s()));
                }
            }
        }
    }
}

// A removed output field breaks the promised schema even without a known reader.
// Follow entity types as well as the operation's immediate result fields.
fn output_changes(
    old: &Catalog<'_>,
    new: &Catalog<'_>,
    key: &str,
    left: &[Field],
    right: &[Field],
    f: &mut Findings,
) {
    let mut pending = vec![(key.to_owned(), left, right)];
    let mut seen = Set::new();
    while let Some((path, previous, current)) = pending.pop() {
        for field in previous {
            let name = format!("{path}.{}", field.name);
            let Some(next) = current.iter().find(|v| v.name.text == field.name.text) else {
                f.logical.insert(format!(
                    "Удалено поле результата {name} · {}",
                    field.name.pos
                ));
                continue;
            };
            if field.ty.text != next.ty.text
                || field.depth != next.depth
                || (!field.optional && next.optional)
            {
                let show = |v: &Field| {
                    format!(
                        "{}{}",
                        Type::new(v.ty.s(), v.depth),
                        if v.optional { "?" } else { "" }
                    )
                };
                f.logical.insert(format!(
                    "Поле результата {name} · {} → {}",
                    show(field),
                    show(next)
                ));
                continue;
            }
            let ty = field.ty.s();
            if !seen.insert(ty) {
                continue;
            }
            let (a, b) = (old.underlying(ty), new.underlying(ty));
            if a != b {
                f.logical
                    .insert(format!("Изменён базовый тип результата {name} · {a} → {b}"));
                continue;
            }
            let ty = a.base.as_str();
            match (
                old.types.get(ty).map(|n| &n.kind),
                new.types.get(ty).map(|n| &n.kind),
            ) {
                (Some(Entity(a)), Some(Entity(b))) => pending.push((name, a, b)),
                (Some(Enum(a)), Some(Enum(b))) => {
                    for v in b.iter().filter(|v| !a.iter().any(|k| k.text == v.text)) {
                        let note = if a.iter().all(|k| b.iter().any(|x| k.text == x.text)) {
                            ". Поставщик может возвращать прежние варианты"
                        } else {
                            ""
                        };
                        f.review
                            .insert(format!("{name} · добавлен вариант {ty}.{v}{note}"));
                    }
                }
                _ => (),
            }
        }
    }
}

// Use only the selected client's old source. In particular, never check a
// supplier's old return statements as if they were old calls to that supplier.
fn replay(
    old: &Document,
    new: &Document,
    candidate: &Catalog<'_>,
    client: &Node,
    targets: &Set<&str>,
) -> Document {
    let mut nodes = vec![];
    let mut replacements = Map::new();
    let mut mixed = Document::default();
    for &name in targets {
        if let Some(sig) = candidate
            .operations
            .get(name)
            .and_then(|op| op.signature.as_ref())
        {
            replacements.extend(candidate.dependencies(sig));
        }
    }
    for n in old.nodes() {
        match &n.kind {
            Alias(..) | Entity(..) | Enum(..) if !replacements.contains_key(n.name.s()) => {
                nodes.push(n.clone())
            }
            Resource(..) => nodes.push(n.clone()),
            Module(ops) => {
                let mut merged = vec![];
                for op in ops {
                    let name = old.index.symbols[&op.name].as_str();
                    let mut copy = op.clone();
                    if targets.contains(name)
                        && let Some(next) = candidate.operations.get(name)
                        && next.signature.is_some()
                    {
                        copy.signature.clone_from(&next.signature);
                    }
                    merged.push(copy);
                }
                nodes.push(Node {
                    name: n.name.clone(),
                    kind: Module(merged),
                });
            }
            _ => (),
        }
    }
    nodes.extend(replacements.into_values().cloned());
    nodes.push(client.clone());
    // Transport declarations already passed validation in their own snapshot.
    mixed.index.transports.clone_from(&new.index.transports);
    mixed.blocks.push(Block {
        start: 0,
        end: 0,
        nodes,
    });
    analyze::run(&mut mixed);
    mixed
}

fn check_clients(
    old: &Document,
    new: &Document,
    candidate: &Catalog<'_>,
    changed: &Set<&str>,
    f: &mut Findings,
) {
    for client in old
        .nodes()
        .filter(|n| matches!(n.kind, Scenario(..) | Implement(..)))
    {
        let calls: Vec<_> = old
            .index
            .calls
            .iter()
            .filter(|c| c.scenario == client.name)
            .collect();
        let mut targets = Set::new();
        for c in &calls {
            let key = old.index.symbols[&c.callee].as_str();
            if c.argument_count.is_none() {
                if changed.contains(key) {
                    f.unknown
                        .insert(format!("Черновой вызов {key} · {}", c.at.pos));
                }
                continue;
            }
            if candidate
                .operations
                .get(key)
                .is_some_and(|op| op.signature.is_some())
            {
                targets.insert(key);
            }
        }
        if !targets.iter().any(|key| changed.contains(key)) {
            continue;
        }
        let mixed = replay(old, new, candidate, client, &targets);
        if mixed.valid() && f.logical.is_empty() {
            f.context.insert(format!(
                "{} · повторная типизация прошла без ошибок",
                old.index.symbols[&client.name]
            ));
        }
        for error in mixed.diagnostics.iter().filter(|e| e.severity == "error") {
            let site = calls.iter().find(|c| c.operation.pos == error.pos);
            let kafka = site.is_some_and(|c| {
                new.index
                    .transports
                    .get(&old.index.symbols[&c.callee])
                    .is_some_and(|b| b.protocol == "Kafka" && error.related.contains(&b.at.pos))
            });
            let group = if kafka {
                &mut f.transport
            } else {
                &mut f.logical
            };
            let related = error
                .related
                .iter()
                .map(|p| format!(" (см. {p})"))
                .collect::<String>();
            group.insert(format!(
                "{} · {} · {} {}{related}",
                old.index.symbols[&client.name], error.pos, error.code, error.message
            ));
        }
    }
}

pub fn compare(old: &Document, new: &Document) -> Result<Comparison, &'static str> {
    // Standalone build errors are reported by the ordinary compiler.
    let mut lines = diff::changes(old, new)?;
    let left = Catalog::new(old);
    let right = Catalog::new(new);
    let before = left.fingerprints();
    let after = right.fingerprints();
    let mut findings = Findings::default();
    let mut changed = Set::new();
    for (&key, op) in &left.operations {
        let Some(next) = right.operations.get(key) else {
            findings
                .logical
                .insert(format!("Удалена операция {key} · {}", op.name.pos));
            consumers(old, &op.name, &mut findings);
            continue;
        };
        let mut affected = before.get(key) != after.get(key);
        if affected {
            if let (Some(a), Some(b)) = (&op.signature, &next.signature) {
                for field in b.input.iter().filter(|field| {
                    !field.optional && !a.input.iter().any(|v| v.name.text == field.name.text)
                }) {
                    findings.context.insert(format!(
                        "{key} · добавлен обязательный аргумент {} · {}",
                        field.name, field.name.pos
                    ));
                }
                output_changes(&left, &right, key, &a.output, &b.output, &mut findings);
                let mut checked = false;
                for call in old
                    .index
                    .calls
                    .iter()
                    .filter(|c| c.callee == op.name && c.argument_count.is_some())
                {
                    checked = true;
                    input_changes(&left, &right, key, call, &mut findings);
                }
                if !checked {
                    findings
                        .unknown
                        .insert(format!("{key} · нет старых типизированных вызовов"));
                }
            } else {
                findings
                    .unknown
                    .insert(format!("{key} · сигнатура отсутствует в одном из снимков"));
            }
        }
        match (old.index.transports.get(key), new.index.transports.get(key)) {
            (Some(a), Some(b)) => {
                if a.protocol != b.protocol
                    || a.route != b.route
                    || a.inputs.iter().any(|(k, v)| b.inputs.get(k) != Some(v))
                {
                    findings.transport.insert(format!(
                        "{key} · {} {} → {} {}",
                        a.protocol, a.route, b.protocol, b.route
                    ));
                    affected = true;
                } else if affected && a.inputs == b.inputs {
                    findings
                        .context
                        .insert(format!("{key} · транспорт без изменений ({})", b.protocol));
                }
                if a.guarantees != b.guarantees {
                    findings
                        .review
                        .insert(format!("{key} · изменились гарантии транспорта"));
                    affected = true;
                }
            }
            (Some(_), None) => {
                findings.unknown.insert(format!(
                    "{key} · в новом снимке нет транспортного контракта"
                ));
                affected = true;
            }
            (None, Some(_)) => {
                findings.unknown.insert(format!(
                    "{key} · в старом снимке нет транспортного контракта"
                ));
                affected = true;
            }
            (None, None) if affected => {
                findings
                    .unknown
                    .insert(format!("{key} · транспорт не задан"));
            }
            _ => (),
        }
        if affected {
            changed.insert(key);
            consumers(old, &op.name, &mut findings);
        }
    }
    if !changed.is_empty() {
        check_clients(old, new, &right, &changed, &mut findings);
    }
    let breaking = findings.append(&mut lines);
    Ok(Comparison { lines, breaking })
}
