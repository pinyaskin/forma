use super::*;
mod flowchart;
mod integrations;
mod logical;
mod sequence;
mod services;
fn escape(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\n' => out.push_str("<br>"),
            '\r' => out.push_str("&#13;"),
            '\\' | '`' | '|' | '*' | '_' | '[' | ']' | '~' | '!' => {
                out.push('\\');
                out.push(c)
            }
            _ => out.push(c),
        }
    }
    out
}
fn code(s: impl Display) -> String {
    let s = s.to_string();
    if s.contains(['`', '|', '\r', '\n']) {
        format!("<code>{}</code>", escape(&s))
    } else {
        format!("`{s}`")
    }
}
fn http(v: &Token, p: &Token) -> String {
    code(format!("{v} {}", p.decoded()))
}
fn table(label: &str, rows: &str) -> String {
    format!(
        "**{label}**\n\nПоле | Тип | Обязательно | Источник | Ограничения | Подпись\n--- | --- | --- | --- | --- | ---\n{rows}"
    )
}
fn constraint(n: impl Display) -> String {
    format!("длина ≤ {n}")
}
impl Access {
    fn predicate(&self) -> String {
        code(format!("{} = {}", self.key, self.by))
    }
}
impl Document {
    pub fn render(&self) -> Result<String, &'static str> {
        if !self.valid() {
            return Err("Ошибки анализа");
        }
        let mut result = String::new();
        let mut prev = 0;
        for b in &self.blocks {
            result.push_str(&self.source[prev..b.start]);
            result.push_str(&self.sequence(&b.nodes));
            prev = b.end
        }
        result.push_str(&self.source[prev..]);
        Ok(result)
    }
    fn sequence(&self, nodes: &[Node]) -> String {
        let example = nodes.iter().any(|n| matches!(n.kind, Json(_)));
        nodes
            .iter()
            .filter(|n| !example || !matches!(n.kind, Let(_) | Loop(..) | Add(..)))
            .map(|n| self.node(n))
            .collect::<Vec<_>>()
            .join("\n\n")
    }
    fn fields(&self, label: &str, fs: &[Field], default: &str) -> String {
        let rows = fs
            .iter()
            .map(|f| {
                let source = if !f.sources.is_empty() {
                    f.sources
                        .iter()
                        .map(|t| {
                            if t.s() == "or" {
                                "или".into()
                            } else {
                                escape(t.s())
                            }
                        })
                        .collect::<Vec<_>>()
                        .join(" ")
                } else if let Some(s) = &f.storage {
                    code(if let Some(w) = &f.width {
                        format!("{s}({w})")
                    } else {
                        s.to_string()
                    })
                } else {
                    default.into()
                };
                let mut limits = vec![];
                if let Some(j) = &f.json {
                    limits.push(format!("JSON {}", code(j)))
                }
                if let Some(v) = &f.default {
                    limits.push(format!("по умолчанию {}", code(v)))
                }
                let required = if f.optional || f.default.is_some() {
                    "нет"
                } else {
                    "да"
                };
                if f.pk {
                    limits.push("первичный ключ".into())
                }
                if let Some(n) = self.limits.get(f.ty.s()) {
                    limits.push(constraint(n))
                }
                if limits.is_empty() {
                    limits.push("—".into())
                }
                let title = f
                    .title
                    .as_ref()
                    .map_or_else(|| "—".into(), |t| escape(&t.decoded()));
                format!(
                    "{} | {} | {required} | {source} | {} | {title}",
                    code(&f.name),
                    code(Type::new(f.ty.s(), f.depth)),
                    limits.join(", ")
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        table(label, &rows)
    }
    fn steps(&self, steps: &[Node], nested: bool) -> String {
        steps
            .iter()
            .enumerate()
            .map(|(i, n)| {
                let prefix = if nested {
                    "- ".into()
                } else {
                    format!("{}. ", i + 1)
                };
                format!(
                    "{prefix}{}",
                    self.node(n)
                        .replace('\n', &format!("\n{}", " ".repeat(prefix.len())))
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
    fn node(&self, n: &Node) -> String {
        let id = code(&n.name);
        match &n.kind {
            Transport(t, _) => format!(
                "**Контракт {}**\n\n{}",
                code(t),
                code(self.index.transports[&t.to_string()].summary())
            ),
            Implement(t, body) => {
                format!("**Реализация {}**\n\n{}", code(t), self.steps(body, false))
            }
            Invoke(t, args) => format!(
                "{id} = {}",
                code(format!(
                    "{t}({})",
                    args.iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(", ")
                ))
            ),
            Return(e) => format!("Вернуть {}.", code(e)),
            Match(r, arms) => format!(
                "Проверить {}\n{}",
                code(r),
                arms.iter()
                    .map(|(v, steps)| format!("- {}\n{}", code(v), self.steps(steps, true)))
                    .collect::<Vec<_>>()
                    .join("\n")
            ),
            Service { owners, modules } => services::describe(&n.name, owners, modules),
            Enum(_) | Module(_) | Scenario(..) => logical::describe(n),
            Alias(t, d, max) => table(
                &format!("Тип {id}"),
                &format!(
                    "{id} | {} | да | — | {} | —",
                    code(Type::new(t.s(), *d)),
                    max.as_ref().map_or_else(|| "—".into(), constraint)
                ),
            ),
            Entity(fs) => self.fields(&format!("Сущность {id}"), fs, "—"),
            Input(fs) => self.fields("Входные данные", fs, "вход"),
            Table(fs) => self.fields(&format!("Таблица {id}"), fs, "—"),
            Resource(k, m) => format!("**Ресурс {id} ({k})**\n\n{}", self.sequence(m)),
            Endpoint(v, p, input, _) | Contract(v, p, input, _) => {
                let last = match &n.kind {
                    Endpoint(_, _, _, out) => self.fields("Ответ HTTP 200", out, "ответ"),
                    Contract(_, _, _, steps) => self.steps(steps, false),
                    _ => unreachable!(),
                };
                format!(
                    "**{id} · {}**\n\n{}\n\n{last}",
                    http(v, p),
                    self.fields("Входные данные", input, "вход")
                )
            }
            Branch(r, steps) => {
                let cond = r.as_ref().map_or_else(
                    || "Если структура входных данных неверна".into(),
                    |r| format!("Если список {} не пуст", code(r)),
                );
                format!("{cond}, выполнить\n{}", self.steps(steps, true))
            }
            Loop(r, steps) => format!(
                "Для каждого {id} из {} по порядку выполнить\n{}",
                code(r),
                self.steps(steps, true)
            ),
            Remove(ids, target) => format!(
                "Локально удалить из {} все вхождения элементов {}, сохранив порядок остальных.",
                code(target),
                code(ids)
            ),
            Update(a, v) => format!(
                "Обновить {} значением {} по {}.",
                code(format!("{}.{}", a.table, a.column)),
                code(v),
                a.predicate()
            ),
            Json(_) => format!("```json\n{}\n```", self.examples[&n.name]),
            When(e, steps) => format!("Если {}, выполнить\n{}", code(e), self.steps(steps, true)),
            Add(r, e) => format!("Добавить в {} строку {}.", code(r), code(e)),
            Response(t, body, headers) => format!(
                "Вернуть HTTP {t}{}{} и завершить обработку.",
                body.as_ref()
                    .map(|r| format!(" с телом {}", code(r)))
                    .unwrap_or_default(),
                headers
                    .as_ref()
                    .map(|h| format!(" и заголовками {}", code(h)))
                    .unwrap_or_default()
            ),
            Let(e) => match e.as_ref() {
                Expr::Variant(_)
                | Expr::Object(..)
                | Expr::Function(..)
                | Expr::Literal(_)
                | Expr::Array(_) => {
                    format!("{id} = {}.", code(e))
                }
                Expr::Value(r, None, _) => format!("{id} = {}.", code(r)),
                Expr::Value(r, Some(_), None) => format!("{id} = сумма {}.", code(r)),
                Expr::Value(r, Some(op), Some(rhs)) if op.s() == "except" => format!(
                    "В {id} сохранить {} без всех вхождений элементов {}, сохранив порядок.",
                    code(r),
                    code(rhs)
                ),
                Expr::Value(r, Some(op), Some(rhs)) => {
                    format!("{id} = {} {op} {}.", code(r), code(rhs))
                }
                Expr::Filter(r, f, op, values, other) => {
                    let v = other.as_ref().map_or_else(
                        || values.iter().map(Token::s).collect::<Vec<_>>().join(", "),
                        ToString::to_string,
                    );
                    let pred = match op.s() {
                        "in" if other.is_some() => format!("∈ {v}"),
                        "in" => format!("∈ {{{v}}}"),
                        "!=" => format!("≠ {v}"),
                        _ => format!("= {v}"),
                    };
                    format!(
                        "В {id} оставить элементы {}, для которых {}.",
                        code(r),
                        code(format!("{f} {pred}"))
                    )
                }
                Expr::Select(a) => format!(
                    "Получить {} из {} по {} и сохранить в {id}.",
                    code(&a.column),
                    code(&a.table),
                    a.predicate()
                ),
                Expr::Call(t, args, path) => {
                    let (v, p, fs) = self
                        .nodes()
                        .find_map(|n| {
                            if let Resource(_, members) = &n.kind {
                                members.iter().find_map(|m| {
                                    if let Endpoint(v, p, fs, _) = &m.kind
                                        && m.name.text == t.text
                                    {
                                        Some((v, p, fs))
                                    } else {
                                        None
                                    }
                                })
                            } else {
                                None
                            }
                        })
                        .unwrap();
                    let params = fs
                        .iter()
                        .zip(args)
                        .map(|(f, r)| code(format!("{} = {r}", f.name)))
                        .collect::<Vec<_>>()
                        .join(", ");
                    let out = if path.is_empty() {
                        "ответ".into()
                    } else {
                        format!(
                            "поле {} ответа",
                            code(path.iter().map(Token::s).collect::<Vec<_>>().join("."))
                        )
                    };
                    format!("Вызвать {} с {params}. Сохранить {out} в {id}.", http(v, p))
                }
            },
        }
    }
}

impl Display for Expr {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        use Expr::*;
        fn join<T: Display>(v: &[T]) -> String {
            v.iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        }
        match self {
            Variant(t) | Literal(t) => write!(f, "{t}"),
            Array(items) => write!(f, "[{}]", join(items)),
            Object(ty, fields) => {
                if let Some(t) = ty {
                    write!(f, "{t} ")?
                }
                write!(f, "{{ ")?;
                for (i, a) in fields.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?
                    }
                    write!(f, "{} = {}", a.name, a.value)?;
                    if let Some(c) = &a.condition {
                        write!(f, " if {c}")?
                    }
                }
                write!(f, " }}")
            }
            Function(t, args, path) => write!(
                f,
                "{t}({}){}",
                join(args),
                path.iter().map(|p| format!(".{p}")).collect::<String>()
            ),
            Call(t, args, path) => write!(
                f,
                "{t}({}){}",
                join(args),
                path.iter().map(|p| format!(".{p}")).collect::<String>()
            ),
            Value(r, None, _) => write!(f, "{r}"),
            Value(r, Some(op), None) => write!(f, "{op} {r}"),
            Value(r, Some(op), Some(rhs)) => write!(f, "{r} {op} {rhs}"),
            Filter(r, k, op, vs, v) => write!(
                f,
                "{r} where {k} {op} {}",
                v.as_ref()
                    .map(ToString::to_string)
                    .unwrap_or_else(|| if op.s() == "in" {
                        format!("[{}]", join(vs))
                    } else {
                        join(vs)
                    })
            ),
            Select(a) => write!(
                f,
                "select {} from {} where {} = {}",
                a.column, a.table, a.key, a.by
            ),
        }
    }
}
