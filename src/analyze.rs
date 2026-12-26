use super::*;
mod bindings;
mod logical;
mod rules;
mod values;
use rules::*;

impl Type {
    pub(super) fn new(s: &str, depth: usize) -> Self {
        Self {
            base: s.into(),
            depth,
        }
    }
    fn error() -> Self {
        Self::new("?", 0)
    }
    fn item(mut self) -> Self {
        if self.depth == 0 {
            return Self::error();
        }
        self.depth -= 1;
        self
    }
    fn list(mut self, n: usize) -> Self {
        if self.base != "?" {
            self.depth += n
        }
        self
    }
}
impl Document {
    fn unique(&mut self, t: &Token, old: Option<&Token>) {
        if old.is_some() {
            self.report(
                "E102",
                t,
                format!("Повторное объявление или затенение {t}"),
                old,
            )
        }
    }
    fn unknown(&mut self, t: &Token, what: &str) -> Type {
        self.report("E101", t, format!("Неизвестное имя ({what}) {t}"), None);
        Type::error()
    }
    fn mismatch(&mut self, t: &Token, expected: impl Display, actual: impl Display) {
        let expected = expected.to_string();
        let actual = actual.to_string();
        if expected != "?" && actual != "?" && expected != actual {
            self.report(
                "E201",
                t,
                format!("Ожидался тип {expected}, получен {actual}"),
                None,
            )
        }
    }
}
pub(super) fn primitive(s: &str) -> bool {
    matches!(
        s,
        "long" | "decimal" | "bool" | "string" | "date" | "datetime"
    )
}
#[derive(Default)]
struct Schema<'a> {
    brokers: Map<&'a str, &'a Token>,
    modules: Map<&'a str, &'a Token>,
    operations: Map<String, &'a Operation>,
    decl: Map<&'a str, &'a Node>,
    resolving: Set<String>,
    bases: Map<String, String>,
    entities: Map<String, (&'a Token, &'a [Field])>,
    tables: Map<&'a str, (&'a Token, &'a [Field])>,
    methods: Map<&'a str, (&'a Token, &'a [Field])>,
}
impl<'a> Schema<'a> {
    fn prepare(&mut self, d: &mut Document, nodes: &[&'a Node]) {
        let mut names = Map::new();
        for &n in nodes {
            if let Transport(t, _) | Implement(t, _) = &n.kind {
                d.index
                    .symbols
                    .insert(n.name.clone(), format!("{} {t}", n.name));
                continue;
            }
            if matches!(n.kind, Let(_) | Loop(..) | Add(..) | Json(..)) {
                continue;
            }
            let t = &n.name;
            d.index.symbols.insert(t.clone(), t.text.clone());
            if matches!(n.kind, Alias(..) | Entity(..) | Enum(..)) {
                d.unique(t, self.decl.insert(t.s(), n).map(|n| &n.name));
                if primitive(t.s()) {
                    d.report("E102", t, format!("Встроенный тип {t}"), None)
                }
                if let Entity(fs) = &n.kind {
                    self.entities.insert(t.text.clone(), (t, fs));
                }
            } else {
                d.unique(t, names.insert(t.s(), t));
                if let Module(ops) = &n.kind {
                    self.modules.insert(t.s(), t);
                    self.operations(d, t, ops);
                }
                if let Resource(kind, members) = &n.kind {
                    if kind.s() == "kafka" {
                        self.brokers.insert(t.s(), t);
                    }
                    for m in members {
                        let k = &m.name;
                        d.unique(k, names.insert(k.s(), k));
                        d.index.symbols.insert(k.clone(), k.text.clone());
                        d.index.connect(k, t);
                        match &m.kind {
                            Table(fs) => {
                                self.tables.insert(k.s(), (k, fs));
                            }
                            Endpoint(_, _, input, output) => {
                                self.methods.insert(k.s(), (k, input));
                                self.entities.insert(format!("@{k}"), (k, output));
                            }
                            _ => unreachable!(),
                        }
                    }
                }
            }
        }
        for &n in nodes {
            if matches!(n.kind, Alias(..) | Entity(..) | Enum(..)) {
                self.resolve(d, n);
            }
        }
        for &n in nodes {
            match &n.kind {
                Service { owners, modules } => d.place(&n.name, owners, modules, &self.modules),
                Module(ops) => {
                    for op in ops {
                        if let Some(sig) = &op.signature {
                            self.signature(d, &op.name, sig.view(), "output.");
                        }
                    }
                }
                Input(fs) => self.fields(d, &n.name, fs, ""),
                Contract(..) => self.signature(d, &n.name, n.signature().unwrap(), ""),
                Resource(_, members) => {
                    for m in members {
                        match &m.kind {
                            Table(fs) => {
                                self.fields(d, &m.name, fs, "");
                                let keys: Vec<_> =
                                    fs.iter().filter(|f| f.pk).map(|f| &f.name).collect();
                                if keys.len() != 1 {
                                    d.report(
                                        "E202",
                                        keys.get(1).unwrap_or(&&m.name),
                                        "Нужен один первичный ключ",
                                        keys.first().copied(),
                                    )
                                }
                            }
                            Endpoint(..) => {
                                self.signature(d, &m.name, m.signature().unwrap(), "response.")
                            }
                            _ => unreachable!(),
                        }
                    }
                }
                _ => (),
            }
        }
    }
    fn base<'b>(&'b self, t: &'b Type) -> &'b str {
        self.bases.get(&t.base).unwrap_or(&t.base)
    }
    fn resolve(&mut self, d: &mut Document, n: &Node) -> Type {
        let t = &n.name;
        if let Some(ty) = d.types.get(t) {
            return ty.clone();
        }
        self.resolving.insert(t.text.clone());
        let ty = match &n.kind {
            Enum(variants) => {
                let mut seen = Map::new();
                for v in variants {
                    d.unique(v, seen.insert(v.s(), v));
                    d.index.symbols.insert(v.clone(), format!("{t}.{v}"));
                    d.index.connect(v, t);
                }
                Type::new(t.s(), 0)
            }
            Alias(at, depth, limit) => {
                let target = self.ty(d, t, at, *depth);
                let base = self.base(&target).to_owned();
                let max = limit.as_ref().and_then(|v| v.s().parse::<i32>().ok());
                if let Some(v) = limit
                    && (target.depth != 0 || base != "string" || max.unwrap_or(0) <= 0)
                {
                    d.report(
                        "E202",
                        v,
                        "length требует строку и положительный предел",
                        None,
                    )
                }
                if let Some(size) = max
                    .into_iter()
                    .chain(d.limits.get(&target.base).copied())
                    .min()
                {
                    d.limits.insert(t.text.clone(), size);
                }
                self.bases.insert(t.text.clone(), base);
                if target.depth > 0
                    || self.entities.contains_key(&target.base)
                    || target.base == "?"
                {
                    target
                } else {
                    Type::new(t.s(), 0)
                }
            }
            Entity(fs) => {
                self.fields(d, t, fs, "");
                Type::new(t.s(), 0)
            }
            _ => unreachable!(),
        };
        self.resolving.remove(t.s());
        d.types.insert(t.clone(), ty.clone());
        ty
    }
    fn ty(&mut self, d: &mut Document, owner: &Token, t: &Token, depth: usize) -> Type {
        if primitive(t.s()) {
            return Type::new(t.s(), depth);
        }
        let Some(&n) = self.decl.get(t.s()) else {
            return d.unknown(t, "тип");
        };
        d.index.bind(t, &n.name, owner);
        d.index.type_uses.insert(t.clone());
        if self.resolving.contains(t.s()) {
            d.report("E102", t, format!("Цикл типов через {t}"), Some(&n.name));
            return Type::error();
        }
        self.resolve(d, n).list(depth)
    }
    fn signature(&mut self, d: &mut Document, owner: &Token, sig: SignatureView<'_>, prefix: &str) {
        match sig.output {
            ResultSpec::Fields(output) => {
                self.fields(d, owner, sig.input, "input.");
                self.fields(d, owner, output, prefix);
            }
            ResultSpec::Computed(_) => self.fields(d, owner, sig.input, ""),
        }
    }
    fn fields(&mut self, d: &mut Document, owner: &Token, fs: &[Field], prefix: &str) {
        let mut seen = Map::new();
        let mut wire = Map::new();
        for f in fs {
            let t = &f.name;
            if let Some(j) = &f.json {
                d.wire_names.insert(t.clone(), j.decoded());
            }
            let key = f
                .json
                .as_ref()
                .map_or_else(|| t.text.clone(), Token::decoded);
            if let Some(old) = wire.insert(key, t)
                && old.text != t.text
            {
                d.report("E102", t, "Повтор имени JSON", Some(old))
            }
            d.unique(t, seen.get(t.s()).copied());
            seen.entry(t.s()).or_insert(t);
            let parent = d.index.symbols.get(owner).map_or(owner.s(), String::as_str);
            d.index
                .symbols
                .insert(t.clone(), format!("{parent}.{prefix}{t}"));
            d.index.connect(t, owner);
            let ty = self.ty(d, t, &f.ty, f.depth);
            if let Some(default) = &f.default {
                self.literal(d, default, &ty)
            }
            if let Some(w) = &f.width {
                if ty.depth != 0 || self.base(&ty) != "string" {
                    d.mismatch(t, "string", &ty)
                }
                if w.s().parse::<i32>().unwrap_or(0) < *d.limits.get(&ty.base).unwrap_or(&1) {
                    d.report(
                        "E202",
                        w,
                        format!("Недостаточная длина varchar для {ty}"),
                        self.decl.get(ty.base.as_str()).map(|n| &n.name),
                    )
                }
            }
            d.types.insert(t.clone(), ty);
        }
    }
    fn literal(&self, d: &mut Document, t: &Token, ty: &Type) {
        let s = t.s();
        let kind = if s.starts_with('"') {
            "string"
        } else if matches!(s, "true" | "false") {
            "bool"
        } else if s.contains('.') {
            "decimal"
        } else {
            "long"
        };
        let base = self.base(ty);
        if ty.depth != 0 || base != kind && !(base == "decimal" && kind == "long") {
            d.mismatch(t, ty, kind)
        } else if base == "long" && s.parse::<i64>().is_err() {
            d.report("E202", t, "Переполнение long", None)
        } else if base == "string"
            && d.limits
                .get(&ty.base)
                .is_some_and(|n| t.decoded().chars().count() as i64 > i64::from(*n))
        {
            d.report(
                "E202",
                t,
                format!("Превышена длина {ty}"),
                self.decl.get(ty.base.as_str()).map(|n| &n.name),
            )
        }
    }
}
#[derive(Default, Clone)]
struct Scope<'a> {
    operation: Option<&'a Operation>,
    contract: Option<&'a Node>,
    names: Map<&'a str, (&'a Token, bool)>,
    guards: Vec<Ref>,
    iterating: Set<String>,
    item: Option<&'a Token>,
}
struct Analyzer<'a, 'd> {
    d: &'d mut Document,
    schema: Schema<'a>,
    scope: Scope<'a>,
    facts: Map<Token, Facts>,
    writes: Writes,
    shapes: Map<String, Vec<Token>>,
}
pub(super) fn run(d: &mut Document) {
    let blocks = std::mem::take(&mut d.blocks);
    let nodes: Vec<_> = blocks.iter().flat_map(|b| &b.nodes).collect();
    let mut schema = Schema::default();
    schema.prepare(d, &nodes);
    let mut a = Analyzer {
        d,
        schema,
        scope: Scope::default(),
        facts: Map::new(),
        writes: Writes::default(),
        shapes: Map::new(),
    };
    for n in &nodes {
        if let Transport(t, spec) = &n.kind {
            a.bind_transport(n, t, spec)
        }
    }
    for n in nodes {
        match &n.kind {
            Implement(t, steps) => a.implement(n, t, steps),
            Scenario(origin, steps) => a.scenario(n, origin.as_ref(), steps),
            Input(fs) => a.inputs(fs),
            Let(_) | Loop(..) | Add(..) | Json(..) => a.step(n),
            Contract(_, _, fs, steps) => {
                let outer = std::mem::take(&mut a.scope);
                let facts = std::mem::take(&mut a.facts);
                a.scope.contract = Some(n);
                a.inputs(fs);
                for step in steps {
                    a.step(step)
                }
                a.facts = facts;
                a.scope = outer;
            }
            _ => (),
        }
    }
    if d.valid()
        && blocks
            .iter()
            .flat_map(|b| &b.nodes)
            .any(|n| matches!(n.kind, Json(_)))
    {
        example::run(d, &blocks)
    }
    d.blocks = blocks;
}
impl<'a> Analyzer<'a, '_> {
    fn inputs(&mut self, fs: &'a [Field]) {
        for f in fs {
            self.declare(&f.name, false, true)
        }
    }
    fn declare(&mut self, t: &'a Token, local: bool, input: bool) {
        if !input {
            self.d.unique(t, self.scope.names.get(t.s()).map(|p| p.0))
        }
        self.scope.names.entry(t.s()).or_insert((t, local));
        let name = self.scope.contract.map_or_else(
            || t.text.clone(),
            |c| format!("{}.{t}", self.d.index.symbols[&c.name]),
        );
        self.d.index.symbols.insert(t.clone(), name);
    }
    fn field(&mut self, o: &Token, (name, fs): (&Token, &[Field]), t: &Token) -> Type {
        let Some(f) = fs.iter().find(|f| f.name.text == t.text) else {
            return self.d.unknown(t, &format!("поле {name}"));
        };
        self.d.index.bind(t, &f.name, o);
        self.d.types[&f.name].clone()
    }
    fn project(&mut self, o: &Token, mut ty: Type, path: &[Token]) -> Type {
        for t in path {
            if ty.base == "?" {
                break;
            }
            let flatten = t.s() == "flatten";
            if flatten && ty.depth >= 2 {
                ty = ty.item()
            } else if let Some(&g) = self.schema.entities.get(&ty.base)
                && (!flatten || g.1.iter().any(|f| f.name.s() == "flatten"))
            {
                ty = self.field(o, g, t).list(ty.depth)
            } else if let Some(fields) = self.shapes.get(&ty.base) {
                let Some(field) = fields.iter().find(|f| f.text == t.text) else {
                    return self.d.unknown(t, "поле объекта");
                };
                self.d.index.bind(t, field, o);
                ty = self.d.types[field].clone().list(ty.depth);
            } else if flatten {
                self.d.mismatch(t, "list[list[T]]", ty);
                return Type::error();
            } else {
                return self.d.unknown(t, &format!("поле {ty}"));
            }
        }
        ty
    }
    fn reference(&mut self, o: &Token, r: &Ref) -> Type {
        let Some(&(t, _)) = self.scope.names.get(r.root.s()) else {
            return self.d.unknown(&r.root, "значение");
        };
        self.d.index.bind(&r.root, t, o);
        self.project(o, self.d.types[t].clone(), &r.path)
    }
    fn access(&mut self, o: &Token, a: &Access, value: Option<&Ref>) -> Type {
        let key = self.reference(o, &a.by);
        let val = value.map(|r| (r, self.reference(o, r)));
        let Some(&g) = self.schema.tables.get(a.table.s()) else {
            return self.d.unknown(&a.table, "таблица");
        };
        self.d.index.bind(&a.table, g.0, o);
        let col = self.field(o, g, &a.column);
        let pk = self.field(o, g, &a.key);
        let mut keys = g.1.iter().filter(|f| f.pk);
        let primary = keys.next().filter(|_| keys.next().is_none());
        if primary.is_none_or(|f| f.name.text != a.key.text) {
            self.d.report(
                "E202",
                &a.key,
                "Условие должно использовать первичный ключ",
                primary.map(|f| &f.name),
            )
        }
        self.d.mismatch(&a.by.root, pk, key);
        if let Some((r, v)) = val {
            self.d.mismatch(&r.root, &col, v)
        }
        self.writes.access(self.d, &self.scope, a, value.map(|_| o));
        col
    }
    fn collection(&mut self, t: &Token, ty: &Type, entity: bool) -> bool {
        if entity
            && (ty.depth != 1
                || !self.schema.entities.contains_key(&ty.base)
                    && !self.shapes.contains_key(&ty.base))
        {
            self.d.mismatch(t, "list[сущность]", ty);
            false
        } else if ty.depth == 0 {
            self.d.mismatch(t, "list[T]", ty);
            false
        } else {
            true
        }
    }
    fn inherited(&self, r: &Ref) -> Facts {
        if r.path.is_empty()
            && let Some((t, _)) = self.scope.names.get(r.root.s())
        {
            return self.facts.get(t).cloned().unwrap_or_default();
        }
        Facts::new()
    }
    fn expr(&mut self, o: &Token, e: &Expr) -> Type {
        match e {
            Expr::Variant(_)
            | Expr::Literal(_)
            | Expr::Object(..)
            | Expr::Function(..)
            | Expr::Array(_) => self.value(o, e, None),
            Expr::Select(a) => self.access(o, a, None),
            Expr::Call(t, args, path) => {
                let types: Vec<_> = args.iter().map(|r| self.reference(o, r)).collect();
                let Some(&(name, fs)) = self.schema.methods.get(t.s()) else {
                    return self.d.unknown(t, "метод");
                };
                self.d.index.bind(t, name, o);
                if fs.len() != args.len() {
                    self.d.report(
                        "E202",
                        t,
                        format!("Ожидалось аргументов {}, получено {}", fs.len(), args.len()),
                        Some(name),
                    )
                }
                for ((r, ty), f) in args.iter().zip(types).zip(fs) {
                    self.d.mismatch(&r.root, self.d.types[&f.name].clone(), ty)
                }
                self.project(o, Type::new(&format!("@{name}"), 0), path)
            }
            Expr::Filter(r, f, op, values, other) => {
                let ty = self.reference(o, r);
                let rhs = other.as_ref().map(|v| (v, self.reference(o, v)));
                if self.collection(&r.root, &ty, true) {
                    let expected = self.project(o, ty.clone().item(), std::slice::from_ref(f));
                    if let Some((v, got)) = rhs {
                        let required = expected.clone().list(usize::from(op.s() == "in"));
                        if !self.compatible(&required, &got) {
                            self.d.mismatch(&v.root, &required, got)
                        }
                    }
                    for v in values {
                        self.schema.literal(self.d, v, &expected)
                    }
                    if expected.base != "?" {
                        let mut facts = self.inherited(r);
                        restrict(self.d, &mut facts, f, op, values);
                        self.facts.insert(o.clone(), facts);
                    }
                }
                ty
            }
            Expr::Value(r, op, right) => {
                let ty = self.reference(o, r);
                if let Some(v) = right {
                    let rhs = self.reference(o, v);
                    self.d.mismatch(&v.root, &ty, rhs)
                }
                let numeric = matches!(ty.base.as_str(), "long" | "decimal");
                match op.as_ref().map(Token::s) {
                    None => {
                        self.facts.insert(o.clone(), self.inherited(r));
                    }
                    Some("except") => {
                        self.collection(&r.root, &ty, false);
                    }
                    Some("sum") => {
                        if ty.depth != 1 || !numeric {
                            self.d
                                .mismatch(&r.root, "list[long] или list[decimal]", &ty)
                        }
                        return ty.item();
                    }
                    _ => {
                        if ty.depth != 0 || !numeric {
                            self.d.mismatch(&r.root, "long или decimal", &ty)
                        }
                    }
                }
                ty
            }
        }
    }
    fn step(&mut self, n: &'a Node) {
        let o = &n.name;
        if let Some(c) = self.scope.contract {
            self.d.index.connect(o, &c.name)
        }
        for g in &self.scope.guards {
            if let Some(t) = self.d.index.uses.get(&g.root).cloned() {
                self.d.index.connect(&t, o)
            }
        }
        if self.scope.contract.is_none()
            && matches!(
                n.kind,
                Update(..) | Remove(..) | Response(..) | Branch(None, ..)
            )
        {
            self.d.report("E202", o, "Операция требует контракт", None);
        }
        match &n.kind {
            Match(r, arms) => self.match_arms(o, r, arms, |a, steps| {
                a.body(steps, Some(o));
            }),
            Return(e) => {
                if let Some(op) = self.scope.operation {
                    self.d.index.symbols.insert(
                        o.clone(),
                        format!("{}.return", self.d.index.symbols[&op.name]),
                    );
                }
                let expected = self
                    .scope
                    .operation
                    .map(|op| Type::new(&format!("@{}", self.d.index.symbols[&op.name]), 0));
                self.value(o, e, expected.as_ref());
            }
            Invoke(target, args) => {
                if let (Some(body), Some(op)) = (self.scope.contract, self.scope.operation) {
                    self.invoke(&body.name, &op.name, target, Some((o, args)));
                }
            }
            Let(e) => {
                if let Some(c) = self.scope.contract {
                    self.d
                        .index
                        .symbols
                        .insert(o.clone(), format!("{}.{o}", self.d.index.symbols[&c.name]));
                }
                let ty = self.expr(o, e);
                self.d.types.insert(o.clone(), ty);
                self.declare(o, true, false)
            }
            Json(e) => {
                self.expr(o, e);
            }
            Add(r, e) => self.append(o, r, e),
            When(e, steps) => {
                let ty = self.expr(o, e);
                self.d.mismatch(o, "bool", ty);
                let outer = self.scope.clone();
                self.body(steps, Some(o));
                self.scope = outer;
            }
            Update(a, r) => {
                self.access(o, a, Some(r));
            }
            Response(t, body, headers) => {
                if let Some(h) = headers {
                    let ty = self.expr(o, h);
                    if ty.depth != 0
                        || !(self.shapes.contains_key(&ty.base)
                            || self.schema.entities.contains_key(&ty.base))
                    {
                        self.d.mismatch(o, "объект заголовков", ty)
                    }
                }
                let status = t.s().parse::<i32>().unwrap_or(0);
                if !(100..=599).contains(&status) {
                    self.d
                        .report("E202", t, "HTTP-статус вне диапазона 100–599", None)
                }
                if let Some(r) = body {
                    self.expr(o, r);
                    if status == 204 {
                        self.d.report("E202", t, "Для 204 запрещено тело", None)
                    }
                }
            }
            Branch(_, steps) | Loop(_, steps) => {
                let outer = self.scope.clone();
                match &n.kind {
                    Branch(None, _) => {
                        if !matches!(self.scope.contract.map(|c|&c.kind),Some(Contract(_,_,_,s)) if s[0].name==*o)
                        {
                            self.d
                                .report("E202", o, "Проверка входа должна быть первой", None)
                        }
                    }
                    Loop(r, _) | Branch(Some(r), _) => {
                        let is_loop = matches!(n.kind, Loop(..));
                        let ty = self.reference(o, r);
                        self.collection(&r.root, &ty, false);
                        if is_loop {
                            self.scope.iterating.insert(r.root.text.clone());
                            self.d.types.insert(o.clone(), ty.item());
                            self.declare(o, false, false);
                            self.scope.item = if r.path.is_empty()
                                && self.scope.names.get(r.root.s()).is_some_and(|p| p.1)
                            {
                                Some(o)
                            } else {
                                None
                            };
                        }
                        self.scope.guards.push(r.clone());
                    }
                    _ => unreachable!(),
                }
                self.body(steps, Some(o));
                self.scope = outer;
            }
            Remove(ids, target) => {
                let left = self.reference(o, ids);
                let right = self.reference(o, target);
                if self.scope.item.is_none()
                    || self.scope.item != self.scope.names.get(target.root.s()).map(|p| p.0)
                    || target.path.len() != 1
                {
                    self.d.report(
                        "E202",
                        o,
                        "remove допустим для поля текущего элемента локального списка",
                        None,
                    )
                }
                self.collection(&target.root, &right, false);
                self.d.mismatch(&ids.root, right, left);
                self.facts.clear();
            }
            _ => unreachable!(),
        }
    }
}
