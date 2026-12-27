//! Conservative facts scoped to one invocation. Unknown is distinct from an omitted field.
use super::*;
use std::rc::Rc;

#[derive(Clone, Default, PartialEq)]
pub(super) enum Fact {
    #[default]
    Unknown,
    Missing,
    Null,
    Bool(bool),
    Scalar(String),
    Variant(String),
    Record(Rc<Map<String, Fact>>),
    List,
}
use Fact::*;

#[derive(Clone, Default)]
pub(super) struct Facts(Map<String, Fact>);

impl Facts {
    pub fn bind(&mut self, name: &Token, fact: Fact) {
        self.0.insert(name.text.clone(), fact);
    }

    pub fn reference(&self, r: &Ref) -> Fact {
        let mut v = self.0.get(r.root.s()).cloned().unwrap_or_default();
        for field in &r.path {
            let Record(fields) = v else { return Unknown };
            v = fields.get(field.s()).cloned().unwrap_or(Missing);
        }
        v
    }

    pub fn eval(&self, e: &Expr) -> Fact {
        match e {
            Expr::Literal(t) => match t.s() {
                "true" => Bool(true),
                "false" => Bool(false),
                "null" => Null,
                _ => Scalar(t.canonical()),
            },
            Expr::Variant(t) => Variant(t.text.clone()),
            Expr::Value(r, None, None) => self.reference(r),
            Expr::Array(_) => List,
            Expr::Object(_, fields) => Record(Rc::new(
                fields
                    .iter()
                    .map(|field| {
                        let v = match field.condition.as_ref().map(|c| self.eval(c)) {
                            None | Some(Bool(true)) => self.eval(&field.value),
                            Some(Bool(false)) => Missing,
                            _ => Unknown,
                        };
                        (field.name.text.clone(), v)
                    })
                    .collect(),
            )),
            Expr::Function(f, args, path) if path.is_empty() => {
                let values = args.iter().map(|arg| self.eval(arg)).collect::<Vec<_>>();
                match (f.s(), values.as_slice()) {
                    ("present" | "missing" | "is_null", [Unknown]) => Unknown,
                    ("present", [v]) => Bool(!matches!(v, Missing | Null)),
                    ("missing", [v]) => Bool(matches!(v, Missing)),
                    ("is_null", [v]) => Bool(matches!(v, Null)),
                    ("not", [Bool(b)]) => Bool(!b),
                    ("and", [Bool(false), _] | [_, Bool(false)]) => Bool(false),
                    ("and", [Bool(true), Bool(true)]) => Bool(true),
                    ("or", [Bool(true), _] | [_, Bool(true)]) => Bool(true),
                    ("or", [Bool(false), Bool(false)]) => Bool(false),
                    (
                        "eq",
                        [
                            a @ (Scalar(_) | Bool(_) | Variant(_)),
                            b @ (Scalar(_) | Bool(_) | Variant(_)),
                        ],
                    ) => Bool(a == b),
                    ("lt", [Scalar(a), Scalar(b)]) => {
                        match (a.parse::<i128>(), b.parse::<i128>()) {
                            (Ok(a), Ok(b)) => Bool(a < b),
                            _ => Unknown,
                        }
                    }
                    ("choose", [Bool(b), a, c]) => {
                        if *b {
                            a.clone()
                        } else {
                            c.clone()
                        }
                    }
                    ("coalesce", [Missing | Null, b]) => b.clone(),
                    ("coalesce", [a, _]) => a.clone(),
                    _ => Unknown,
                }
            }
            _ => Unknown,
        }
    }
}
