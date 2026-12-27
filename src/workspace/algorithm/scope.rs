use super::*;
use serde_json::{Value, json};

// Each pair is a parent step index and branch index. The final index is
// the insertion point, so a binding is never visible in its own initializer.
#[derive(Deserialize)]
pub struct Cursor {
    pub file: String,
    pub algorithm: AlgorithmSpec,
    pub path: Vec<usize>,
    pub index: usize,
    pub expression: Option<Operand>,
    pub expected: Option<String>,
}

fn expression_type(value: &Operand, refs: &Map<String, String>) -> Option<String> {
    use OperandKind::*;
    Some(match value.kind {
        Reference => refs.get(&value.value)?.clone(),
        Present | Missing | Not => "bool".into(),
        String => "string".into(),
        Number => if value.value.contains('.') {
            "decimal"
        } else {
            "long"
        }
        .into(),
        Bool => "bool".into(),
        Null => "null".into(),
        Variant => return None,
    })
}

struct Catalog<'a> {
    doc: &'a Document,
    fields: Map<String, &'a [Field]>,
    variants: Map<String, Vec<String>>,
    refs: Map<String, String>,
}
impl Catalog<'_> {
    fn bind(&mut self, name: String, ty: String) {
        let mut stack = vec![(name, ty)];
        while let Some((path, ty)) = stack.pop() {
            self.refs.insert(path.clone(), ty.clone());
            let depth = ty.matches("list[").count();
            let base = ty.trim_start_matches("list[").trim_end_matches(']');
            if let Some(fields) = self.fields.get(base) {
                for f in *fields {
                    let Some(t) = self.doc.types.get(&f.name) else {
                        continue;
                    };
                    let projected = format!("{}{}{}", "list[".repeat(depth), t, "]".repeat(depth));
                    stack.push((format!("{path}.{}", f.name), projected));
                }
            }
        }
    }
    fn visit(&mut self, steps: &[StepSpec], fragments: &Map<String, Fragment>) {
        for step in steps {
            match step {
                StepSpec::Call {
                    operation,
                    result: Some(name),
                    ..
                } => self.bind(name.clone(), format!("@{operation}")),
                StepSpec::Let { name, value } => {
                    if let Some(ty) = expression_type(value, &self.refs) {
                        self.bind(name.clone(), ty)
                    }
                }
                StepSpec::Original { key } => {
                    if let Some(Fragment {
                        binding: Some(name),
                        ty: Some(ty),
                        ..
                    }) = fragments.get(key)
                    {
                        self.bind(name.clone(), ty.clone())
                    }
                }
                _ => (),
            }
        }
    }
}
impl Workspace {
    pub fn algorithm_context(&self, q: Cursor) -> Result<Value> {
        if !self.files().contains_key(&q.file) || !self.document().valid() {
            return Err(invalid("Файл недоступен"));
        }
        let doc = self.document();
        let mut c = Catalog {
            doc,
            refs: Map::new(),
            fields: Map::new(),
            variants: Map::new(),
        };
        let mut operations = Vec::new();
        let mut inputs = &[][..];
        let mut aliases = Map::new();
        for n in doc.nodes() {
            match &n.kind {
                Enum(v) => {
                    c.variants.insert(
                        n.name.text.clone(),
                        v.iter().map(|t| t.text.clone()).collect(),
                    );
                }
                Alias(t, 0, _) => {
                    aliases.insert(n.name.text.clone(), t.text.clone());
                }
                Entity(fields) => {
                    c.fields.insert(n.name.text.clone(), fields);
                }
                Module(ops) => {
                    for op in ops {
                        let key = format!("{}.{}", n.name, op.name);
                        if let Some(sig) = &op.signature {
                            c.fields.insert(format!("@{key}"), &sig.output);
                            if Some(&key) == q.algorithm.operation.as_ref() {
                                inputs = &sig.input
                            }
                        }
                        if q.algorithm.scenario.is_some()
                            || (op.signature.is_some()
                                && !doc
                                    .index
                                    .transports
                                    .get(&key)
                                    .is_some_and(|b| b.protocol == "Kafka"))
                        {
                            operations.push(key)
                        }
                    }
                }
                _ => (),
            }
        }
        for (alias, target) in &aliases {
            let mut t = target;
            while let Some(next) = aliases.get(t) {
                t = next
            }
            if let Some(v) = c.variants.get(t) {
                c.variants.insert(alias.clone(), v.clone());
            }
        }
        for f in inputs {
            if let Some(ty) = doc.types.get(&f.name) {
                c.bind(f.name.text.clone(), ty.to_string())
            }
        }
        let fragments = if q.algorithm.existing.is_some() {
            views(doc, &q.file, &self.sources[&q.file])
                .into_iter()
                .find(|a| a.algorithm.existing == q.algorithm.existing)
                .ok_or_else(|| invalid("Алгоритм не найден"))?
                .fragments
        } else {
            Map::new()
        };
        let bad = || invalid("Позиция шага устарела");
        let mut steps = &q.algorithm.steps;
        let (path, remainder) = q.path.as_chunks::<2>();
        if !remainder.is_empty() {
            return Err(bad());
        }
        for pair in path {
            c.visit(steps.get(..pair[0]).ok_or_else(bad)?, &fragments);
            steps = match steps.get(pair[0]) {
                Some(StepSpec::When { body, .. }) if pair[1] == 0 => body,
                Some(StepSpec::Match { arms, .. }) => &arms.get(pair[1]).ok_or_else(bad)?.steps,
                _ => return Err(bad()),
            }
        }
        c.visit(steps.get(..q.index).ok_or_else(bad)?, &fragments);
        let ty = q
            .expression
            .as_ref()
            .and_then(|v| expression_type(v, &c.refs));
        let compatible: Vec<_> = c
            .refs
            .iter()
            .filter(|(_, t)| {
                q.expected
                    .as_ref()
                    .is_none_or(|want| want.trim_end_matches('?') == t.as_str())
            })
            .map(|(key, _)| key)
            .collect();
        Ok(
            json!({"operations":operations,"references":c.refs,"variants":c.variants,"compatible":compatible,"expression_type":ty}),
        )
    }
}
