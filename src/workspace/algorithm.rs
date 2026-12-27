//! A revision-scoped editing model. Unrecognized steps are referenced by their
//! parser positions and always come from the selected snapshot, never the client.
use super::edit::{append, destination, newline, offset};
use super::*;
mod scope;
pub use scope::Cursor;

#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AlgorithmSpec {
    pub existing: Option<String>,
    pub scenario: Option<String>,
    pub operation: Option<String>,
    pub steps: Vec<StepSpec>,
}
#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum StepSpec {
    Call {
        operation: String,
        result: Option<String>,
        args: Vec<Operand>,
    },
    Let {
        name: String,
        value: Operand,
    },
    Match {
        reference: String,
        arms: Vec<Arm>,
    },
    When {
        condition: Operand,
        body: Vec<StepSpec>,
    },
    Return {
        fields: Vec<Output>,
    },
    Original {
        key: String,
    },
}
#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Arm {
    pub variant: String,
    pub steps: Vec<StepSpec>,
}
#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Output {
    pub name: String,
    pub value: Operand,
}
#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum OperandKind {
    Reference,
    Present,
    Missing,
    Not,
    String,
    Number,
    Bool,
    Variant,
    Null,
}
#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Operand {
    pub kind: OperandKind,
    pub value: String,
}

#[derive(Serialize)]
pub struct AlgorithmView {
    pub name: String,
    pub location: Pos,
    pub source: String,
    pub algorithm: AlgorithmSpec,
    pub fragments: Map<String, Fragment>,
    #[serde(skip)]
    range: std::ops::Range<usize>,
}
#[derive(Serialize)]
pub struct Fragment {
    source: String,
    binding: Option<String>,
    ty: Option<String>,
}

fn reference(r: &Ref) -> String {
    r.to_string()[1..].into()
}
fn operand(expr: &Expr) -> Option<Operand> {
    use OperandKind as K;
    let (kind, value) = match expr {
        Expr::Value(r, None, None) => (K::Reference, reference(r)),
        Expr::Literal(t) if t.s().starts_with('"') => (K::String, t.decoded()),
        Expr::Literal(t) => (
            match t.s() {
                "true" | "false" => K::Bool,
                "null" => K::Null,
                _ => K::Number,
            },
            t.text.clone(),
        ),
        Expr::Variant(t) => (K::Variant, t.text.clone()),
        Expr::Function(f, args, path) if path.is_empty() => {
            let [Expr::Value(r, None, None)] = args.as_slice() else {
                return None;
            };
            (
                match f.s() {
                    "present" => K::Present,
                    "missing" => K::Missing,
                    "not" => K::Not,
                    _ => return None,
                },
                reference(r),
            )
        }
        _ => return None,
    };
    Some(Operand { kind, value })
}

enum Body<'a> {
    Scenario(&'a [ScenarioStep]),
    Implementation(&'a [Node]),
}
struct Reader<'a> {
    text: &'a str,
    ranges: &'a parser::Ranges,
    doc: &'a Document,
    fragments: Map<String, Fragment>,
}
impl Reader<'_> {
    fn span(&self, key: &Token) -> std::ops::Range<usize> {
        let (start, end) = &self.ranges[&key.pos];
        offset(self.text, &start.pos)..offset(self.text, &end.pos) + end.s().len()
    }
    fn original(&mut self, key: String, source: String, binding: Option<&Token>) -> StepSpec {
        let ty = binding
            .and_then(|t| self.doc.types.get(t))
            .map(ToString::to_string);
        self.fragments.insert(
            key.clone(),
            Fragment {
                source,
                binding: binding.map(|t| t.text.clone()),
                ty,
            },
        );
        StepSpec::Original { key }
    }
    fn body(&mut self, body: Body, outer: Option<std::ops::Range<usize>>) -> Vec<StepSpec> {
        use ScenarioStep as S;
        use StepSpec as B;
        let mut items = vec![];
        let call = |name: &Token, t: &Target, args: &[Expr]| {
            Some(B::Call {
                operation: t.to_string(),
                result: Some(name.text.clone()),
                args: args.iter().map(operand).collect::<Option<_>>()?,
            })
        };
        let binding = |name: &Token, e: &Expr| {
            operand(e).map(|value| B::Let {
                name: name.text.clone(),
                value,
            })
        };
        match body {
            Body::Scenario(steps) => {
                for step in steps {
                    items.push(match step {
                        S::Draft(t) => (
                            &t.module,
                            None,
                            Some(B::Call {
                                operation: t.to_string(),
                                result: None,
                                args: vec![],
                            }),
                        ),
                        S::Invoke(n, t, args) => (n, Some(n), call(n, t, args)),
                        S::Let(n, e) => (n, Some(n), binding(n, e)),
                        S::Match(r, arms) => (
                            &r.root,
                            None,
                            Some(B::Match {
                                reference: reference(r),
                                arms: arms
                                    .iter()
                                    .map(|(v, steps)| Arm {
                                        variant: v.text.clone(),
                                        steps: self.body(Body::Scenario(steps), None),
                                    })
                                    .collect(),
                            }),
                        ),
                    })
                }
            }
            Body::Implementation(steps) => {
                for step in steps {
                    let n = &step.name;
                    let spec = match &step.kind {
                        Invoke(t, args) => call(n, t, args),
                        Let(e) => binding(n, e),
                        When(e, steps) => operand(e).map(|condition| B::When {
                            condition,
                            body: self.body(Body::Implementation(steps), None),
                        }),
                        Match(r, arms) => Some(B::Match {
                            reference: reference(r),
                            arms: arms
                                .iter()
                                .map(|(v, steps)| Arm {
                                    variant: v.text.clone(),
                                    steps: self.body(Body::Implementation(steps), None),
                                })
                                .collect(),
                        }),
                        Return(e) => {
                            if let Expr::Object(None, fields) = e.as_ref() {
                                fields
                                    .iter()
                                    .map(|f| {
                                        if f.condition.is_none() {
                                            operand(&f.value).map(|value| Output {
                                                name: f.name.text.clone(),
                                                value,
                                            })
                                        } else {
                                            None
                                        }
                                    })
                                    .collect::<Option<_>>()
                                    .map(|fields| B::Return { fields })
                            } else {
                                None
                            }
                        }
                        _ => None,
                    };
                    items.push((
                        n,
                        matches!(step.kind, Let(_) | Invoke(..)).then_some(n),
                        spec,
                    ))
                }
            }
        }
        let mut result = vec![];
        let mut cursor = outer
            .as_ref()
            .map(|r| r.start + self.text[r.clone()].find('{').unwrap() + 1);
        for (key, binding, spec) in items {
            let mut span = self.span(key);
            // Keep end-of-line notes with their original step.
            if let Some(block) = &outer {
                let rest = &self.text[span.end..block.end - 1];
                let tail = rest.split(['\r', '\n']).next().unwrap_or_default();
                if tail.trim_start().starts_with("//") {
                    span.end += tail.len();
                }
            }
            if let Some(from) = cursor {
                self.comments(&mut result, from, span.start);
                cursor = Some(span.end);
            }
            let source = &self.text[span.clone()];
            let step = if let Some(step) = spec
                && !source.contains("//")
            {
                step
            } else {
                // A locked compound step owns its entire source, including any
                // unsupported children already visited while building the tree.
                self.fragments
                    .retain(|id, _| id.parse::<usize>().ok().is_none_or(|i| !span.contains(&i)));
                self.original(
                    offset(self.text, &key.pos).to_string(),
                    source.to_owned(),
                    binding,
                )
            };
            result.push(step)
        }
        if let (Some(from), Some(span)) = (cursor, outer) {
            self.comments(&mut result, from, span.end - 1)
        }
        result
    }
    fn comments(&mut self, out: &mut Vec<StepSpec>, start: usize, end: usize) {
        let source = self.text[start..end].trim();
        if !source.is_empty() {
            out.push(self.original(format!("comment-{start}"), source.into(), None))
        }
    }
}
fn views(doc: &Document, file: &str, text: &str) -> Vec<AlgorithmView> {
    let mut ranges = parser::Ranges::new();
    parser::parse_with_ranges(file, text, Some(&mut ranges));
    let mut result = vec![];
    for n in doc.nodes().filter(|n| n.name.pos.file == file) {
        let (name, scenario, operation, body) = match &n.kind {
            Scenario(origin, steps) => (
                n.name.text.clone(),
                Some(n.name.s().rsplit('.').next().unwrap().to_owned()),
                origin.as_ref().map(ToString::to_string),
                Body::Scenario(steps),
            ),
            Implement(t, steps) => (
                t.to_string(),
                None,
                Some(t.to_string()),
                Body::Implementation(steps),
            ),
            _ => continue,
        };
        let mut reader = Reader {
            text,
            ranges: &ranges,
            doc,
            fragments: Map::new(),
        };
        let range = reader.span(&n.name);
        let steps = reader.body(body, Some(range.clone()));
        result.push(AlgorithmView {
            name,
            location: n.name.pos.clone(),
            source: text[range.clone()].to_owned(),
            range,
            algorithm: AlgorithmSpec {
                existing: Some(format!("{}:{}", n.name.pos.line, n.name.pos.column)),
                scenario,
                operation,
                steps,
            },
            fragments: reader.fragments,
        });
    }
    result
}
impl Workspace {
    pub fn algorithms(&self) -> Vec<AlgorithmView> {
        if !self.document().valid() {
            return vec![];
        }
        let files: Set<_> = self
            .document()
            .nodes()
            .filter(|n| matches!(n.kind, Scenario(..) | Implement(..)))
            .map(|n| &n.name.pos.file)
            .collect();
        files
            .into_iter()
            .flat_map(|file| views(self.document(), file, &self.sources[file]))
            .collect()
    }
}

fn path(value: &str) -> Result<String> {
    for part in value.split('.') {
        identifier(part)?;
    }
    Ok(format!(":{value}"))
}
impl Operand {
    fn source(&self) -> Result<String> {
        use OperandKind::*;
        let v = self.value.as_str();
        Ok(match self.kind {
            Reference => path(v)?,
            Present => format!("present({})", path(v)?),
            Missing => format!("missing({})", path(v)?),
            Not => format!("not({})", path(v)?),
            Number
                if regex::Regex::new(r"^-?[0-9]+(\.[0-9]+)?$")
                    .unwrap()
                    .is_match(v) =>
            {
                v.into()
            }
            Bool if matches!(v, "true" | "false") => v.into(),
            Null => "null".into(),
            Variant => identifier(v)?.into(),
            String => serde_json::to_string(v)?,
            _ => return Err(invalid("Некорректное значение")),
        })
    }
}

struct Writer<'a> {
    project: &'a Project,
    file: &'a str,
    nl: &'static str,
    imports: Set<(String, String)>,
    fragments: Map<String, Fragment>,
}
impl Writer<'_> {
    fn operation(&mut self, target: &str) -> Result<String> {
        let (module, operation) = target
            .rsplit_once('.')
            .ok_or_else(|| invalid("Выберите операцию"))?;
        let (token, ops) = architecture::module(&self.project.document, module)?;
        if !ops.iter().any(|op| op.name.s() == operation) {
            return Err(invalid("Операция не найдена"));
        }
        let name = token.s().rsplit('.').next().unwrap();
        let pkg = &self.project.files[&token.pos.file];
        if pkg != &self.project.files[self.file]
            && !self
                .project
                .document
                .index
                .imports
                .iter()
                .any(|(at, to)| at.pos.file == self.file && to.pos == token.pos)
        {
            self.imports.insert((pkg.clone(), name.into()));
        }
        Ok(format!("{name}.{operation}"))
    }
    fn block(&mut self, steps: &[StepSpec], depth: usize) -> Result<String> {
        if steps.is_empty() {
            return Ok("{}".into());
        }
        let nl = self.nl;
        let pad = "    ".repeat(depth);
        let mut body = String::from("{");
        for step in steps {
            body.push_str(&format!("{nl}{pad}    {}", self.step(step, depth + 1)?));
        }
        Ok(format!("{body}{nl}{pad}}}"))
    }
    fn step(&mut self, step: &StepSpec, depth: usize) -> Result<String> {
        use StepSpec as B;
        Ok(match step {
            B::Original { key } => {
                self.fragments
                    .remove(key)
                    .ok_or_else(|| invalid("Устаревший фрагмент"))?
                    .source
            }
            B::Call {
                operation,
                result,
                args,
            } => {
                let target = self.operation(operation)?;
                if let Some(result) = result {
                    let values = args
                        .iter()
                        .map(Operand::source)
                        .collect::<Result<Vec<_>>>()?
                        .join(", ");
                    format!("let {} = {target}({values})", identifier(result)?)
                } else if args.is_empty() {
                    format!("call {target}")
                } else {
                    return Err(invalid("Нужен результат вызова"));
                }
            }
            B::Let { name, value } => format!("let {} = {}", identifier(name)?, value.source()?),
            B::When { condition, body } => {
                if body.is_empty() {
                    return Err(invalid("Добавьте хотя бы один шаг в условие"));
                }
                format!("when {} {}", condition.source()?, self.block(body, depth)?)
            }
            B::Match { reference, arms } => {
                let nl = self.nl;
                let pad = "    ".repeat(depth);
                let mut code = format!("match {} {{", path(reference)?);
                for arm in arms {
                    code.push_str(&format!(
                        "{nl}{pad}    {} => {}",
                        identifier(&arm.variant)?,
                        self.block(&arm.steps, depth + 1)?
                    ))
                }
                format!("{code}{nl}{pad}}}")
            }
            B::Return { fields } => {
                let values = fields
                    .iter()
                    .map(|f| Ok(format!("{} = {}", identifier(&f.name)?, f.value.source()?)))
                    .collect::<Result<Vec<_>>>()?;
                if values.is_empty() {
                    "return {}".into()
                } else {
                    format!("return {{ {} }}", values.join(", "))
                }
            }
        })
    }
}
pub(super) fn save(
    p: &Project,
    sources: &mut Sources,
    file: &str,
    spec: &AlgorithmSpec,
) -> Result<()> {
    let file = destination(p, None, Some(file))?;
    let text = sources.get_mut(file).unwrap();
    let mut writer = Writer {
        project: p,
        file,
        nl: newline(text),
        imports: Set::new(),
        fragments: Map::new(),
    };
    let mut range = None;
    if spec.existing.is_some() {
        let view = views(&p.document, file, text)
            .into_iter()
            .find(|v| v.algorithm.existing == spec.existing)
            .ok_or_else(|| invalid("Алгоритм не найден"))?;
        if view.algorithm.scenario != spec.scenario || view.algorithm.operation != spec.operation {
            return Err(invalid("Изменён заголовок алгоритма"));
        }
        writer.fragments = view.fragments;
        range = Some(view.range);
    }
    let target = spec
        .operation
        .as_deref()
        .map(|s| writer.operation(s))
        .transpose()?;
    let header = match (&spec.scenario, target) {
        (Some(name), t) => format!(
            "scenario {}{}",
            identifier(name)?,
            t.map_or(String::new(), |v| format!(" for {v}"))
        ),
        (None, Some(t)) => format!("implement {t}"),
        _ => return Err(invalid("Выберите операцию")),
    };
    let code = format!("{header} {}", writer.block(&spec.steps, 0)?);
    if !writer.fragments.is_empty() {
        return Err(invalid("Нельзя удалить неподдерживаемый фрагмент"));
    }
    if let Some(range) = range {
        text.replace_range(range, &code)
    } else {
        append(text, file, &code)
    }
    for (pkg, name) in writer.imports {
        append(text, file, &format!("import {pkg} {{ {name} }}"))
    }
    if !parser::parse(file, text).nodes().any(|n| match &n.kind {
        Scenario(..) => Some(n.name.s()) == spec.scenario.as_deref(),
        Implement(t, _) => spec.scenario.is_none() && header == format!("implement {t}"),
        _ => false,
    }) {
        return Err(invalid(
            "Не удалось записать алгоритм. Проверьте разметку и заполнение блоков",
        ));
    }
    Ok(())
}
