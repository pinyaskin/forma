//! Resolve package names before running the existing type checker. Only names
//! with global scope are qualified. Field paths and contract locals stay local.
use super::*;

fn qualify(package: &str, t: &mut Token) {
    t.text = format!("{package}.{t}");
}

fn declarations(unit: &Document) -> Vec<&Token> {
    let mut names = vec![];
    for n in unit.nodes() {
        match &n.kind {
            Input(fs) => names.extend(fs.iter().map(|f| &f.name)),
            Resource(_, members) => {
                names.push(&n.name);
                names.extend(members.iter().map(|m| &m.name));
            }
            Alias(..)
            | Entity(..)
            | Contract(..)
            | Let(_)
            | Enum(..)
            | Module(..)
            | Scenario(..)
            | Service { .. } => names.push(&n.name),
            _ => (),
        }
    }
    names
}

pub(super) fn link(project: &mut Project, mut units: Map<String, Document>) {
    let d = &mut project.document;
    let mut exports = Map::new();
    let mut values = Map::new();
    for (file, unit) in &units {
        let pkg = &project.files[file];
        for t in declarations(unit) {
            let mut target = t.clone();
            qualify(pkg, &mut target);
            exports.insert(target.text.clone(), target);
        }
        for n in unit.nodes() {
            match &n.kind {
                Let(_) => {
                    values.insert(format!("{pkg}.{}", n.name), file.clone());
                }
                Input(fs) => {
                    for f in fs {
                        values.insert(format!("{pkg}.{}", f.name), file.clone());
                    }
                }
                Alias(..) | Entity(..) | Enum(..) if analyze::primitive(n.name.s()) => {
                    d.report("E102", &n.name, "Имя встроенного типа", None)
                }
                _ => (),
            }
        }
    }
    let mut dependencies = Map::new();
    for (file, unit) in &mut units {
        let pkg = &project.files[file];
        let mut names = Names {
            pkg,
            ..Default::default()
        };
        for i in &unit.imports {
            if !project.versions.contains_key(i.package.s()) {
                d.report(
                    "E101",
                    &i.package,
                    format!("Неизвестный пакет {}", i.package),
                    None,
                );
                continue;
            }
            for t in &i.names {
                let key = format!("{}.{t}", i.package);
                let Some(target) = exports.get(&key) else {
                    d.report("E101", t, format!("Нет объявления {key}"), None);
                    continue;
                };
                if let Some(old) = exports
                    .get(&format!("{pkg}.{t}"))
                    .or_else(|| names.imports.get(t.s()).map(|(_, at)| *at))
                {
                    d.report("E102", t, format!("Конфликт импорта {t}"), Some(old));
                    continue;
                }
                names.imports.insert(t.s(), (i.package.s(), t));
                d.index.imports.insert(t.clone(), target.clone());
            }
        }
        for block in &mut unit.blocks {
            for n in &mut block.nodes {
                names.node(n);
            }
        }
        let deps: Set<String> = names
            .reads
            .iter()
            .filter_map(|s| values.get(s))
            .filter(|f| *f != file)
            .cloned()
            .collect();
        dependencies.insert(file.clone(), deps);
    }
    if !d.valid() {
        return;
    }
    // Schema references can be cyclic. Only computed values constrain evaluation order.
    d.source.clear();
    while !dependencies.is_empty() {
        let Some(file) = dependencies
            .iter()
            .find(|(_, deps)| deps.is_empty())
            .map(|(file, _)| file.clone())
        else {
            let unit = &units[dependencies.keys().next().unwrap()];
            d.report(
                "E102",
                &unit.nodes().next().unwrap().name,
                "Цикл вычислений между файлами",
                None,
            );
            return;
        };
        dependencies.remove(&file);
        for deps in dependencies.values_mut() {
            deps.remove(&file);
        }
        let unit = units.remove(&file).unwrap();
        d.annotations.extend(unit.annotations);
        for mut block in unit.blocks {
            block.start += d.source.len();
            block.end += d.source.len();
            d.blocks.push(block);
        }
        d.source.push_str(&unit.source);
        d.source.push('\n');
    }
    analyze::run(d);
}

#[derive(Default)]
struct Names<'a> {
    pkg: &'a str,
    imports: Map<&'a str, (&'a str, &'a Token)>,
    contract: bool,
    reads: Set<String>,
}
impl Names<'_> {
    fn global(&self, t: &mut Token) {
        qualify(self.imports.get(t.s()).map_or(self.pkg, |(p, _)| *p), t)
    }
    fn ty(&self, t: &mut Token) {
        if !analyze::primitive(t.s()) {
            self.global(t)
        }
    }
    fn fields(&self, fs: &mut [Field]) {
        for f in fs {
            self.ty(&mut f.ty)
        }
    }
    fn value(&mut self, r: &mut Ref) {
        if !self.contract {
            self.global(&mut r.root);
            self.reads.insert(r.root.text.clone());
        }
    }
    fn access(&mut self, a: &mut Access) {
        self.global(&mut a.table);
        self.value(&mut a.by);
    }
    fn expr(&mut self, e: &mut Expr) {
        use Expr::*;
        match e {
            Literal(_) | Variant(_) => (),
            Array(args) | Function(_, args, _) => {
                for e in args {
                    self.expr(e)
                }
            }
            Object(ty, fields) => {
                if let Some(t) = ty {
                    self.ty(t)
                }
                for f in fields {
                    self.expr(&mut f.value);
                    if let Some(e) = &mut f.condition {
                        self.expr(e)
                    }
                }
            }
            Value(r, _, other) | Filter(r, _, _, _, other) => {
                self.value(r);
                if let Some(r) = other {
                    self.value(r)
                }
            }
            Call(t, args, _) => {
                self.global(t);
                for r in args {
                    self.value(r)
                }
            }
            Select(a) => self.access(a),
        }
    }
    fn scenario(&mut self, steps: &mut [ScenarioStep]) {
        use ScenarioStep as S;
        for step in steps {
            match step {
                S::Draft(t) => self.global(&mut t.module),
                S::Invoke(_, t, args) => {
                    self.global(&mut t.module);
                    for e in args {
                        self.expr(e)
                    }
                }
                S::Let(_, e) => self.expr(e),
                S::Match(_, arms) => {
                    for (_, body) in arms {
                        self.scenario(body)
                    }
                }
            }
        }
    }
    fn node(&mut self, n: &mut Node) {
        let input = matches!(n.kind, Input(_));
        match &mut n.kind {
            Match(_, arms) => {
                for (_, steps) in arms {
                    for step in steps {
                        self.node(step)
                    }
                }
            }
            Transport(t, spec) => {
                self.global(&mut t.module);
                match &mut spec.protocol {
                    Protocol::Http {
                        input: Some(fs), ..
                    } => self.fields(fs),
                    Protocol::Kafka(k) => self.global(&mut k.bus),
                    _ => (),
                }
            }
            Implement(t, steps) => {
                self.global(&mut t.module);
                self.contract = true;
                for step in steps {
                    self.node(step)
                }
                self.contract = false;
            }
            Invoke(t, args) => {
                self.global(&mut t.module);
                for e in args {
                    self.expr(e)
                }
            }
            Return(e) => self.expr(e),
            Service { modules, .. } => {
                qualify(self.pkg, &mut n.name);
                for m in modules {
                    self.global(m)
                }
            }
            Enum(_) => qualify(self.pkg, &mut n.name),
            Module(ops) => {
                qualify(self.pkg, &mut n.name);
                for op in ops {
                    if let Some(sig) = &mut op.signature {
                        self.fields(&mut sig.input);
                        self.fields(&mut sig.output);
                    }
                }
            }
            Scenario(origin, steps) => {
                qualify(self.pkg, &mut n.name);
                if let Some(t) = origin {
                    self.global(&mut t.module)
                }
                self.contract = true;
                self.scenario(steps);
                self.contract = false;
            }
            Alias(t, ..) => {
                qualify(self.pkg, &mut n.name);
                self.ty(t)
            }
            Entity(fs) | Table(fs) | Input(fs) => {
                qualify(self.pkg, &mut n.name);
                self.fields(fs);
                if input {
                    for f in fs {
                        qualify(self.pkg, &mut f.name)
                    }
                }
            }
            Resource(_, ms) => {
                qualify(self.pkg, &mut n.name);
                for m in ms {
                    self.node(m)
                }
            }
            Endpoint(_, _, fs, out) => {
                qualify(self.pkg, &mut n.name);
                self.fields(fs);
                self.fields(out)
            }
            Contract(_, _, fs, steps) => {
                qualify(self.pkg, &mut n.name);
                self.fields(fs);
                self.contract = true;
                for step in steps {
                    self.node(step)
                }
                self.contract = false;
            }
            Let(e) => {
                if !self.contract {
                    qualify(self.pkg, &mut n.name)
                }
                self.expr(e)
            }
            Json(e) => self.expr(e),
            Update(a, r) => {
                self.access(a);
                self.value(r)
            }
            Remove(a, b) => {
                self.value(a);
                self.value(b)
            }
            Loop(r, steps) => {
                self.value(r);
                if !self.contract {
                    qualify(self.pkg, &mut n.name)
                }
                for step in steps {
                    self.node(step)
                }
            }
            Branch(r, steps) => {
                if let Some(r) = r {
                    self.value(r)
                }
                for step in steps {
                    self.node(step)
                }
            }
            When(e, steps) => {
                self.expr(e);
                for step in steps {
                    self.node(step)
                }
            }
            Response(_, body, headers) => {
                for e in [body, headers].into_iter().flatten() {
                    self.expr(e)
                }
            }
            Add(r, e) => {
                self.value(r);
                self.expr(e)
            }
        }
    }
}
