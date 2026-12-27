//! Presentation metadata only. No annotations participate in name resolution or tracing.
use super::*;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd)]
pub enum Language {
    #[default]
    Ru,
    En,
}
impl std::str::FromStr for Language {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        match s {
            "ru" => Ok(Self::Ru),
            "en" => Ok(Self::En),
            _ => Err(format!("Неизвестный язык «{s}», ожидается ru или en")),
        }
    }
}
impl Language {
    pub(crate) fn pick<'a>(self, ru: &'a str, en: &'a str) -> &'a str {
        match self {
            Self::Ru => ru,
            Self::En => en,
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct Annotations {
    data: Map<Pos, Map<Language, Annotation>>,
    pub errors: Vec<String>,
}
#[derive(Debug, Default)]
pub(crate) struct Annotation {
    pub label: Option<String>,
    pub notes: Vec<String>,
}
impl Annotations {
    pub fn extend(&mut self, other: Self) {
        self.data.extend(other.data);
        self.errors.extend(other.errors);
    }
    pub fn get(&self, at: &Token, lang: Language) -> Option<&Annotation> {
        self.data.get(&at.pos)?.get(&lang)
    }
    pub fn add(&mut self, pos: &Pos, operation: bool, c: Token) {
        let invalid = || format!("{}: ожидается @label или @note, язык ru/en и текст", c.pos);
        let Some((kind, rest)) = c.s().split_once(char::is_whitespace) else {
            self.errors.push(invalid());
            return;
        };
        let Some((lang, value)) = rest.trim_start().split_once(char::is_whitespace) else {
            self.errors.push(invalid());
            return;
        };
        let Ok(lang) = lang.parse() else {
            self.errors.push(invalid());
            return;
        };
        let item = self
            .data
            .entry(pos.clone())
            .or_default()
            .entry(lang)
            .or_default();
        match kind {
            "@note" if operation => self
                .errors
                .push(format!("{}: @note допустим только перед шагом", c.pos)),
            "@note" => item.notes.push(value.trim().into()),
            _ if item.label.is_some() => self
                .errors
                .push(format!("{}: повторный @label для одного языка", c.pos)),
            _ => item.label = Some(value.trim().into()),
        }
    }
}

#[derive(Default, Debug)]
pub struct SequenceRenderOptions<'a> {
    pub diagram: DiagramOptions,
    pub language: Language,
    pub dictionary: Option<&'a SequenceDictionary>,
}

#[derive(Default, Debug)]
pub struct SequenceDictionary(Map<Language, Translations>);
#[derive(Default, Debug)]
pub(crate) struct Translations {
    pub operations: Map<String, String>,
    templates: Map<String, String>,
}

const TEMPLATES: &[(&str, &str, &str)] = &[
    ("call", "Вызвать {operation}", "Call {operation}"),
    ("return", "Вернуть результат", "Return result"),
    ("prepare", "Подготовить {type}", "Prepare {type}"),
    ("calculate", "Вычислить {name}", "Calculate {name}"),
    (
        "assign",
        "Сохранить {value} в {name}",
        "Store {value} in {name}",
    ),
    (
        "select",
        "Получить данные из {table}",
        "Read data from {table}",
    ),
    ("update", "Обновить {table}", "Update {table}"),
    ("add", "Добавить элемент в {list}", "Add item to {list}"),
    (
        "remove",
        "Удалить элементы из {list}",
        "Remove items from {list}",
    ),
    ("filter", "Отфильтровать {list}", "Filter {list}"),
    ("sum", "Суммировать {list}", "Sum {list}"),
    (
        "loop",
        "Для каждого {item} из {list}",
        "For each {item} in {list}",
    ),
    ("nonempty", "{value} не пуст", "{value} is not empty"),
    ("present", "{value} указан", "{value} is present"),
    ("missing", "{value} отсутствует", "{value} is missing"),
    ("is_null", "{value} равен null", "{value} is null"),
    ("eq", "{left} равен {right}", "{left} equals {right}"),
    ("lt", "{left} меньше {right}", "{left} is less than {right}"),
    ("and", "{left} и {right}", "{left} and {right}"),
    ("or", "{left} или {right}", "{left} or {right}"),
    ("not", "не ({value})", "not ({value})"),
    ("variant", "{value} — {variant}", "{value} — {variant}"),
    ("function", "Результат {function}", "Result of {function}"),
];

fn template(key: &str, lang: Language) -> Option<&'static str> {
    TEMPLATES
        .iter()
        .find(|t| t.0 == key)
        .map(|(_, ru, en)| lang.pick(ru, en))
}

// Interpolate in one pass so braces inside values never become placeholders.
fn interpolate(
    pattern: &str,
    mut value: impl FnMut(&str) -> Option<String>,
) -> Result<String, String> {
    let mut out = String::new();
    let mut rest = pattern;
    while let Some(i) = rest.find(['{', '}']) {
        out.push_str(&rest[..i]);
        let (key, tail) = rest[i..]
            .strip_prefix('{')
            .and_then(|s| s.split_once('}'))
            .ok_or("Неверные скобки шаблона")?;
        out.push_str(&value(key).ok_or_else(|| format!("Неизвестный параметр {{{key}}}"))?);
        rest = tail;
    }
    out.push_str(rest);
    Ok(out)
}

impl SequenceDictionary {
    pub fn from_toml(source: &str) -> Result<Self, String> {
        let doc = toml_edit::Document::parse(source.to_owned()).map_err(|e| e.to_string())?;
        let mut dict = Self::default();
        for (locale, sections) in doc.iter() {
            let lang = locale.parse()?;
            let tr = dict.0.entry(lang).or_default();
            for (section, items) in sections
                .as_table_like()
                .ok_or("Ожидается таблица языка")?
                .iter()
            {
                let target = match section {
                    "operations" => &mut tr.operations,
                    "templates" => &mut tr.templates,
                    _ => return Err(format!("Неизвестный раздел {locale}.{section}")),
                };
                for (key, item) in items
                    .as_table_like()
                    .ok_or("Ожидается таблица переводов")?
                    .iter()
                {
                    let path = format!("{locale}.{section}.{key}");
                    let text = item
                        .as_str()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .ok_or_else(|| format!("{path}: ожидается непустая строка"))?;
                    if section == "templates" {
                        let base = template(key, lang)
                            .ok_or_else(|| format!("Неизвестный шаблон {path}"))?;
                        interpolate(text, |name| {
                            base.contains(&format!("{{{name}}}")).then(String::new)
                        })
                        .map_err(|e| format!("{path}: {e}"))?;
                    }
                    target.insert(key.into(), text.into());
                }
            }
        }
        Ok(dict)
    }
}

pub(crate) struct Text<'a> {
    pub lang: Language,
    pub annotations: &'a Annotations,
    translations: Option<&'a Translations>,
}
impl<'a> Text<'a> {
    pub fn new(doc: &'a Document, options: &SequenceRenderOptions<'a>) -> Self {
        Self {
            lang: options.language,
            annotations: &doc.annotations,
            translations: options.dictionary.and_then(|d| d.0.get(&options.language)),
        }
    }
    pub fn label(&self, at: &Token) -> Option<&str> {
        self.annotations.get(at, self.lang)?.label.as_deref()
    }
    pub fn operation(&self, op: &Token, full: &str) -> String {
        self.translations
            .and_then(|t| t.operations.get(full))
            .map(String::as_str)
            .or_else(|| self.label(op))
            .map(str::to_owned)
            .unwrap_or_else(|| self.format("call", &[("operation", full)]))
    }
    pub fn format(&self, key: &str, args: &[(&str, &str)]) -> String {
        let pattern = self
            .translations
            .and_then(|t| t.templates.get(key))
            .map(String::as_str)
            .unwrap_or_else(|| template(key, self.lang).expect("built-in template"));
        interpolate(pattern, |name| {
            args.iter().find(|a| a.0 == name).map(|a| a.1.to_owned())
        })
        .expect("validated template")
    }
    pub fn one(&self, key: &str, param: &str, value: &str) -> String {
        self.format(key, &[(param, value)])
    }
    pub fn binding(&self, name: &Token, e: &Expr) -> String {
        match e {
            Expr::Object(Some(t), _) => self.one("prepare", "type", t.s()),
            Expr::Value(r, None, _) => {
                self.format("assign", &[("value", &reference(r)), ("name", name.s())])
            }
            Expr::Value(r, Some(_), None) => self.one("sum", "list", &reference(r)),
            Expr::Filter(r, ..) => self.one("filter", "list", &reference(r)),
            Expr::Select(a) => self.one("select", "table", a.table.s()),
            Expr::Call(t, ..) => self.one("call", "operation", t.s()),
            _ => self.one("calculate", "name", name.s()),
        }
    }
    pub fn condition(&self, e: &Expr) -> String {
        match e {
            Expr::Function(f, args, _) => match (f.s(), args.as_slice()) {
                (key @ ("and" | "or" | "eq" | "lt"), [a, b]) => {
                    let operand = |arg: &Expr| {
                        let text = self.condition(arg);
                        if matches!(arg,Expr::Function(op,..) if matches!(op.s(),"and"|"or")) {
                            format!("({text})")
                        } else {
                            text
                        }
                    };
                    self.format(key, &[("left", &operand(a)), ("right", &operand(b))])
                }
                (key @ ("present" | "missing" | "is_null" | "not"), [a]) => {
                    self.one(key, "value", &self.condition(a))
                }
                _ => self.one("function", "function", f.s()),
            },
            Expr::Literal(t) | Expr::Variant(t) => t.to_string(),
            Expr::Value(r, None, _) => reference(r),
            Expr::Value(r, Some(_), None) => self.one("sum", "list", &reference(r)),
            Expr::Value(r, Some(op), Some(rhs)) => {
                format!("{} {} {}", reference(r), op, reference(rhs))
            }
            Expr::Call(t, ..) => self.one("function", "function", t.s()),
            Expr::Filter(r, ..) => self.one("filter", "list", &reference(r)),
            Expr::Select(a) => self.one("select", "table", a.table.s()),
            Expr::Object(Some(t), _) => t.to_string(),
            _ => self
                .lang
                .pick("Условие выполнено", "Condition holds")
                .into(),
        }
    }
}
pub(crate) fn reference(r: &Ref) -> String {
    r.to_string().trim_start_matches(':').into()
}
