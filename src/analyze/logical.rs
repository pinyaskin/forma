use super::*;

impl<'a> Schema<'a> {
    pub(super) fn operations(&mut self, d: &mut Document, module: &'a Token, ops: &'a [Operation]) {
        for op in ops {
            d.index
                .operation_modules
                .insert(op.name.clone(), module.text.clone());
            let key = format!("{module}.{}", op.name);
            let old = self.operations.insert(key.clone(), op);
            d.unique(&op.name, old.map(|o| &o.name));
            d.index.symbols.insert(op.name.clone(), key.clone());
            d.index.connect(&op.name, module);
            if let Some(sig) = &op.signature {
                self.entities
                    .insert(format!("@{key}"), (&op.name, &sig.output));
            } else {
                d.report("W401", &op.name, format!("Не задана сигнатура {key}"), None);
            }
        }
    }
}

impl<'a> Analyzer<'a, '_> {
    fn target(&mut self, owner: &Token, t: &Target) -> Option<&'a Operation> {
        let Some(module) = self.schema.modules.get(t.module.s()) else {
            self.d.unknown(&t.module, "модуль");
            return None;
        };
        self.d.index.bind(&t.module, module, owner);
        let Some(&op) = self.schema.operations.get(&t.to_string()) else {
            self.d.unknown(&t.operation, "операция");
            return None;
        };
        self.d.index.bind(&t.operation, &op.name, owner);
        Some(op)
    }

    pub(super) fn scenario(
        &mut self,
        n: &'a Node,
        origin: Option<&Target>,
        steps: &'a [ScenarioStep],
    ) {
        let outer = std::mem::take(&mut self.scope);
        self.scope.contract = Some(n);
        let mut caller = &n.name;
        if let Some(t) = origin
            && let Some(op) = self.target(&n.name, t)
        {
            caller = &op.name;
            self.d.index.origins.insert(n.name.clone(), caller.clone());
            if let Some(sig) = &op.signature {
                // Keep the original operation input as the reference target.
                for f in &sig.input {
                    self.scope.names.insert(f.name.s(), (&f.name, false));
                }
            }
        }
        self.steps(&n.name, caller, steps);
        self.scope = outer;
    }

    fn steps(&mut self, scenario: &Token, caller: &Token, steps: &'a [ScenarioStep]) {
        use ScenarioStep as S;
        for step in steps {
            match step {
                S::Match(r, arms) => {
                    let ty = self.reference(scenario, r);
                    if ty.base == "?" {
                        continue;
                    }
                    let Some(Node {
                        kind: Enum(variants),
                        name,
                    }) = self
                        .schema
                        .decl
                        .get(self.schema.base(&ty))
                        .copied()
                        .filter(|_| ty.depth == 0)
                    else {
                        self.d.report(
                            "E201",
                            r.path.last().unwrap_or(&r.root),
                            format!("Для match нужен enum, получен {ty}"),
                            None,
                        );
                        continue;
                    };
                    let mut seen = Map::new();
                    for (v, body) in arms {
                        if let Some(target) = variants.iter().find(|k| k.text == v.text) {
                            self.d.unique(v, seen.insert(v.s(), v));
                            self.d.index.bind(v, target, scenario);
                        } else {
                            self.d.report(
                                "E101",
                                v,
                                format!("Нет варианта {name}.{v}"),
                                Some(name),
                            );
                        }
                        let outer = self.scope.clone();
                        self.steps(scenario, caller, body);
                        self.scope = outer;
                    }
                    for v in variants {
                        if !seen.contains_key(v.s()) {
                            self.d.report(
                                "E202",
                                r.path.last().unwrap_or(&r.root),
                                format!("В match пропущен вариант {name}.{v}"),
                                Some(v),
                            );
                        }
                    }
                }
                S::Let(t, e) => {
                    let ty = self.expr(t, e);
                    self.d.types.insert(t.clone(), ty);
                    self.declare(t, true, false);
                }
                S::Draft(t) | S::Invoke(_, t, _) => {
                    let Some(op) = self.target(scenario, t) else {
                        continue;
                    };
                    self.d.index.connect(&op.name, caller);
                    self.d.index.calls.push(CallSite {
                        caller: caller.clone(),
                        callee: op.name.clone(),
                        scenario: scenario.clone(),
                        at: t.module.clone(),
                        operation: t.operation.clone(),
                    });
                    if let S::Invoke(binding, _, args) = step {
                        let ty = if let Some(sig) = &op.signature {
                            if args.len() != sig.input.len() {
                                self.d.report(
                                    "E202",
                                    &t.operation,
                                    format!(
                                        "{t}: ожидалось аргументов {}, получено {}",
                                        sig.input.len(),
                                        args.len()
                                    ),
                                    Some(&op.name),
                                );
                            }
                            for (i, arg) in args.iter().enumerate() {
                                let expected =
                                    sig.input.get(i).map(|f| self.d.types[&f.name].clone());
                                let site = match arg {
                                    Expr::Value(r, ..) => r.path.last().unwrap_or(&r.root),
                                    Expr::Literal(v) => v,
                                    _ => binding,
                                };
                                self.value(site, arg, expected.as_ref());
                                self.d.index.connect(site, binding);
                            }
                            Type::new(&format!("@{t}"), 0)
                        } else {
                            self.d.report(
                                "E201",
                                &t.operation,
                                format!("Для вызова {t} нужна сигнатура. Используйте call {t}"),
                                Some(&op.name),
                            );
                            Type::error()
                        };
                        self.d.index.connect(&op.name, binding);
                        self.d.types.insert(binding.clone(), ty);
                        self.declare(binding, true, false);
                    } else {
                        self.d.report(
                            "W402",
                            &t.module,
                            format!("Черновой вызов {t} без проверки аргументов"),
                            Some(&op.name),
                        );
                    }
                }
            }
        }
    }
}
