use super::*;

impl Analyzer<'_, '_> {
    pub(super) fn compatible(&self, a: &Type, b: &Type) -> bool {
        if a == b {
            return true;
        }
        if a.depth != b.depth {
            return false;
        }
        if a.depth > 0 && (a.base == "_" || b.base == "_") {
            return true;
        }
        let (Some(left), Some(right)) = (self.shapes.get(&a.base), self.shapes.get(&b.base)) else {
            return false;
        };
        left.len() == right.len()
            && left.iter().all(|k| {
                right.iter().any(|v| {
                    v.text == k.text && self.compatible(&self.d.types[k], &self.d.types[v])
                })
            })
    }
    fn shape(&mut self, fields: Vec<Token>) -> Type {
        let key = format!("#{}", self.shapes.len());
        self.shapes.insert(key.clone(), fields);
        Type::new(&key, 0)
    }
    pub(super) fn append(&mut self, o: &Token, r: &Ref, e: &Expr) {
        let ty = self.reference(o, r);
        let Some(&(target, local)) = self.scope.names.get(r.root.s()) else {
            return;
        };
        if !local || !r.path.is_empty() || self.scope.iterating.contains(r.root.s()) {
            self.d.report(
                "E202",
                o,
                "add требует локальный список вне его обхода",
                Some(target),
            );
            return;
        }
        self.d.index.connect(o, target);
        if !self.collection(o, &ty, false) {
            return;
        }
        let expected = ty.item();
        let row = self.value(target, e, (expected.base != "_").then_some(&expected));
        if expected.base == "_" {
            self.d.types.insert(target.clone(), row.list(1));
        }
        self.facts.remove(target);
    }
    pub(super) fn value(&mut self, o: &Token, e: &Expr, expected: Option<&Type>) -> Type {
        let ty = match e {
            Expr::Variant(v) => {
                if let Some(ty) = expected
                    && ty.depth == 0
                    && let Some(Node {
                        kind: Enum(variants),
                        name,
                    }) = self.schema.decl.get(self.schema.base(ty)).copied()
                {
                    if let Some(k) = variants.iter().find(|k| k.text == v.text) {
                        self.d.index.bind(v, k, o);
                    } else {
                        self.d
                            .report("E101", v, format!("Нет варианта {name}.{v}"), Some(name));
                    }
                    ty.clone()
                } else {
                    self.d
                        .report("E201", v, "Имя варианта требует поля типа enum", None);
                    Type::error()
                }
            }
            Expr::Literal(t) => {
                if t.s() == "null" {
                    Type::new("null", 0)
                } else {
                    let kind = if t.s().starts_with('"') {
                        "string"
                    } else if matches!(t.s(), "true" | "false") {
                        "bool"
                    } else if t.s().contains('.') {
                        "decimal"
                    } else {
                        "long"
                    };
                    let ty = expected.cloned().unwrap_or_else(|| Type::new(kind, 0));
                    self.schema.literal(self.d, t, &ty);
                    ty
                }
            }
            Expr::Array(items) => {
                let mut item = expected.filter(|t| t.depth > 0).cloned().map(Type::item);
                for v in items {
                    let got = self.value(o, v, item.as_ref());
                    if item.is_none() {
                        item = Some(got)
                    }
                }
                item.unwrap_or_else(|| Type::new("_", 0)).list(1)
            }
            Expr::Object(name, fields) => self.object(o, name.as_ref(), fields, expected),
            Expr::Function(t, args, path) => {
                let ty = self.function(o, t, args);
                self.project(o, ty, path)
            }
            _ => self.expr(o, e),
        };
        if let Some(want) = expected
            && !self.compatible(want, &ty)
        {
            self.d.mismatch(o, want, &ty)
        }
        ty
    }
    fn object(
        &mut self,
        o: &Token,
        name: Option<&Token>,
        fields: &[Assignment],
        expected: Option<&Type>,
    ) -> Type {
        let declared = name
            .map(|t| self.schema.ty(self.d, o, t, 0))
            .or_else(|| expected.cloned());
        let entity = declared
            .as_ref()
            .and_then(|ty| self.schema.entities.get(&ty.base))
            .copied();
        let prior = declared
            .as_ref()
            .and_then(|ty| self.shapes.get(&ty.base))
            .cloned();
        if declared.is_some() && entity.is_none() && prior.is_none() {
            self.d
                .report("E201", name.unwrap_or(o), "Ожидалась схема объекта", None);
        }
        let mut seen = Map::new();
        let mut shape = vec![];
        let prefix = self
            .d
            .index
            .symbols
            .get(o)
            .cloned()
            .unwrap_or_else(|| o.text.clone());
        for a in fields {
            let t = &a.name;
            self.d.unique(t, seen.insert(t.s(), t));
            self.d
                .index
                .symbols
                .insert(t.clone(), format!("{prefix}.{t}"));
            self.d
                .index
                .assignments
                .insert(t.clone(), serde_json::to_string(a).unwrap());
            self.d.index.connect(t, o);
            let schema = entity.and_then(|(_, fs)| fs.iter().find(|f| f.name.text == t.text));
            let target = schema
                .map(|f| &f.name)
                .or_else(|| prior.as_ref()?.iter().find(|f| f.text == t.text));
            if let Some(k) = target {
                self.d.index.bind(t, k, t)
            } else if declared.is_some() {
                self.d.unknown(t, "поле объекта");
            }
            if let Some(json) = schema.and_then(|f| f.json.as_ref()) {
                self.d.wire_names.insert(t.clone(), json.decoded());
            }
            if let Some(cond) = &a.condition {
                let ty = self.expr(t, cond);
                self.d.mismatch(t, "bool", ty);
                if schema.is_some_and(|f| !f.optional) {
                    self.d
                        .report("E202", t, "Обязательное поле нельзя опускать", target)
                }
            }
            let want = target.map(|k| self.d.types[k].clone());
            let ty = if schema.is_some_and(|f| f.optional)
                && matches!(&a.value,Expr::Literal(v) if v.s()=="null")
            {
                want.unwrap()
            } else {
                self.value(t, &a.value, want.as_ref())
            };
            self.d.types.insert(t.clone(), ty);
            shape.push(t.clone());
        }
        let required = entity
            .into_iter()
            .flat_map(|(_, fs)| fs)
            .filter(|f| !f.optional)
            .map(|f| &f.name)
            .chain(prior.iter().flatten());
        for k in required {
            if !seen.contains_key(k.s()) {
                self.d.report(
                    "E202",
                    name.unwrap_or(o),
                    format!("Пропущено обязательное поле {k}"),
                    Some(k),
                )
            }
        }
        declared.unwrap_or_else(|| self.shape(shape))
    }
    fn function(&mut self, o: &Token, t: &Token, args: &[Expr]) -> Type {
        let types: Vec<_> = args.iter().map(|e| self.expr(o, e)).collect();
        let Some(n) = arity(t.s()) else {
            return self.d.unknown(t, "функция");
        };
        if n != args.len() {
            self.d
                .report("E202", t, format!("Ожидалось аргументов {n}"), None);
            return Type::error();
        }
        let a = types[0].clone();
        let boolean = Type::new("bool", 0);
        let string = Type::new("string", 0);
        match t.s() {
            "missing" | "present" | "is_null" => boolean,
            "not" | "and" | "or" => {
                for ty in types {
                    self.d.mismatch(t, "bool", ty)
                }
                boolean
            }
            "eq" | "lt" => {
                self.d.mismatch(t, &a, &types[1]);
                if t.s() == "lt"
                    && (a.depth > 0
                        || !matches!(
                            a.base.as_str(),
                            "date" | "datetime" | "decimal" | "long" | "string"
                        ))
                {
                    self.d.mismatch(t, "сравнимые значения", a)
                }
                boolean
            }
            "choose" => {
                self.d.mismatch(t, "bool", a);
                if !self.compatible(&types[1], &types[2]) {
                    self.d.mismatch(t, &types[1], &types[2]);
                }
                if types[1].base == "_" {
                    types[2].clone()
                } else {
                    types[1].clone()
                }
            }
            "coalesce" | "concat" | "all_in" => {
                if t.s() != "coalesce" {
                    self.collection(t, &a, false);
                }
                let b = &types[1];
                if t.s() == "coalesce" && a.base == "null" {
                    return b.clone();
                }
                if !self.compatible(&a, b) {
                    self.d.mismatch(t, &a, b)
                }
                if a.base == "_" && t.s() != "all_in" {
                    return b.clone();
                }
                if t.s() == "all_in" { boolean } else { a }
            }
            "contains" => {
                self.collection(t, &a, false);
                if a.base != "_" {
                    self.d.mismatch(t, a.item(), &types[1]);
                }
                boolean
            }
            "empty" | "distinct" | "one" | "first" | "last" => {
                self.collection(t, &a, false);
                match t.s() {
                    "empty" => boolean,
                    "distinct" => a,
                    _ => a.item(),
                }
            }
            "group_by" | "sort_by" => {
                self.collection(t, &a, true);
                let Expr::Literal(field) = &args[1] else {
                    self.d.report("E202", t, "Нужно имя поля в кавычках", None);
                    return Type::error();
                };
                self.d.mismatch(field, "string", &types[1]);
                let projected = Token {
                    text: field.decoded(),
                    pos: field.pos.clone(),
                };
                let key = self.project(o, a.clone().item(), std::slice::from_ref(&projected));
                if let Some(json) = self
                    .d
                    .index
                    .uses
                    .get(&projected)
                    .and_then(|k| self.d.wire_names.get(k))
                    .cloned()
                {
                    self.d.wire_names.insert(field.clone(), json);
                }
                if n == 3 {
                    if types[2].base != "_" {
                        self.d.mismatch(t, key.list(1), &types[2]);
                    }
                    a
                } else {
                    self.record(t, vec![("key", key), ("items", a)]).list(1)
                }
            }
            "truncate" | "money" => {
                if !matches!(&args[0],Expr::Literal(_) if a.base=="long") {
                    self.d.mismatch(t, "decimal", &a);
                }
                if t.s() == "truncate" {
                    self.d.mismatch(t, "long", &types[1]);
                    Type::new("decimal", 0)
                } else {
                    self.d.mismatch(t, "string", &types[1]);
                    self.record(
                        t,
                        vec![("value", Type::new("decimal", 0)), ("currency", string)],
                    )
                }
            }
            "attempt" => {
                if !matches!(&args[0],Expr::Call(_,_,path) if path.is_empty()) {
                    self.d
                        .report("E202", t, "Нужен вызов REST без проекции", None)
                }
                self.record(
                    t,
                    vec![
                        ("status", Type::new("long", 0)),
                        ("network_error", boolean),
                        ("body", a),
                    ],
                )
            }
            "date" | "datetime" => {
                self.d.mismatch(t, "string", a);
                Type::new(t.s(), 0)
            }
            "has_zone" | "calendar_date" | "with_zone" => {
                self.d.mismatch(t, "datetime", &a);
                match t.s() {
                    "has_zone" => boolean,
                    "calendar_date" => Type::new("date", 0),
                    _ => {
                        self.d.mismatch(t, "string", &types[1]);
                        a
                    }
                }
            }
            _ => unreachable!(),
        }
    }
    fn record(&mut self, t: &Token, fields: Vec<(&str, Type)>) -> Type {
        let mut keys = vec![];
        for (name, ty) in fields {
            let k = Token {
                text: name.into(),
                pos: t.pos.clone(),
            };
            self.d.types.insert(k.clone(), ty);
            keys.push(k)
        }
        self.shape(keys)
    }
}
