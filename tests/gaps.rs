use forma::{Document, compile, diff};
use serde_json::{Value, json};

fn parse(s: &str) -> Document {
    compile("case.form", s)
}
fn check(s: &str) -> Document {
    let d = parse(s);
    assert!(d.valid(), "{s}\n{:?}", d.diagnostics);
    d
}
fn fails(s: &str, code: &str) {
    let d = parse(s);
    assert!(
        d.diagnostics.iter().any(|x| x.code == code),
        "{s}\n{:?}",
        d.diagnostics
    )
}
fn output(s: &str) -> Value {
    let d = check(s);
    serde_json::from_str(d.examples.values().next().unwrap()).unwrap()
}
#[test]
fn shapes_scopes_and_dependencies() {
    let src = "entity item { value: long }\ninput { items: list[item] }\nlet rows = []\nfor each x in :items { add to :rows { result = :x.value } }\nlet values = :rows.result";
    let d = check(src);
    assert_eq!(d.index.refs("item.value").len(), 1);
    assert_eq!(d.index.refs("rows.result").len(), 1);
    let changed = diff(&d, &check(&src.replace("long", "decimal")))
        .unwrap()
        .join(" ");
    assert!(
        changed.contains("rows.result") && changed.contains("values"),
        "{changed}"
    );
    fails(&src.replace(":x.value", ":x.vaue"), "E101");
    fails(&format!("{src}\nlet y = :x"), "E101");
    fails(&format!("{src}\nadd to :rows {{ result = false }}"), "E201");
    fails(&format!("{src}\nadd to :rows {{ value = 1 }}"), "E101");
    fails(&format!("{src}\nadd to :items {{ value = 1 }}"), "E202");
    fails(
        &format!("{src}\nfor each y in :rows {{ add to :rows {{ result = 2 }} }}"),
        "E202",
    );
    fails(
        "entity row { v: long }\nlet rows = []\nadd to :rows row {}",
        "E202",
    );
    assert_eq!(
        output("let rows = []\nadd to :rows { v = 1 }\nadd to :rows { v = 1 }\n:rows.to_json()"),
        json!([{"v":1},{"v":1}])
    );
}
#[test]
fn examples() {
    let src = r#"entity currency {
 code: string
 name: string
}
entity amount {
 value: decimal
 currency: currency
}
let rub = currency {code = "643", name = "RUB"}
let balance = amount { value = 50000, currency = :rub }
let interest = amount { value = 40000, currency = :rub }
{total = [:balance], percents = [:interest], escaped = "a\n\"b"}.to_json()"#;
    let d = check(src);
    let rendered = d.render().unwrap();
    assert_eq!(rendered, check(src).render().unwrap());
    assert!(!rendered.contains("balance"));
    assert!(rendered.find("total").unwrap() < rendered.find("percents").unwrap());
    assert_eq!(output(src)["escaped"], "a\n\"b");
    assert_eq!(
        check(&src.replace("643", "999"))
            .render()
            .unwrap()
            .matches("999")
            .count(),
        2
    );
    fails(&src.replace("code:", "new_code:"), "E101");
    fails(&src.replace("\"643\"", "643"), "E201");
    let bad = parse("input { v: long }\n{ amount = :v }.to_json()");
    assert!(bad.diagnostics[0].message.contains("amount"));
}
#[test]
fn optional_and_duplicates() {
    let s = r#"entity info { v: bool? }
 let x = info {}
 let y = info {v = null}
 let z = info {v = false}
 {absent = missing(:x.v), explicit = is_null(:y.v), flag = coalesce(:z.v, true), count = coalesce(0, 1), nothing = empty([])}.to_json()"#;
    assert_eq!(
        output(s),
        json!({"absent":true,"explicit":true,"flag":false,"count":0,"nothing":true})
    );
    fails("{v = one([1,2])}.to_json()", "E203");
    assert_eq!(
        output("{a = first([1,2]), b = last([1,2]), c = missing(one([]))}.to_json()"),
        json!({"a":1,"b":2,"c":true})
    );
}
#[test]
fn times_and_amounts() {
    let s = r#"let start = datetime("2026-01-01T00:00:00")
 let end = datetime("2025-12-31T20:00:00Z")
 {zone = has_zone(:start), before = lt(:end, with_zone(:start, "+03:00")), day = calendar_date(:end), payment = money(truncate(-1.239, 2), "RUB"), positive = truncate(1.239,2)}.to_json()"#;
    assert_eq!(
        output(s),
        json!({"zone":false,"before":true,"day":"2025-12-31","payment":{"value":-1.23,"currency":"RUB"},"positive":1.23})
    );
    fails(&s.replace("2026-01-01", "2026-02-30"), "E203");
    fails("input { q: bool? from query default 0 }", "E201");
}
#[test]
fn ordering() {
    let s = r#"let xs = [{id = 1, kind = "B"}, {id = 2, kind = "A"}, {id = 3, kind = "A"}]
 let ordered = sort_by(:xs, "kind", ["A","B"])
 {ids = :ordered.id, unique = distinct(:ordered.kind)}.to_json()"#;
    assert_eq!(output(s), json!({"ids":[2,3,1],"unique":["A","B"]}));
    fails(&s.replace("\"kind\"", "\"other\""), "E101");
}

#[test]
fn named_sets_and_empty_sources() {
    let src = r#"entity row { id: long }
let all = [row { id = 2 }, row { id = 3 }]
let allowed = [1, 3]
let filtered = :all where id in :allowed
let result = []
for each x in :filtered { add to :result { key = :x.id } }
{ ids = :result.key, groups = group_by(:result, "key") }.to_json()"#;
    assert_eq!(output(src)["ids"], json!([3]));
    assert_eq!(
        output(&src.replace("[1, 3]", "[]")),
        json!({"ids":[],"groups":[]})
    );
    fails(&src.replace("[1, 3]", "[false]"), "E201");
}
#[test]
fn projected_fields_and_contract_errors() {
    let src = r#"entity demo { @json "accountId" account_id: string }
demo { account_id = "X" }.to_json()"#;
    assert_eq!(output(src), json!({"accountId":"X"}));
    fails(&src.replace(r#""X""#, r#""X" if false"#), "E202");
    let http = "contract test {\nhttp GET \"/\"\ninput { id: long }\nresponse 200 { body = { value = :id } }\n}";
    check(http);
    fails(&http.replace("200", "204"), "E202");
    fails(
        &http
            .replace("body", "headers")
            .replace("{ value = :id }", ":id"),
        "E201",
    );
    fails(
        "input { rows: list[long] }\nlet out = []\nfor each r in :rows { add to :out { x = :r } }\n:out.to_json()",
        "E203",
    );
}
