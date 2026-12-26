//! Evaluate closed examples only. No I/O or request simulation.
use super::*;
use chrono::{DateTime, NaiveDate, NaiveDateTime};
use rust_decimal::Decimal;
use serde_json::{Value as V, json};
use std::str::FromStr;

#[derive(Clone, Debug)]
enum Error {
    Missing,
    Invalid(String),
}
use Error::*;
impl From<&str> for Error {
    fn from(s: &str) -> Self {
        Invalid(s.into())
    }
}
type Value = Result<V, Error>;
#[derive(Default)]
struct Examples {
    vars: Map<String, Value>,
    names: Map<Token, String>,
}
pub fn run(d: &mut Document, blocks: &[Block]) {
    let mut env = Examples::default();
    for (at, target) in &d.index.uses {
        if let Some(key) = d.wire_names.get(target).cloned() {
            env.names.insert(at.clone(), key);
        }
    }
    env.names.extend(d.wire_names.clone());
    for n in blocks.iter().flat_map(|b| &b.nodes) {
        if let Json(e) = &n.kind {
            match env.eval(e) {
                Ok(v) => {
                    d.examples
                        .insert(n.name.clone(), serde_json::to_string_pretty(&v).unwrap());
                }
                Err(err) => d.report(
                    "E203",
                    &n.name,
                    match err {
                        Missing => "Отсутствует значение примера".into(),
                        Invalid(s) => s,
                    },
                    None,
                ),
            }
        } else {
            env.step(n)
        }
    }
}
fn decimal(v: &V) -> Result<Decimal, Error> {
    Decimal::from_str_exact(&v.to_string()).map_err(|_| "Число вне диапазона decimal".into())
}
fn number(n: Decimal) -> Value {
    serde_json::from_str(&n.normalize().to_string()).map_err(|_| "Неверное число".into())
}
fn literal(t: &Token) -> Value {
    serde_json::from_str(&t.canonical()).map_err(|_| "Неверный литерал".into())
}
fn array(v: &V) -> Result<&Vec<V>, Error> {
    v.as_array().ok_or("Нужен список".into())
}
fn string(v: &V) -> Result<&str, Error> {
    v.as_str().ok_or("Нужна строка".into())
}
fn math(l: &V, op: &str, r: &V) -> Value {
    let (a, b) = (decimal(l)?, decimal(r)?);
    number(
        if op == "+" {
            a.checked_add(b)
        } else {
            a.checked_sub(b)
        }
        .ok_or("Переполнение decimal")?,
    )
}
fn invalidate(vars: &mut Map<String, Value>, steps: &[Node], err: &Error) {
    for n in steps {
        match &n.kind {
            Add(r, _) => {
                vars.insert(r.root.text.clone(), Err(err.clone()));
            }
            Loop(_, s) | When(_, s) | Branch(_, s) => invalidate(vars, s, err),
            _ => (),
        }
    }
}
impl Examples {
    fn step(&mut self, n: &Node) {
        match &n.kind {
            Let(e) => {
                self.vars.insert(n.name.text.clone(), self.eval(e));
            }
            Add(r, e) => {
                let value = self.eval(e);
                if let Some(slot) = self.vars.get_mut(r.root.s()) {
                    match value {
                        Ok(v) => {
                            if let Ok(V::Array(xs)) = slot {
                                xs.push(v)
                            }
                        }
                        Err(err) => *slot = Err(err),
                    }
                }
            }
            Loop(r, steps) => match self.reference(r) {
                Ok(V::Array(items)) => {
                    for v in items {
                        self.vars.insert(n.name.text.clone(), Ok(v));
                        self.steps(steps)
                    }
                    self.vars.remove(n.name.s());
                }
                Err(err) => invalidate(&mut self.vars, steps, &err),
                _ => invalidate(&mut self.vars, steps, &Missing),
            },
            When(e, steps) => match self.eval(e) {
                Ok(V::Bool(true)) => self.steps(steps),
                Err(err) => invalidate(&mut self.vars, steps, &err),
                _ => (),
            },
            Branch(Some(r), steps) => match self.reference(r) {
                Ok(V::Array(xs)) if !xs.is_empty() => self.steps(steps),
                Err(err) => invalidate(&mut self.vars, steps, &err),
                _ => (),
            },
            _ => (),
        }
    }
    fn steps(&mut self, steps: &[Node]) {
        for n in steps {
            self.step(n)
        }
        for n in steps {
            if matches!(n.kind, Let(_)) {
                self.vars.remove(n.name.s());
            }
        }
    }
    fn key<'a>(&'a self, t: &'a Token) -> &'a str {
        self.names.get(t).map_or(t.s(), String::as_str)
    }
    fn project(&self, v: V, t: &Token) -> Value {
        match v {
            V::Array(items) if t.s() == "flatten" && items.iter().all(V::is_array) => Ok(V::Array(
                items
                    .into_iter()
                    .flat_map(|v| if let V::Array(xs) = v { xs } else { vec![] })
                    .collect(),
            )),
            V::Array(items) => items
                .into_iter()
                .map(|v| self.project(v, t))
                .collect::<Result<_, _>>()
                .map(V::Array),
            _ => v.get(self.key(t)).cloned().ok_or(Missing),
        }
    }
    fn reference(&self, r: &Ref) -> Value {
        let v = self
            .vars
            .get(r.root.s())
            .cloned()
            .unwrap_or_else(|| Err(Invalid(format!("Нужны данные примера для {r}"))))?;
        r.path.iter().try_fold(v, |v, t| self.project(v, t))
    }
    fn eval(&self, e: &Expr) -> Value {
        use Expr::*;
        match e {
            Variant(t) => Ok(V::String(t.text.clone())),
            Literal(t) => literal(t),
            Array(items) => items
                .iter()
                .map(|x| self.eval(x))
                .collect::<Result<_, _>>()
                .map(V::Array),
            Object(_, fields) => {
                let mut obj = serde_json::Map::new();
                for f in fields {
                    if let Some(c) = &f.condition
                        && self.eval(c)? == false
                    {
                        continue;
                    }
                    let v = self.eval(&f.value).map_err(|err| {
                        Invalid(format!(
                            "Поле {}. {}",
                            f.name,
                            match err {
                                Missing => "Значение отсутствует".into(),
                                Invalid(s) => s,
                            }
                        ))
                    })?;
                    obj.insert(self.key(&f.name).into(), v);
                }
                Ok(V::Object(obj))
            }
            Function(t, args, path) => path
                .iter()
                .try_fold(self.function(t.s(), args)?, |v, k| self.project(v, k)),
            Call(..) | Select(..) => Err("Нужен пример результата внешнего вызова".into()),
            Filter(r, k, op, values, other) => {
                let mut vs = values.iter().map(literal).collect::<Result<Vec<_>, _>>()?;
                if let Some(v) = other {
                    let value = self.reference(v)?;
                    if op.s() == "in" {
                        vs = array(&value)?.clone()
                    } else {
                        vs.push(value)
                    }
                }
                let rows = self.reference(r)?;
                Ok(V::Array(
                    array(&rows)?
                        .iter()
                        .filter(|v| {
                            v.get(self.key(k))
                                .is_some_and(|x| vs.contains(x) != (op.s() == "!="))
                        })
                        .cloned()
                        .collect(),
                ))
            }
            Value(r, op, rhs) => {
                let l = self.reference(r)?;
                let Some(op) = op else { return Ok(l) };
                let Some(rhs) = rhs else {
                    return array(&l)?
                        .iter()
                        .try_fold(json!(0), |a, b| math(&a, "+", b));
                };
                let right = self.reference(rhs)?;
                if op.s() == "except" {
                    let excluded = array(&right)?;
                    Ok(V::Array(
                        array(&l)?
                            .iter()
                            .filter(|x| !excluded.contains(x))
                            .cloned()
                            .collect(),
                    ))
                } else {
                    math(&l, op.s(), &right)
                }
            }
        }
    }
    fn function(&self, name: &str, args: &[Expr]) -> Value {
        let arg = |i: usize| self.eval(&args[i]);
        let first = arg(0);
        match (name, &first) {
            ("missing", Err(Missing)) => return Ok(json!(true)),
            ("present" | "is_null", Err(Missing)) => return Ok(json!(false)),
            ("coalesce", Err(Missing) | Ok(V::Null)) => return arg(1),
            _ => (),
        }
        let a = first?;
        Ok(match name {
            "choose" => return arg(if a == true { 1 } else { 2 }),
            "missing" => json!(false),
            "present" => json!(!a.is_null()),
            "is_null" => json!(a.is_null()),
            "coalesce" => a,
            "and" => json!(a == true && arg(1)? == true),
            "or" => json!(a == true || arg(1)? == true),
            "not" => json!(a == false),
            "eq" => json!(a == arg(1)?),
            "lt" => {
                let b = arg(1)?;
                json!(if a.is_number() {
                    decimal(&a)? < decimal(&b)?
                } else {
                    let (x, y) = (string(&a)?, string(&b)?);
                    match (
                        DateTime::parse_from_rfc3339(x),
                        DateTime::parse_from_rfc3339(y),
                    ) {
                        (Ok(l), Ok(r)) => l < r,
                        (Err(_), Err(_)) => x < y,
                        _ => return Err("Укажите зону для обеих границ".into()),
                    }
                })
            }
            "contains" => json!(array(&a)?.contains(&arg(1)?)),
            "empty" => json!(array(&a)?.is_empty()),
            "all_in" => {
                let b = arg(1)?;
                let allowed = array(&b)?;
                json!(array(&a)?.iter().all(|v| allowed.contains(v)))
            }
            "concat" => V::Array([array(&a)?.as_slice(), array(&arg(1)?)?.as_slice()].concat()),
            "distinct" => {
                let mut xs = vec![];
                for x in array(&a)? {
                    if !xs.contains(x) {
                        xs.push(x.clone())
                    }
                }
                V::Array(xs)
            }
            "first" | "last" | "one" => {
                let rows = array(&a)?;
                if name == "one" && rows.len() > 1 {
                    return Err("Несколько совпадений. Укажите first или last".into());
                }
                if name == "last" {
                    rows.last()
                } else {
                    rows.first()
                }
                .cloned()
                .ok_or(Missing)?
            }
            "group_by" | "sort_by" => {
                let Expr::Literal(t) = &args[1] else {
                    unreachable!()
                };
                let key = self.names.get(t).cloned().unwrap_or_else(|| t.decoded());
                let mut rows = array(&a)?.clone();
                if rows.iter().any(|v| v.get(&key).is_none()) {
                    return Err(Missing);
                }
                if name == "group_by" {
                    let mut groups = Vec::<V>::new();
                    for v in rows {
                        if let Some(g) = groups.iter_mut().find(|g| g["key"] == v[&key]) {
                            g["items"].as_array_mut().unwrap().push(v)
                        } else {
                            groups.push(json!({"key":v[&key],"items":[v]}))
                        }
                    }
                    V::Array(groups)
                } else {
                    let p = arg(2)?;
                    let priorities = array(&p)?;
                    rows.sort_by_key(|v| {
                        priorities
                            .iter()
                            .position(|k| k == &v[&key])
                            .unwrap_or(usize::MAX)
                    });
                    V::Array(rows)
                }
            }
            "truncate" => {
                let scale = arg(1)?
                    .as_u64()
                    .filter(|n| *n <= 28)
                    .ok_or("Масштаб должен быть от 0 до 28")?;
                return number(decimal(&a)?.trunc_with_scale(scale as u32));
            }
            "money" => json!({"value":a,"currency":arg(1)?}),
            "date" => json!(
                NaiveDate::from_str(string(&a)?)
                    .map_err(|_| "Неверная дата")?
                    .to_string()
            ),
            "datetime" => {
                let s = string(&a)?;
                if DateTime::parse_from_rfc3339(s).is_err() && NaiveDateTime::from_str(s).is_err() {
                    return Err("Неверное время".into());
                }
                a
            }
            "calendar_date" => json!(string(&a)?.get(..10).ok_or("Неверная дата")?),
            "has_zone" => json!(DateTime::parse_from_rfc3339(string(&a)?).is_ok()),
            "with_zone" => {
                if DateTime::parse_from_rfc3339(string(&a)?).is_ok() {
                    a
                } else {
                    let s = format!("{}{}", string(&a)?, string(&arg(1)?)?);
                    DateTime::parse_from_rfc3339(&s).map_err(|_| "Неверное смещение UTC")?;
                    json!(s)
                }
            }
            _ => return Err("Нет данных примера".into()),
        })
    }
}
