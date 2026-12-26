use forma::*;
fn parse(s: &str) -> Document {
    compile("данные.form", s)
}
fn codes(s: &str) -> Vec<&'static str> {
    parse(s).diagnostics.iter().map(|d| d.code).collect()
}
fn error(code: &str, s: &str) {
    let d = parse(s);
    assert!(
        d.diagnostics.iter().any(|d| d.code == code),
        "{s}\n{:?}",
        d.diagnostics
    )
}
fn variants(base: &str, changes: &[(&str, &str, &str)]) {
    assert!(parse(base).valid(), "{:?}", parse(base).diagnostics);
    for &(code, a, b) in changes {
        assert!(base.contains(a));
        error(code, &base.replace(a, b))
    }
}
#[test]
fn types_and_scopes() {
    error("E102", "type a = b\nentity b { self: list[a] }");
    error("E102", "input { a: long }\nlet a = :a");
    error("E102", "input { a: long }\ninput { b: long }");
    error("E101", "let a = :b\ninput { b: long }");
    error(
        "E101",
        "input { a: long }\ncontract c {\nhttp GET \"/\"\ninput { b: long }\nresponse 200 { body = :a }\n}",
    );
    assert!(parse("input { x: x }\nlet a = :x\ntype x = long").valid())
}
#[test]
fn predicates() {
    let base = "entity row {
a: long
b: bool
}
input { rows: list[row] }
let one = :rows where a in [1, 2, 3]
let two = :one where b = true
let three = :two where a != 1";
    for (pred, code) in [
        ("a in [1, 2]", "W210"),
        ("b != true", "W211"),
        ("a = 1", "W211"),
    ] {
        assert_eq!(
            codes(&format!("{base}\nlet four = :three where {pred}")),
            [code]
        )
    }
    assert_eq!(
        codes(&format!("{base}\nlet four = :three where b = 0")),
        ["E201", "W211"]
    );
    assert!(
        codes(&format!(
            "{base}\nlet four = :rows where a != 2\nlet five = :four where a = 2"
        ))
        .is_empty()
    );
    error(
        "E202",
        &format!("{base}\nlet four = :rows where a = 9223372036854775808"),
    )
}
#[test]
fn unicode_and_escapes() {
    let base = r#"type small = string { length <= 1 }
entity row { a: small }
input { rows: list[row] }
let one = :rows where a = "🍏""#;
    variants(base, &[("E202", "🍏", "яб"), ("E001", "🍏", "\\q")]);
    let last = r#"let two = :one where a in ["🍏", "я"]"#;
    let d = parse(&format!("{base}\n{last}"));
    assert_eq!(d.diagnostics.len(), 1);
    assert_eq!(d.diagnostics[0].code, "W210");
    assert_eq!(
        d.diagnostics[0].pos.column,
        last.split_once("\"я").unwrap().0.chars().count() + 1
    );
    assert!(
        parse(r#"entity row { @title "a//b\"c" name: string }"#)
            .render()
            .unwrap()
            .contains("a//b\"c")
    )
}
#[test]
fn math() {
    let base = "input {\na: decimal\nb: long\nc: list[decimal]\n}\n";
    assert!(
        parse(&format!(
            "{base}let x = sum :c\nlet y = :x - :a\nlet z = :y + :a"
        ))
        .valid()
    );
    for expr in ["sum :a", ":a + :b", ":c.flatten"] {
        error("E201", &format!("{base}let x = {expr}"))
    }
    error(
        "E201",
        "type id = long\ninput { ids: list[id] }\nlet x = sum :ids",
    )
}
#[test]
fn schema_and_writes() {
    let base = r#"resource db: postgres {
    table items {
        key primary key varchar(8): key
        data jsonb: long
    }
}
type key = string { length <= 8 }
contract save {
    http POST "/"
    input { k: key }
    let n = select data from items where key = :k
    update items set data = :n where key = :k
    response 200 { body = :n }
}"#;
    assert_eq!(codes(base), ["W303"]);
    variants(
        base,
        &[
            ("E202", "varchar(8)", "varchar(7)"),
            ("E202", "primary key ", ""),
            ("E202", "where key", "where data"),
            ("E201", "set data = :n", "set data = :k"),
            ("E202", "response 200", "response 204"),
            ("E202", "response 200", "response 600"),
            (
                "E202",
                "response 200",
                "when invalid input { response 400 }\nresponse 200",
            ),
        ],
    )
}
#[test]
fn loops() {
    variants(
        r#"entity item { xs: list[long] }
contract save {
    http POST "/"
    input {
        items: list[item]
        ids: list[long]
    }
    let local = :items
    for each x in :local { remove :ids from :x.xs }
    response 200 { body = :local }
}"#,
        &[
            ("E202", "in :local", "in :items"),
            ("E101", "body = :local", "body = :x"),
            ("E102", "each x ", "each ids "),
            (
                "E202",
                "for each x in :local { remove :ids from :x.xs }",
                "remove :ids from :ids",
            ),
        ],
    )
}
#[test]
fn endpoints() {
    let base = r#"input { arg: long }
let result = find(:arg).value
resource api: rest {
    GET "/a" as find {
        input { n: long }
        response 200 { value: string }
    }
}"#;
    assert!(parse(base).render().unwrap().contains("GET /a"));
    variants(
        base,
        &[
            ("E202", "find(:arg)", "find()"),
            ("E201", "arg: long", "arg: decimal"),
            ("E101", ".value", ".missing"),
        ],
    )
}
#[test]
fn fences_and_syntax() {
    error("E202", "remove :ids from :item.values");
    for s in [
        "input {}",
        "input { x: long y: long }",
        "let x = :a\nunknown",
        "type a = long ?",
        "let x = sum\n:a",
        "input { A: string }",
    ] {
        error("E001", s)
    }
    assert!(!compile("a.md", "~~~forma\ninput {\n~~~\n~~~forma\nx: long }\n~~~").valid());
    let prose = "# Проза\r\n\r\n~~~forma ignored\r\ninvalid\r\n~~~\r\n";
    assert_eq!(compile("a.md", prose).render().unwrap(), prose)
}
#[test]
fn contract_diff() {
    let base = r#"entity row { value: long }
contract get_rows {
    http GET "/"
    input { rows: list[row] }
    when :rows is not empty {
        let subset = :rows where value in [1, 2]
    }
    response 204
}"#;
    let change = |s: &str| diff(&parse(base), &parse(&base.replace("[1, 2]", s))).unwrap();
    assert_eq!(
        change("[3, 2]"),
        ["Изменено contract get_rows", "  let subset -1 +3"]
    );
    assert!(change("[2, 1, 1]").is_empty())
}
#[test]
fn input_diff_and_rename() {
    let base = "input { x: long }\nlet y = :x\nlet z = :y";
    let change = |a: &str, b: &str| diff(&parse(base), &parse(&base.replace(a, b))).unwrap();
    assert!(change("long", "decimal").contains(&"Зависимые правила y, z".into()));
    assert_eq!(
        change("let z", "let result"),
        ["Удалено let z", "Добавлено let result"]
    )
}
