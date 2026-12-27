use super::*;

#[derive(Clone, Debug, Serialize)]
pub struct WireSpec {
    pub protocol: Protocol,
    pub idempotent: Option<Ref>,
}
#[derive(Clone, Debug, Serialize)]
pub enum Protocol {
    Http {
        verb: Token,
        path: Token,
        status: Token,
        input: Option<Vec<Field>>,
    },
    Grpc(Token),
    Kafka(Box<Exchange>),
}
#[derive(Clone, Debug, Serialize)]
pub struct Exchange {
    pub bus: Token,
    pub request: Token,
    pub key: Ref,
    pub response: Token,
    pub response_key: Token,
    pub correlation: Ref,
    pub header: Token,
    pub delivery: Token,
}

#[derive(Clone, Debug)]
pub struct Binding {
    pub at: Token,
    pub protocol: String,
    pub route: String,
    pub inputs: Map<String, String>,
    pub guarantees: Map<String, String>,
    pub correlation_type: Option<Type>,
}
impl Binding {
    pub(crate) fn sequence_summary(&self, lang: Language) -> String {
        let mut parts = vec![format!("{} {}", self.protocol, self.route)];
        for (name, source) in &self.inputs {
            let description = if lang == Language::Ru {
                source.replacen(" default ", " по умолчанию ", 1)
            } else {
                source.clone()
            };
            parts.push(format!("{name} {} {description}", lang.pick("из", "from")));
        }
        for (key, value) in &self.guarantees {
            let ru = match key.as_str() {
                "idempotent by" => "идемпотентность по",
                "request key" => "ключ запроса",
                "response key header" => "заголовок ключа ответа",
                "correlate" => "корреляция",
                "delivery" => "доставка",
                _ => key,
            };
            parts.push(format!("{} {value}", lang.pick(ru, key)));
        }
        parts.join(", ")
    }

    pub fn summary(&self) -> String {
        let mut parts = vec![format!("{} {}", self.protocol, self.route)];
        parts.extend(
            self.inputs
                .iter()
                .map(|(name, src)| format!("{name} из {src}")),
        );
        parts.extend(self.guarantees.iter().map(|(k, v)| format!("{k} {v}")));
        parts.join(", ")
    }
}

impl Document {
    pub fn implementation_warnings(&self) -> Vec<Diagnostic> {
        let mut warnings = self.deployment_warnings();
        for (op, module) in &self.index.operation_modules {
            let name = &self.index.symbols[op];
            if let Some(p) = self.index.placements.get(module)
                && !self.index.implementations.contains_key(name)
            {
                warnings.push(Diagnostic {
                    code: "W406",
                    severity: "warning",
                    message: format!("В снимке нет implement {name}"),
                    pos: op.pos.clone(),
                    related: vec![p.at.pos.clone()],
                });
            }
        }
        for (name, b) in &self.index.transports {
            if b.protocol == "Kafka" {
                warnings.push(Diagnostic {
                    code: "W407",
                    severity: "warning",
                    message: format!("Для ответа Kafka {name} не описан отдельный обработчик"),
                    pos: b.at.pos.clone(),
                    related: vec![],
                });
            }
        }
        warnings.sort_by(|a, b| (&a.pos, a.code).cmp(&(&b.pos, b.code)));
        warnings
    }
}

pub(super) fn changes(old: &Document, new: &Document, out: &mut Vec<String>) {
    let a = &old.index.transports;
    let b = &new.index.transports;
    for name in a.keys().chain(b.keys()).collect::<Set<_>>() {
        let from = a.get(name);
        let to = b.get(name);
        let describe =
            |binding: Option<&Binding>| binding.map_or_else(|| "не задан".into(), Binding::summary);
        if let (Some(l), Some(r)) = (from, to)
            && l.protocol == r.protocol
            && l.route == r.route
            && l.inputs == r.inputs
            && l.guarantees == r.guarantees
            && l.correlation_type == r.correlation_type
        {
            continue;
        }
        out.push(format!(
            "Транспорт {name}    {} → {}",
            describe(from),
            describe(to)
        ));
        if from.is_some() && to.is_none() {
            out.push(
                "  Старый транспорт отсутствует в новом снимке. Проверить миграцию клиентов".into(),
            );
        }
        if let (Some(l), Some(r)) = (from, to) {
            if l.protocol != r.protocol || l.route != r.route || l.inputs != r.inputs {
                out.push("  Проверить миграцию клиентов со старого транспорта".into());
            }
            for key in l
                .guarantees
                .keys()
                .chain(r.guarantees.keys())
                .collect::<Set<_>>()
            {
                let before = l.guarantees.get(key);
                let after = r.guarantees.get(key);
                if before != after {
                    let show =
                        |v: Option<&String>| v.cloned().unwrap_or_else(|| "не задано".into());
                    out.push(format!(
                        "  Ревью {key}    {} → {}",
                        show(before),
                        show(after)
                    ));
                }
            }
        }
        let mut sites = Set::new();
        for d in [old, new] {
            for c in &d.index.calls {
                if d.index.symbols[&c.callee] == *name {
                    sites.insert(format!(
                        "  Потребитель    {} · {}",
                        d.index.symbols[&c.caller], c.at.pos
                    ));
                }
            }
        }
        out.extend(sites);
    }
}
