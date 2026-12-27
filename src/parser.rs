use super::*;
mod transport_syntax;
use pulldown_cmark::{CodeBlockKind, Event, Parser, Tag};
use regex::Regex;
use std::sync::LazyLock;

static TOKEN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#""(?:[^"\\\x00-\x1f]|\\(?:["\\/bfnrt]|u[0-9a-fA-F]{4}))*"|//.*|!=|<=|@title|@json|[A-Za-z_][A-Za-z_0-9]*|-?[0-9]+(?:\.[0-9]+)?|."#).unwrap()
});
pub(crate) static NEWLINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\r\n?|\n").unwrap());

pub(crate) fn contains_comment(source: &str) -> bool {
    TOKEN
        .find_iter(source)
        .any(|m| m.as_str().starts_with("//"))
}

pub fn compile(file: &str, source: &str) -> Document {
    let mut doc = parse(file, source);
    if file.ends_with(".toml") {
        let at = Token {
            text: file.into(),
            pos: Pos {
                file: file.into(),
                line: 1,
                column: 1,
            },
        };
        doc.report(
            "E001",
            &at,
            "Для сборки проекта используйте load_project",
            None,
        );
    }
    for import in std::mem::take(&mut doc.imports) {
        doc.report(
            "E101",
            &import.package,
            "Для import нужен проект forma.toml",
            None,
        );
    }
    if doc.valid() {
        analyze::run(&mut doc)
    }
    doc.diagnostics
        .sort_by_key(|d| (d.pos.line, d.pos.column, d.code));
    doc
}

pub(super) fn parse(file: &str, source: &str) -> Document {
    parse_with_ranges(file, source, None)
}

// First and last source tokens, keyed by the declared name's original position.
pub(super) type Ranges = Map<Pos, (Token, Token)>;
pub(super) fn parse_with_ranges(
    file: &str,
    source: &str,
    mut ranges_out: Option<&mut Ranges>,
) -> Document {
    let mut doc = Document {
        file: file.into(),
        source: source.into(),
        ..Default::default()
    };
    let lines: Vec<_> = NEWLINE.split(source).collect();
    let mut offsets = vec![0];
    offsets.extend(NEWLINE.find_iter(source).map(|m| m.end()));
    let mut ranges = vec![];
    if file.ends_with(".form") {
        ranges.push((0, lines.len(), 0, source.len()))
    } else {
        let mut depth = 0;
        for (event, span) in Parser::new(source).into_offset_iter() {
            match event {
                Event::Start(tag) => {
                    if depth == 0
                        && let Tag::CodeBlock(CodeBlockKind::Fenced(info)) = tag
                        && info.trim() == "forma"
                    {
                        let first = offsets.partition_point(|i| *i <= span.start) - 1;
                        let last = offsets.partition_point(|i| *i < span.end) - 1;
                        let open = lines[first].trim_start();
                        let fence = &open[..open.len() - open.trim_start_matches(['~', '`']).len()];
                        let close = lines[last].trim();
                        if first == last
                            || fence.is_empty()
                            || !close.starts_with(fence)
                            || !close.bytes().all(|b| b == fence.as_bytes()[0])
                            || lines[last].len() - lines[last].trim_start().len() > 3
                        {
                            let at = Token {
                                text: fence.into(),
                                pos: Pos {
                                    file: file.into(),
                                    line: first + 1,
                                    column: lines[first].len() - open.len() + 1,
                                },
                            };
                            doc.report(
                                "E001",
                                &at,
                                format!("Ожидалось закрытие {fence}, получен конец файла"),
                                None,
                            )
                        } else {
                            ranges.push((
                                first + 1,
                                last,
                                offsets[first],
                                offsets[last] + lines[last].len(),
                            ))
                        }
                    }
                    depth += 1;
                }
                Event::End(_) => depth -= 1,
                _ => (),
            }
        }
    }
    for (first, last, start, end) in ranges {
        let mut tokens = vec![];
        let mut comments = Map::new();
        for (i, line) in lines.iter().enumerate().take(last).skip(first) {
            let mut column = 1;
            for m in TOKEN.find_iter(line).map(|m| m.as_str()).chain(["\n"]) {
                if let Some(comment) = m.strip_prefix("//") {
                    if line.trim_start() == m
                        && matches!(comment.split_whitespace().next(), Some("@label" | "@note"))
                    {
                        comments.insert(
                            i + 1,
                            Token {
                                text: comment.trim().into(),
                                pos: Pos {
                                    file: file.into(),
                                    line: i + 1,
                                    column,
                                },
                            },
                        );
                    }
                    continue;
                }
                if m == "\n" || !m.trim().is_empty() {
                    tokens.push(Token {
                        text: m.into(),
                        pos: Pos {
                            file: file.into(),
                            line: i + 1,
                            column,
                        },
                    })
                }
                column += m.chars().count();
            }
        }
        tokens.push(Token {
            text: "конец блока".into(),
            pos: Pos {
                file: file.into(),
                line: last + 1,
                column: 1,
            },
        });
        let mut p = Syntax {
            comments,
            annotations: &mut doc.annotations,
            ranges: ranges_out.as_deref_mut(),
            tokens,
            i: 0,
            implementing: false,
        };
        match p.file(&mut doc.imports) {
            Ok(nodes) => {
                for c in p.comments.into_values() {
                    p.annotations
                        .errors
                        .push(format!("{}: директива без операции или шага", c.pos));
                }
                doc.blocks.push(Block { start, end, nodes });
            }
            Err((code, msg)) => {
                let at = p.tokens[p.i].clone();
                doc.report(code, &at, msg, None)
            }
        }
    }
    doc
}

type Parsed<T> = Result<T, (&'static str, String)>;
struct Syntax<'a> {
    comments: Map<usize, Token>,
    annotations: &'a mut sequence_text::Annotations,
    ranges: Option<&'a mut Ranges>,
    implementing: bool,
    tokens: Vec<Token>,
    i: usize,
}
impl Syntax<'_> {
    // Only the first statement on a line can own preceding directives.
    fn annotate(&mut self, start: usize, target: &Token, operation: bool) {
        if self.comments.is_empty() || (start > 0 && self.tokens[start - 1].s() != "\n") {
            return;
        }
        let mut line = self.tokens[start].pos.line;
        let mut group = vec![];
        while let Some(c) = self.comments.remove(&(line - 1)) {
            group.push(c);
            line -= 1;
        }
        for c in group.into_iter().rev() {
            self.annotations.add(&target.pos, operation, c);
        }
    }

    fn record(&mut self, name: &Token, start: usize) {
        if let Some(ranges) = &mut self.ranges {
            ranges.insert(
                name.pos.clone(),
                (self.tokens[start].clone(), self.tokens[self.i - 1].clone()),
            );
        }
    }
    fn s(&self) -> &str {
        self.tokens[self.i].s()
    }
    fn take(&mut self) -> Token {
        self.i += 1;
        self.tokens[self.i - 1].clone()
    }
    fn fail<T>(&self, expected: &str) -> Parsed<T> {
        let got = if self.s() == "\n" {
            "конец строки"
        } else {
            self.s()
        };
        Err(("E001", format!("Ожидалось {expected}, получено «{got}»")))
    }
    fn eat(&mut self, s: &str) -> bool {
        if self.s() == s {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn want(&mut self, s: &str) -> Parsed<Token> {
        if s.split('|').any(|v| self.s() == v) {
            Ok(self.take())
        } else {
            self.fail(&s.replace('|', " или "))
        }
    }
    fn lines(&mut self) {
        while self.eat("\n") {}
    }
    fn boundary(&mut self) -> Parsed<()> {
        if !matches!(self.s(), "\n" | "}" | "конец блока") {
            return self.fail("конец строки или }");
        }
        self.lines();
        Ok(())
    }
    fn symbol(&mut self) -> Parsed<Token> {
        if self.s().as_bytes()[0].is_ascii_uppercase() {
            Ok(self.take())
        } else {
            self.id()
        }
    }
    fn id(&mut self) -> Parsed<Token> {
        let s = self.s();
        if s.as_bytes()[0].is_ascii_lowercase() && !s.bytes().any(|c| c.is_ascii_uppercase()) {
            Ok(self.take())
        } else {
            self.fail("имя")
        }
    }
    fn int(&mut self) -> Parsed<Token> {
        if self.number() && !self.s().contains('.') {
            Ok(self.take())
        } else {
            self.fail("целое число")
        }
    }
    fn number(&self) -> bool {
        self.s()
            .trim_start_matches('-')
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_digit)
    }
    fn string(&mut self) -> Parsed<Token> {
        if self.s().starts_with('"') && serde_json::from_str::<String>(self.s()).is_ok() {
            Ok(self.take())
        } else {
            self.fail("строка JSON")
        }
    }
    fn literal(&mut self) -> Parsed<Token> {
        if self.number() || matches!(self.s(), "true" | "false" | "null") {
            Ok(self.take())
        } else {
            self.string()
        }
    }
    fn open(&mut self) -> Parsed<()> {
        self.want("{")?;
        self.lines();
        Ok(())
    }
    fn close(&mut self) -> Parsed<()> {
        self.lines();
        self.want("}")?;
        Ok(())
    }
    fn block<T>(&mut self, mut item: impl FnMut(&mut Self) -> Parsed<T>) -> Parsed<Vec<T>> {
        self.open()?;
        let mut v = vec![];
        loop {
            v.push(item(self)?);
            self.boundary()?;
            if self.eat("}") {
                return Ok(v);
            }
        }
    }
    fn ty(&mut self) -> Parsed<(Token, usize)> {
        let mut depth = 0;
        while self.s() == "list" && self.tokens[self.i + 1].s() == "[" {
            self.i += 2;
            depth += 1
        }
        let t = self.symbol()?;
        for _ in 0..depth {
            self.want("]")?;
        }
        Ok((t, depth))
    }
    fn field(&mut self, mode: &str) -> Parsed<Field> {
        let start = self.i;
        let title = if mode != "table" && self.eat("@title") {
            let t = self.string()?;
            self.lines();
            Some(t)
        } else {
            None
        };
        let json = if mode != "table" && self.eat("@json") {
            let t = self.string()?;
            self.lines();
            Some(t)
        } else {
            None
        };
        let name = self.id()?;
        let pk = mode == "table" && self.eat("primary");
        if pk {
            self.want("key")?;
        }
        let storage = if mode == "table" {
            Some(self.want("varchar|jsonb")?)
        } else {
            None
        };
        let width = if storage.as_ref().is_some_and(|t| t.s() == "varchar") {
            self.want("(")?;
            let n = self.int()?;
            self.want(")")?;
            Some(n)
        } else {
            None
        };
        self.want(":")?;
        let (ty, depth) = self.ty()?;
        let optional = mode != "table" && self.eat("?");
        let mut sources = vec![];
        if mode == "input" && self.eat("from") {
            loop {
                sources.push(self.want("principal|header|cookie|query|path|body")?);
                if self.s().starts_with('"') {
                    sources.push(self.string()?);
                }
                if self.s() != "or" {
                    break;
                }
                sources.push(self.take());
            }
        }
        let default = if mode == "input" && self.eat("default") {
            Some(self.literal()?)
        } else {
            None
        };
        self.record(&name, start);
        Ok(Field {
            name,
            ty,
            depth,
            title,
            optional,
            json,
            sources,
            default,
            pk,
            storage,
            width,
        })
    }
    fn input(&mut self) -> Parsed<Vec<Field>> {
        self.want("input")?;
        self.block(|p| p.field("input"))
    }
    fn endpoint(&mut self) -> Parsed<Node> {
        let verb = self.want("GET|POST")?;
        let path = self.string()?;
        self.want("as")?;
        let name = self.id()?;
        self.open()?;
        let input = self.input()?;
        self.lines();
        self.want("response")?;
        self.want("200")?;
        let output = self.block(|p| p.field("output"))?;
        self.close()?;
        Ok(Node {
            name,
            kind: Endpoint(verb, path, input, output),
        })
    }
    fn items<T>(&mut self, mut parse: impl FnMut(&mut Self) -> Parsed<T>) -> Parsed<Vec<T>> {
        self.open()?;
        let mut items = vec![];
        while !self.eat("}") {
            items.push(parse(self)?);
            self.boundary()?;
        }
        Ok(items)
    }
    fn operation(&mut self) -> Parsed<Operation> {
        let start = self.i;
        self.want("operation")?;
        let name = self.id()?;
        self.annotate(start, &name, true);
        let signature = if self.s() == "{" {
            self.open()?;
            let begin = self.i;
            let input_token = self.want("input")?;
            let input = self.items(|p| p.field("entity"))?;
            self.record(&input_token, begin);
            self.lines();
            let begin = self.i;
            let output_token = self.want("output")?;
            let output = self.items(|p| p.field("entity"))?;
            self.record(&output_token, begin);
            self.close()?;
            Some(Signature { input, output })
        } else {
            None
        };
        self.record(&name, start);
        Ok(Operation { name, signature })
    }
    fn target(&mut self) -> Parsed<Target> {
        let module = self.symbol()?;
        self.want(".")?;
        Ok(Target {
            module,
            operation: self.id()?,
        })
    }
    fn scenario_step(&mut self) -> Parsed<ScenarioStep> {
        let start = self.i;
        let step = self.scenario_item()?;
        use ScenarioStep as S;
        let key = match &step {
            S::Draft(t) => &t.module,
            S::Invoke(name, ..) | S::Let(name, ..) => name,
            S::Match(r, _) => &r.root,
        };
        self.record(key, start);
        Ok(step)
    }
    fn scenario_item(&mut self) -> Parsed<ScenarioStep> {
        use ScenarioStep as S;
        let start = self.i;
        if self.eat("call") {
            let target = self.target()?;
            self.annotate(start, &target.module, false);
            return Ok(S::Draft(target));
        }
        if self.eat("match") {
            let r = self.reference()?;
            self.annotate(start, &r.root, false);
            let arms = self.items(|p| {
                let at = p.i;
                let variant = p.id()?;
                p.annotate(at, &variant, false);
                p.want("=")?;
                p.want(">")?;
                Ok((variant, p.items(Self::scenario_step)?))
            })?;
            return Ok(S::Match(r, arms));
        }
        self.want("let")?;
        let name = self.id()?;
        self.annotate(start, &name, false);
        self.want("=")?;
        if self.tokens.get(self.i + 1).is_some_and(|t| t.s() == ".") {
            let target = self.target()?;
            self.want("(")?;
            Ok(S::Invoke(name, target, self.args(")")?))
        } else {
            Ok(S::Let(name, Box::new(self.expr()?)))
        }
    }
    fn import(&mut self) -> Parsed<project::Import> {
        let mut package = self.id()?;
        while self.eat(".") {
            package.text.push('.');
            package.text.push_str(self.id()?.s());
        }
        self.open()?;
        let mut names = vec![self.symbol()?];
        while self.eat(",") {
            self.lines();
            names.push(self.symbol()?);
        }
        self.lines();
        self.close()?;
        Ok(project::Import { package, names })
    }
    fn file(&mut self, imports: &mut Vec<project::Import>) -> Parsed<Vec<Node>> {
        let mut nodes = vec![];
        self.lines();
        while self.i + 1 < self.tokens.len() {
            if self.eat("import") {
                imports.push(self.import()?);
                self.boundary()?;
                continue;
            }
            nodes.push(match self.s() {
                "service" => {
                    let start = self.i;
                    self.take();
                    let name = self.id()?;
                    let mut owners = vec![];
                    let mut modules = vec![];
                    self.open()?;
                    while !self.eat("}") {
                        if self.eat("owner") {
                            owners.push(self.id()?);
                        } else {
                            self.want("implements")?;
                            modules.push(self.symbol()?);
                        }
                        self.boundary()?;
                    }
                    self.record(&name, start);
                    Node {
                        name,
                        kind: Service { owners, modules },
                    }
                }
                "module" => {
                    let start = self.i;
                    self.take();
                    let name = self.symbol()?;
                    let kind = Module(self.items(Self::operation)?);
                    self.record(&name, start);
                    Node { name, kind }
                }
                "enum" => {
                    self.take();
                    let name = self.symbol()?;
                    self.open()?;
                    let mut variants = vec![self.id()?];
                    while self.eat(",") {
                        self.lines();
                        variants.push(self.id()?)
                    }
                    self.close()?;
                    Node {
                        name,
                        kind: Enum(variants),
                    }
                }
                "scenario" => {
                    let start = self.i;
                    self.take();
                    let name = self.id()?;
                    let origin = if self.eat("for") {
                        Some(self.target()?)
                    } else {
                        None
                    };
                    let kind = Scenario(origin, self.items(Self::scenario_step)?);
                    self.record(&name, start);
                    Node { name, kind }
                }
                "type" => {
                    self.take();
                    let name = self.symbol()?;
                    self.want("=")?;
                    let (t, d) = self.ty()?;
                    let limit = if self.s() == "{" {
                        self.open()?;
                        self.want("length")?;
                        self.want("<=")?;
                        let n = self.int()?;
                        self.close()?;
                        Some(n)
                    } else {
                        None
                    };
                    Node {
                        name,
                        kind: Alias(t, d, limit),
                    }
                }
                "entity" => {
                    let start = self.i;
                    self.take();
                    let name = self.symbol()?;
                    let fields = self.items(|p| p.field("entity"))?;
                    self.record(&name, start);
                    Node {
                        name,
                        kind: Entity(fields),
                    }
                }
                "input" => Node {
                    name: self.tokens[self.i].clone(),
                    kind: Input(self.input()?),
                },
                "resource" => {
                    self.take();
                    let name = self.id()?;
                    self.want(":")?;
                    let kind = self.want("postgres|rest|kafka")?;
                    let members = if kind.s() == "kafka" {
                        self.open()?;
                        self.close()?;
                        vec![]
                    } else if kind.s() == "postgres" {
                        self.block(|p| {
                            p.want("table")?;
                            Ok(Node {
                                name: p.id()?,
                                kind: Table(p.block(|p| p.field("table"))?),
                            })
                        })?
                    } else {
                        self.block(Self::endpoint)?
                    };
                    Node {
                        name,
                        kind: Resource(kind, members),
                    }
                }
                "implement" => {
                    let start = self.i;
                    let name = self.take();
                    let target = self.target()?;
                    self.implementing = true;
                    let steps = self.items(Self::step)?;
                    self.implementing = false;
                    self.record(&name, start);
                    Node {
                        name,
                        kind: Implement(target, steps),
                    }
                }
                "contract" if self.tokens.get(self.i + 2).is_some_and(|t| t.s() == ".") => {
                    let start = self.i;
                    let name = self.take();
                    let target = self.target()?;
                    let wire = self.transport()?;
                    self.record(&name, start);
                    Node {
                        name,
                        kind: Transport(target, Box::new(wire)),
                    }
                }
                "contract" => {
                    self.take();
                    let name = self.id()?;
                    self.open()?;
                    self.want("http")?;
                    let verb = self.want("GET|POST")?;
                    let path = self.string()?;
                    self.boundary()?;
                    let input = self.input()?;
                    self.lines();
                    let mut steps = vec![];
                    while self.s() != "response" {
                        steps.push(self.step()?);
                        self.boundary()?
                    }
                    steps.push(self.response()?);
                    self.close()?;
                    Node {
                        name,
                        kind: Contract(verb, path, input, steps),
                    }
                }
                "let" | "for" | "add" => self.step()?,
                s if matches!(s, "{" | ":" | "[")
                    || (self.tokens[self.i + 1].s() == "{"
                        && !matches!(s, "when" | "response" | "update" | "remove" | "http")) =>
                {
                    let e = self.expr()?;
                    self.want(".")?;
                    let name = self.want("to_json")?;
                    self.want("(")?;
                    self.want(")")?;
                    Node {
                        name,
                        kind: Json(Box::new(e)),
                    }
                }
                "response" | "update" | "remove" | "when" | "http" => {
                    return Err((
                        "E202",
                        format!("Операция {} допустима только внутри контракта", self.s()),
                    ));
                }
                _ => return self.fail("type, entity, input, resource, contract или let"),
            });
            self.boundary()?
        }
        Ok(nodes)
    }
    fn response(&mut self) -> Parsed<Node> {
        let name = self.want("response")?;
        let status = self.int()?;
        let mut headers = None;
        let body = if self.s() == "{" {
            self.open()?;
            let mut r = None;
            loop {
                let k = self.want("body|headers")?;
                self.want("=")?;
                let slot = if k.s() == "headers" {
                    &mut headers
                } else {
                    &mut r
                };
                if slot.is_some() {
                    return self.fail("одно объявление поля ответа");
                }
                *slot = Some(Box::new(self.expr()?));
                self.lines();
                if self.s() == "}" {
                    break;
                }
            }
            self.close()?;
            r
        } else {
            None
        };
        Ok(Node {
            name,
            kind: Response(status, body, headers),
        })
    }
    fn step(&mut self) -> Parsed<Node> {
        let start = self.i;
        let node = self.step_item()?;
        if self.implementing {
            self.record(&node.name, start)
        }
        Ok(node)
    }
    fn step_item(&mut self) -> Parsed<Node> {
        let start = self.i;
        if self.implementing && self.s() == "match" {
            let name = self.take();
            let r = self.reference()?;
            self.annotate(start, &r.root, false);
            let arms = self.items(|p| {
                let at = p.i;
                let choice = p.id()?;
                p.annotate(at, &choice, false);
                p.want("=")?;
                p.want(">")?;
                Ok((choice, p.items(Self::step)?))
            })?;
            return Ok(Node {
                name,
                kind: Match(r, arms),
            });
        }
        if self.implementing && self.s() == "return" {
            let name = self.take();
            self.annotate(start, &name, false);
            return Ok(Node {
                name,
                kind: Return(Box::new(self.object(None)?)),
            });
        }
        if self.s() == "response" {
            return Err((
                "E202",
                "Ответ допустим в конце контракта или в when invalid input".into(),
            ));
        }
        let mut name = self.want("let|when|for|remove|update|add")?;
        let kind = match name.s() {
            "let" => {
                name = self.id()?;
                self.want("=")?;
                if self.implementing && self.tokens.get(self.i + 1).is_some_and(|t| t.s() == ".") {
                    let target = self.target()?;
                    self.want("(")?;
                    Invoke(target, self.args(")")?)
                } else {
                    Let(Box::new(self.expr()?))
                }
            }
            "add" => {
                self.want("to")?;
                let r = self.reference()?;
                let ty = if self.s() == "{" {
                    None
                } else {
                    Some(self.symbol()?)
                };
                Add(r, Box::new(self.object(ty)?))
            }
            "when" if !self.implementing && self.eat("invalid") => {
                self.want("input")?;
                self.open()?;
                let r = self.response()?;
                self.close()?;
                Branch(None, vec![r])
            }
            "when" => {
                let mut e = self.expr()?;
                if self.implementing && matches!(self.s(), ">" | "<") {
                    let mut op = self.take();
                    let right = self.expr()?;
                    let args = if op.s() == ">" {
                        vec![right, e]
                    } else {
                        vec![e, right]
                    };
                    op.text = "lt".into();
                    e = Expr::Function(op, args, vec![]);
                }
                if self.eat("is") {
                    let Expr::Value(r, None, None) = e else {
                        return self.fail("ссылка на список");
                    };
                    self.want("not")?;
                    self.want("empty")?;
                    Branch(Some(r), self.block(Self::step)?)
                } else {
                    When(
                        Box::new(e),
                        self.block(|p| {
                            if !p.implementing && p.s() == "response" {
                                p.response()
                            } else {
                                p.step()
                            }
                        })?,
                    )
                }
            }
            "for" => {
                self.want("each")?;
                name = self.id()?;
                self.want("in")?;
                Loop(self.reference()?, self.block(Self::step)?)
            }
            "remove" => {
                let ids = self.reference()?;
                self.want("from")?;
                Remove(ids, self.reference()?)
            }
            _ => {
                let table = self.id()?;
                self.want("set")?;
                let column = self.id()?;
                self.want("=")?;
                let value = self.reference()?;
                Update(Box::new(self.access(table, column)?), value)
            }
        };
        if self.implementing {
            self.annotate(start, &name, false);
        }
        Ok(Node { name, kind })
    }
    fn access(&mut self, table: Token, column: Token) -> Parsed<Access> {
        self.want("where")?;
        let key = self.id()?;
        self.want("=")?;
        Ok(Access {
            table,
            column,
            key,
            by: self.reference()?,
        })
    }
    fn path(&mut self) -> Parsed<Vec<Token>> {
        let mut path = vec![];
        while self.s() == "."
            && !(self.tokens[self.i + 1].s() == "to_json"
                && self.tokens.get(self.i + 2).is_some_and(|t| t.s() == "("))
        {
            self.take();
            path.push(self.id()?)
        }
        Ok(path)
    }
    fn reference(&mut self) -> Parsed<Ref> {
        self.want(":")?;
        Ok(Ref {
            root: self.id()?,
            path: self.path()?,
        })
    }
    fn object(&mut self, ty: Option<Token>) -> Parsed<Expr> {
        self.open()?;
        let mut fields = vec![];
        while !self.eat("}") {
            let name = self.id()?;
            self.want("=")?;
            let value = self.expr()?;
            let condition = if self.eat("if") {
                Some(self.expr()?)
            } else {
                None
            };
            fields.push(Assignment {
                name,
                value,
                condition,
            });
            if self.eat(",") {
                self.lines()
            } else {
                self.boundary()?
            }
        }
        Ok(Expr::Object(ty, fields))
    }
    fn args(&mut self, end: &str) -> Parsed<Vec<Expr>> {
        let mut args = vec![];
        self.lines();
        while !self.eat(end) {
            args.push(self.expr()?);
            self.lines();
            if !self.eat(",") {
                self.want(end)?;
                break;
            }
            self.lines();
        }
        Ok(args)
    }
    fn expr(&mut self) -> Parsed<Expr> {
        use Expr::*;
        if self.eat("[") {
            return Ok(Array(self.args("]")?));
        }
        if self.s() == "{" {
            return self.object(None);
        }
        if self.number()
            || self.s().starts_with('"')
            || matches!(self.s(), "true" | "false" | "null")
        {
            return Ok(Literal(self.literal()?));
        }
        if self.s() == ":" {
            let r = self.reference()?;
            if self.eat("where") {
                let f = self.id()?;
                let op = self.want("=|!=|in")?;
                let mut values = vec![];
                let mut other = None;
                if op.s() == "in" && self.s() != ":" {
                    self.want("[")?;
                    values.push(self.literal()?);
                    while self.eat(",") {
                        values.push(self.literal()?)
                    }
                    self.want("]")?;
                } else if self.s() == ":" {
                    other = Some(self.reference()?)
                } else {
                    values.push(self.literal()?)
                }
                return Ok(Filter(r, f, op, values, other));
            }
            return Ok(if matches!(self.s(), "except" | "+" | "-") {
                Value(r, Some(self.take()), Some(self.reference()?))
            } else {
                Value(r, None, None)
            });
        }
        let name = self.symbol()?;
        if self.s() == "{" {
            return self.object(Some(name));
        }
        if self.s() != "(" {
            if self.implementing && matches!(self.s(), "}" | "," | "\n" | ")" | "]" | "if") {
                return Ok(Variant(name));
            }
            if name.s() == "sum" {
                return Ok(Value(self.reference()?, Some(name), None));
            }
            if name.s() == "select" {
                let col = self.id()?;
                self.want("from")?;
                let table = self.id()?;
                return Ok(Select(self.access(table, col)?));
            }
        }
        self.want("(")?;
        let args = self.args(")")?;
        let path = self.path()?;
        if !builtin(name.s()) && args.iter().all(|e| matches!(e, Value(_, None, None))) {
            return Ok(Call(
                name,
                args.into_iter()
                    .filter_map(|e| if let Value(r, ..) = e { Some(r) } else { None })
                    .collect(),
                path,
            ));
        }
        Ok(Function(name, args, path))
    }
}
