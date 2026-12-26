//! Deployment is a property of a snapshot. Operation identities stay independent
//! of their current service and owner.
use super::*;

#[derive(Debug)]
pub struct Placement {
    pub service: Token,
    pub owner: Option<Token>,
    pub at: Token,
}

impl Placement {
    fn identity(&self) -> (&str, Option<&str>) {
        (self.service.s(), self.owner.as_ref().map(Token::s))
    }
}
impl Display for Placement {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(
            f,
            "{} ({})",
            self.service,
            self.owner.as_ref().map_or("владелец не задан", Token::s)
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Boundary {
    Internal,
    CrossService,
    Unknown,
    External,
}
impl Display for Boundary {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Self::Internal => "внутри сервиса",
            Self::CrossService => "между сервисами",
            Self::Unknown => "размещение не задано",
            Self::External => "внешний участник",
        })
    }
}

impl Index {
    pub fn executor(&self, op: &Token) -> Option<&Placement> {
        self.placements.get(self.operation_modules.get(op)?)
    }
    pub fn boundary(&self, call: &CallSite) -> Boundary {
        if !self.operation_modules.contains_key(&call.caller) {
            return Boundary::External;
        }
        match (self.executor(&call.caller), self.executor(&call.callee)) {
            (Some(a), Some(b)) if a.service == b.service => Boundary::Internal,
            (Some(_), Some(_)) => Boundary::CrossService,
            _ => Boundary::Unknown,
        }
    }
}

impl Document {
    pub(super) fn place(
        &mut self,
        service: &Token,
        owners: &[Token],
        modules: &[Token],
        known: &Map<&str, &Token>,
    ) {
        for extra in owners.iter().skip(1) {
            self.report(
                "E102",
                extra,
                format!("Повтор owner в сервисе {service}"),
                owners.first(),
            );
        }
        for at in modules {
            let Some(module) = known.get(at.s()) else {
                self.report("E101", at, format!("Неизвестный модуль {at}"), None);
                continue;
            };
            if let Some(old) = self.index.placements.get(at.s()) {
                let prior = old.at.clone();
                self.report(
                    "E102",
                    at,
                    format!("Модуль {at} назначен дважды: {} и {service}", old.service),
                    Some(&prior),
                );
                continue;
            }
            self.index.bind(at, module, service);
            self.index.placements.insert(
                at.text.clone(),
                Placement {
                    service: service.clone(),
                    owner: owners.first().cloned(),
                    at: at.clone(),
                },
            );
        }
    }

    /// Additional completeness diagnostics. Explicit assignments are always validated.
    pub fn deployment_warnings(&self) -> Vec<Diagnostic> {
        let mut warnings = vec![];
        let mut warn = |code, at: &Token, message, related| {
            warnings.push(Diagnostic {
                code,
                severity: "warning",
                message,
                pos: at.pos.clone(),
                related,
            })
        };
        for n in self.nodes() {
            match &n.kind {
                Module(_) if !self.index.placements.contains_key(n.name.s()) => warn(
                    "W403",
                    &n.name,
                    format!("У модуля {} нет исполнителя", n.name),
                    vec![],
                ),
                Service { owners, .. } if owners.is_empty() => warn(
                    "W404",
                    &n.name,
                    format!("У сервиса {} нет владельца", n.name),
                    vec![],
                ),
                _ => (),
            }
        }
        for c in &self.index.calls {
            if self.index.boundary(c) == Boundary::CrossService
                && !self
                    .index
                    .transports
                    .contains_key(&self.index.symbols[&c.callee])
            {
                let target = &self.index.symbols[&c.callee];
                warn(
                    "W405",
                    &c.at,
                    format!(
                        "Межсервисный вызов {} → {target} требует contract {target}",
                        self.index.symbols[&c.caller]
                    ),
                    vec![c.callee.pos.clone()],
                );
            }
        }
        warnings.sort_by(|a, b| (&a.pos, a.code).cmp(&(&b.pos, b.code)));
        warnings
    }
}

type Calls<'a> = Map<(&'a str, &'a str), Vec<&'a CallSite>>;
fn calls(d: &Document) -> Calls<'_> {
    let mut result = Calls::new();
    for c in &d.index.calls {
        result
            .entry((&d.index.symbols[&c.caller], &d.index.symbols[&c.callee]))
            .or_default()
            .push(c);
    }
    result
}

fn label(p: Option<&Placement>) -> String {
    p.map_or_else(|| "не назначен".into(), ToString::to_string)
}

fn signatures(d: &Document) -> Map<&str, String> {
    // An unchanged type name can still refer to a changed entity or enum.
    let types: Map<_, _> = d
        .nodes()
        .filter(|n| matches!(n.kind, Alias(..) | Entity(..) | Enum(..)))
        .map(|n| (n.name.s(), n))
        .collect();
    let mut result = Map::new();
    for n in d.nodes() {
        if let Module(ops) = &n.kind {
            for op in ops {
                if let Some(sig) = &op.signature {
                    let mut pending: Vec<_> = sig
                        .input
                        .iter()
                        .chain(&sig.output)
                        .map(|f| f.ty.s())
                        .collect();
                    let mut used = Map::new();
                    while let Some(name) = pending.pop() {
                        let Some(&node) = types.get(name) else {
                            continue;
                        };
                        if used.insert(name, node).is_some() {
                            continue;
                        }
                        match &node.kind {
                            Alias(t, ..) => pending.push(t.s()),
                            Entity(fields) => pending.extend(fields.iter().map(|f| f.ty.s())),
                            _ => (),
                        }
                    }
                    result.insert(
                        d.index.symbols[&op.name].as_str(),
                        serde_json::to_string(&(sig, used)).unwrap(),
                    );
                }
            }
        }
    }
    result
}

// Only call edges participate here. Importing a module or mentioning its
// result type does not make a service a caller.
fn indirect(d: &Document, moved: &Set<&String>) -> Set<String> {
    let mut reverse = Map::<Token, Set<Token>>::new();
    let roots: Set<_> = d
        .index
        .operation_modules
        .iter()
        .filter(|(_, m)| moved.contains(*m))
        .map(|(op, _)| op.clone())
        .collect();
    for c in &d.index.calls {
        reverse
            .entry(c.callee.clone())
            .or_default()
            .insert(c.caller.clone());
    }
    let direct: Set<_> = roots
        .iter()
        .filter_map(|op| reverse.get(op))
        .flatten()
        .cloned()
        .collect();
    Index::reachable(&reverse, &roots)
        .difference(&direct)
        .map(|op| {
            let location = if d.index.operation_modules.contains_key(op) {
                label(d.index.executor(op))
            } else {
                "внешний участник".into()
            };
            format!("{} · {location}", d.index.symbols[op])
        })
        .collect()
}

fn packages(d: &Document) -> String {
    d.packages
        .iter()
        .map(|(name, v)| format!("{name}@{v}"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn transition(before: String, after: String) -> String {
    if before == after {
        before
    } else {
        format!("{before} → {after}")
    }
}

fn sites(d: &Document, group: &[&CallSite]) -> Set<String> {
    group
        .iter()
        .map(|c| {
            format!(
                "{} → {} → {}",
                c.at.pos, d.index.symbols[&c.scenario], d.index.symbols[&c.callee]
            )
        })
        .collect()
}

pub(super) fn compare(old: &Document, new: &Document) -> Vec<String> {
    let mut out = vec![];
    if !old.packages.is_empty() || !new.packages.is_empty() {
        out.push(format!(
            "Пакеты    {}",
            transition(packages(old), packages(new))
        ));
    }
    let a = &old.index.placements;
    let b = &new.index.placements;
    if a.is_empty() && b.is_empty() {
        return out;
    }
    let mut moved = Set::new();
    for key in a.keys().chain(b.keys()).collect::<Set<_>>() {
        if a.get(key).map(Placement::identity) != b.get(key).map(Placement::identity) {
            out.push(format!(
                "{key}    {} → {}",
                label(a.get(key)),
                label(b.get(key))
            ));
            moved.insert(key);
        }
    }
    if moved.is_empty() {
        return out;
    }
    for (which, d) in [("Исходный", old), ("Новый", new)] {
        if !d
            .nodes()
            .any(|n| matches!(n.kind, Scenario(..) | Implement(..)))
        {
            out.push(format!(
                "{which} снимок не содержит сценариев и тел для поиска вызовов."
            ));
        }
    }
    let left = calls(old);
    let right = calls(new);
    let prev = signatures(old);
    let next = signatures(new);
    let mut added = 0;
    for &(caller, callee) in left.keys().chain(right.keys()).collect::<Set<_>>() {
        let before = left.get(&(caller, callee)).map_or(&[][..], Vec::as_slice);
        let after = right.get(&(caller, callee)).map_or(&[][..], Vec::as_slice);
        let affected = |d: &Document, c: &&CallSite| {
            [&c.caller, &c.callee].iter().any(|op| {
                d.index
                    .operation_modules
                    .get(op)
                    .is_some_and(|m| moved.contains(m))
            })
        };
        if !before.first().is_some_and(|c| affected(old, c))
            && !after.first().is_some_and(|c| affected(new, c))
        {
            continue;
        }
        let from = before.first().map(|c| old.index.boundary(c));
        let to = after.first().map(|c| new.index.boundary(c));
        let endpoint = |d: &Document, group: &[&CallSite], source: bool| {
            let Some(c) = group.first() else {
                return "нет вызова".into();
            };
            if source && d.index.boundary(c) == Boundary::External {
                return "внешний участник".into();
            }
            label(d.index.executor(if source { &c.caller } else { &c.callee }))
        };
        out.push(format!(
            "  Потребитель    {caller} · {}",
            transition(endpoint(old, before, true), endpoint(new, after, true))
        ));
        out.push(format!(
            "  Операция       {callee} · {}",
            transition(endpoint(old, before, false), endpoint(new, after, false))
        ));
        let old_sites = sites(old, before);
        let new_sites = sites(new, after);
        for pos in old_sites.union(&new_sites) {
            let tag = if !old_sites.contains(pos) {
                " (после)"
            } else if !new_sites.contains(pos) {
                " (до)"
            } else {
                ""
            };
            out.push(format!("  Место вызова{tag}   {pos}"));
        }
        let sig = match (prev.get(callee), next.get(callee)) {
            (Some(l), Some(r)) if l == r => "без изменений",
            (Some(_), Some(_)) => "изменена",
            _ => "не проверено",
        };
        out.push(format!("  Сигнатура      {sig}"));
        let boundary =
            |v: Option<Boundary>| v.map_or_else(|| "нет вызова".into(), |b| b.to_string());
        out.push(format!(
            "  Связь          {}",
            transition(boundary(from), boundary(to))
        ));
        if to == Some(Boundary::CrossService) {
            if let Some(b) = new.index.transports.get(callee) {
                out.push(format!("  Транспорт      {}", b.summary()));
            } else {
                out.push(format!(
                    "  Транспорт      не проверено, отсутствует contract {callee}"
                ));
            }
            if from == Some(Boundary::Internal) {
                added += 1;
                out.push("  Ревью          Как обработать потерю ответа и повторный вызов?".into());
            }
        }
    }
    let previous = indirect(old, &moved);
    let current = indirect(new, &moved);
    for participant in previous.union(&current) {
        let tag = match (
            previous.contains(participant),
            current.contains(participant),
        ) {
            (true, false) => " (до)",
            (false, true) => " (после)",
            _ => "",
        };
        out.push(format!("Косвенный потребитель{tag}    {participant}"));
    }
    if !left.is_empty() || !right.is_empty() {
        out.push(format!(
            "Переходов из внутренних вызовов в межсервисные: {added}"
        ));
    }
    out
}
