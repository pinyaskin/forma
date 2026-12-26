use super::*;

fn key_text(r: &Ref) -> String {
    r.to_string().trim_start_matches(':').to_owned()
}

impl<'a> Analyzer<'a, '_> {
    pub(super) fn implement(&mut self, n: &'a Node, t: &Target, steps: &'a [Node]) {
        let Some(op) = self.target(&n.name, t) else {
            return;
        };
        let old = self
            .d
            .index
            .implementations
            .insert(t.to_string(), t.operation.clone());
        self.d.unique(&t.operation, old.as_ref());
        let Some(sig) = &op.signature else {
            self.d.report(
                "E201",
                &t.operation,
                format!("Для implement {t} нужна сигнатура"),
                Some(&op.name),
            );
            return;
        };
        let outer = std::mem::take(&mut self.scope);
        let facts = std::mem::take(&mut self.facts);
        self.scope.contract = Some(n);
        self.scope.operation = Some(op);
        for f in &sig.input {
            self.scope.names.insert(f.name.s(), (&f.name, false));
        }
        let returned = self.body(steps, None);
        if !returned && !sig.output.is_empty() {
            self.d.report(
                "E202",
                &t.operation,
                format!("Не все пути {t} возвращают результат"),
                Some(&op.name),
            );
        }
        self.scope = outer;
        self.facts = facts;
    }

    pub(super) fn body(&mut self, steps: &'a [Node], parent: Option<&Token>) -> bool {
        fn terminates(n: &Node) -> bool {
            match &n.kind {
                Return(_) => true,
                Match(_, arms) => {
                    !arms.is_empty() && arms.iter().all(|(_, steps)| steps.iter().any(terminates))
                }
                _ => false,
            }
        }
        // A conditional or a loop can always be skipped.
        let mut returned = false;
        for step in steps {
            if returned {
                self.d.report(
                    "E202",
                    &step.name,
                    "Недостижимая инструкция после return",
                    None,
                );
            }
            if let Some(o) = parent {
                self.d.index.connect(o, &step.name);
            }
            self.step(step);
            returned |= terminates(step);
        }

        returned
    }

    fn scalar(&self, ty: &Type) -> bool {
        ty.depth == 0 && ty.base != "?" && !self.schema.entities.contains_key(&ty.base)
    }

    fn key(&mut self, owner: &Token, sig: &Signature, r: &Ref) -> Type {
        let Some(field) = sig.input.iter().find(|f| f.name.text == r.root.text) else {
            return self.d.unknown(&r.root, "ключ входа");
        };
        self.d.index.bind(&r.root, &field.name, owner);
        let mut ty = self.d.types[&field.name].clone();
        for part in &r.path {
            let Some(&entity) = self.schema.entities.get(&ty.base).filter(|_| ty.depth == 0) else {
                return self.d.unknown(part, "поле ключа");
            };
            ty = self.field(owner, entity, part);
        }
        if ty.base != "?" && !self.scalar(&ty) {
            self.d.report(
                "E201",
                r.path.last().unwrap_or(&r.root),
                "Ключ должен указывать на скалярное поле входа",
                Some(&field.name),
            );
        }
        ty
    }

    pub(super) fn bind_transport(&mut self, n: &'a Node, t: &Target, spec: &'a WireSpec) {
        let Some(op) = self.target(&n.name, t) else {
            return;
        };
        let key = t.to_string();
        if let Some(prior) = self.d.index.transports.get(&key) {
            let prior = prior.at.clone();
            self.d.report(
                "E102",
                &t.operation,
                format!("Повторный контракт {t}"),
                Some(&prior),
            );
            return;
        }
        let Some(sig) = &op.signature else {
            self.d.report(
                "E201",
                &t.operation,
                format!("Для contract {t} нужна сигнатура"),
                Some(&op.name),
            );
            return;
        };
        let mut guarantees = Map::new();
        let mut correlation_type = None;
        let mut inputs = Map::new();
        let owner = &n.name;
        if let Some(r) = &spec.idempotent {
            self.key(owner, sig, r);
            guarantees.insert("idempotent by".into(), key_text(r));
        }
        let (protocol, route) = match &spec.protocol {
            Protocol::Http {
                verb,
                path,
                status,
                input,
            } => {
                let code = status.s().parse::<u16>().unwrap_or(0);
                if !(100..=599).contains(&code) || code == 204 && !sig.output.is_empty() {
                    self.d.report(
                        "E202",
                        status,
                        if code == 204 {
                            "HTTP 204 запрещает непустой output"
                        } else {
                            "HTTP-статус вне диапазона 100–599"
                        },
                        Some(&op.name),
                    );
                }
                inputs =
                    self.http_inputs(owner, sig, verb, path, input.as_deref().unwrap_or_default());
                ("HTTP", format!("{verb} {} → {status}", path.decoded()))
            }
            Protocol::Grpc(path) => {
                let rpc = path.decoded();
                if !rpc.starts_with('/')
                    || rpc.split('/').count() != 3
                    || rpc.split('/').skip(1).any(str::is_empty)
                {
                    self.d.report(
                        "E202",
                        path,
                        "Ожидался путь unary gRPC /Service/Method",
                        None,
                    );
                }
                ("gRPC", rpc)
            }
            Protocol::Kafka(k) => {
                if let Some(bus) = self.schema.brokers.get(k.bus.s()) {
                    self.d.index.bind(&k.bus, bus, owner);
                } else {
                    self.d.unknown(&k.bus, "ресурс kafka");
                }
                self.key(owner, sig, &k.key);
                let ty = self.key(owner, sig, &k.correlation);
                if k.response_key.decoded() != k.header.decoded() {
                    self.d.report(
                        "E202",
                        &k.response_key,
                        "Ключ ответа должен совпадать с заголовком корреляции",
                        Some(&k.header),
                    );
                }
                for token in [&k.request, &k.response, &k.header] {
                    if token.decoded().trim().is_empty() {
                        self.d
                            .report("E202", token, "Пустое имя топика или заголовка", None)
                    }
                }
                guarantees.insert("request key".into(), key_text(&k.key));
                guarantees.insert("response key header".into(), k.response_key.decoded());
                guarantees.insert(
                    "correlate".into(),
                    format!(
                        "{} → {} ({ty})",
                        key_text(&k.correlation),
                        k.header.decoded()
                    ),
                );
                guarantees.insert("delivery".into(), k.delivery.text.clone());
                correlation_type = Some(ty);
                (
                    "Kafka",
                    format!(
                        "{} · {} → {}",
                        k.bus,
                        k.request.decoded(),
                        k.response.decoded()
                    ),
                )
            }
        };
        self.d.index.transports.insert(
            key,
            Binding {
                at: t.operation.clone(),
                protocol: protocol.into(),
                route,
                inputs,
                guarantees,
                correlation_type,
            },
        );
    }

    fn http_inputs(
        &mut self,
        owner: &Token,
        sig: &Signature,
        verb: &Token,
        path: &Token,
        overrides: &[Field],
    ) -> Map<String, String> {
        let mut result = Map::new();
        let route = path.decoded();
        let mut params = Set::new();
        let mut rest = route.as_str();
        while let Some((prefix, tail)) = rest.split_once('{') {
            let Some((name, suffix)) = tail.split_once('}') else {
                self.d
                    .report("E202", path, "Незакрытый параметр маршрута", None);
                break;
            };
            if prefix.contains('}') || !sig.input.iter().any(|f| f.name.s() == name) {
                self.d.report(
                    "E101",
                    path,
                    format!("Неизвестный параметр маршрута {name}"),
                    None,
                );
            }
            params.insert(name);
            rest = suffix;
        }
        if rest.contains('}') {
            self.d
                .report("E202", path, "Лишняя скобка в маршруте", None)
        }
        let mut mapping = Map::new();
        for f in overrides {
            self.d
                .unique(&f.name, mapping.insert(f.name.s(), f).map(|x| &x.name));
            let Some(orig) = sig.input.iter().find(|o| o.name.text == f.name.text) else {
                self.d.unknown(&f.name, "поле входа операции");
                continue;
            };
            self.d.index.bind(&f.name, &orig.name, owner);
            let ty = self.schema.ty(self.d, owner, &f.ty, f.depth);
            let want = &self.d.types[&orig.name];
            if &ty != want || f.optional != orig.optional {
                self.d.report(
                    "E201",
                    &f.ty,
                    format!(
                        "Поле {} должно совпадать с входом операции ({want})",
                        f.name
                    ),
                    Some(&orig.name),
                );
            }
            for group in f.sources.split(|t| t.s() == "or") {
                if let Some(src) = group.first() {
                    let named = matches!(src.s(), "header" | "cookie");
                    if named != (group.len() == 2)
                        || group.get(1).is_some_and(|v| v.decoded().trim().is_empty())
                    {
                        self.d.report("E202",src,"Имя источника обязательно для header и cookie и недопустимо для остальных источников",None);
                    }
                }
            }
            if let Some(v) = &f.default {
                self.schema.literal(self.d, v, &ty)
            }
        }
        for field in &sig.input {
            let name = field.name.s();
            let param = params.contains(name);
            let scalar = self.scalar(&self.d.types[&field.name]);
            let mapped = mapping.get(name).copied().unwrap_or(field);
            let src = if mapped.sources.is_empty() {
                if param {
                    "path".to_owned()
                } else if verb.s() == "POST" {
                    "body".to_owned()
                } else {
                    "query".to_owned()
                }
            } else {
                mapped
                    .sources
                    .iter()
                    .map(Token::s)
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            let has_source = |kind: &str| {
                if mapped.sources.is_empty() {
                    src == kind
                } else {
                    mapped.sources.iter().any(|s| s.s() == kind)
                }
            };
            if param != has_source("path") {
                self.d.report(
                    "E202",
                    path,
                    format!("Источник path не соответствует маршруту для {name}"),
                    Some(&mapped.name),
                );
            }
            if !scalar && (has_source("path") || has_source("query")) {
                self.d.report(
                    "E201",
                    path,
                    format!("Для {name} нужен скалярный тип или явный источник input"),
                    Some(&mapped.name),
                );
            }
            let description = if let Some(v) = &mapped.default {
                format!("{src} default {v}")
            } else {
                src
            };
            result.insert(name.to_owned(), description);
        }
        result
    }
}
