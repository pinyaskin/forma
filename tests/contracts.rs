use forma::{Document, compile, diff, load_project};
use std::{path::Path, process::Command};

const HTTP: &str = "examples/contracts/http.toml";
const KAFKA: &str = "examples/contracts/kafka.toml";
const MODEL: &str = include_str!("../examples/logical/modules.form");
const LEDGER: &str = r#"contract Ledger.transfer {
    grpc "/bank.Ledger/Transfer"
    idempotent by order.id
}"#;

fn snapshot(path: &str) -> Document {
    let d = load_project(Path::new(path)).unwrap().document;
    assert!(d.diagnostics.is_empty(), "{:?}", d.diagnostics);
    d
}
fn source(s: &str) -> Document {
    compile("test.form", &format!("{MODEL}\n{s}"))
}
fn ok(s: &str) -> Document {
    let d = source(s);
    assert!(d.valid(), "{s}\n{:?}", d.diagnostics);
    d
}
fn error(s: &str, code: &str) {
    let d = source(s);
    assert!(
        d.diagnostics.iter().any(|e| e.code == code),
        "{s}\n{:?}",
        d.diagnostics
    );
}
fn cli(args: &[&str], exit: i32) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_forma"))
        .args(args)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(exit), "{out:?}");
    String::from_utf8(out.stdout).unwrap().replace("\r\n", "\n")
}
fn kafka() -> String {
    include_str!("../examples/contracts/kafka.form")
        .split_once('\n')
        .unwrap()
        .1
        .replace("\r\n", "\n")
}

#[test]
fn same_model_different_transports() {
    let a = snapshot(HTTP);
    let b = snapshot(KAFKA);
    assert_eq!(a.render_logical().unwrap(), b.render_logical().unwrap());
    assert_eq!(a.render_services().unwrap(), b.render_services().unwrap());
    assert!(a.deployment_warnings().is_empty() && b.deployment_warnings().is_empty());
    let key = "bank.capabilities.Antifraud.check";
    assert_eq!(a.index.transports[key].inputs["order"], "body");
    assert_eq!(
        b.index.transports[key]
            .correlation_type
            .as_ref()
            .unwrap()
            .base,
        "bank.capabilities.TransferId"
    );
    assert_eq!(
        a.index
            .project_refs(key)
            .iter()
            .map(|p| p.0)
            .collect::<Vec<_>>(),
        ["Вызов", "Реализация", "Транспорт"]
    );
    let out = cli(&["diff", HTTP, KAFKA], 0);
    assert_eq!(
        out,
        include_str!("resources/transport.txt").replace("\r\n", "\n")
    );
    assert!(!out.contains("Ledger.transfer"));
    assert_eq!(
        cli(&["render", KAFKA, "--view", "integrations"], 0),
        include_str!("resources/integrations.md").replace("\r\n", "\n")
    );
}

#[test]
fn levels_and_missing_handlers() {
    for file in [HTTP, KAFKA] {
        cli(&["check", file, "--level", "deployment", "--strict"], 0);
        let out = cli(
            &[
                "check",
                file,
                "--level",
                "implementation",
                "--strict",
                "--json",
            ],
            1,
        );
        let ds: Vec<serde_json::Value> = serde_json::from_str(&out).unwrap();
        assert_eq!(ds.iter().filter(|e| e["code"] == "W406").count(), 2);
        assert_eq!(ds.iter().any(|e| e["code"] == "W407"), file == KAFKA);
    }
    let d = compile(
        "x.form",
        "module A { operation run { input {} output {} } }\nservice a { owner team\nimplements A }\nimplement A.run {}",
    );
    assert!(d.valid() && d.implementation_warnings().is_empty());
}

#[test]
fn grpc_resolves_deployment_warning() {
    let s = "service a { owner team\nimplements Transfers\nimplements Antifraud }\nservice b { owner accounting\nimplements Ledger }\nscenario create for Transfers.create { let posting = Ledger.transfer(:order) }";
    assert_eq!(ok(s).deployment_warnings()[0].code, "W405");
    let d = ok(&format!("{s}\n{LEDGER}"));
    assert!(d.deployment_warnings().is_empty());
    assert_eq!(
        d.index.transports["Ledger.transfer"].guarantees["idempotent by"],
        "order.id"
    );
    error(&LEDGER.replace("order.id", "order.missing"), "E101");
    error(&LEDGER.replace("order.id", "order"), "E201");
    error(&LEDGER.replace("/bank.Ledger/Transfer", "bad"), "E202");
    error(&format!("{LEDGER}\n{LEDGER}"), "E102");
    error(&LEDGER.replace("Ledger.transfer", "Ledger.foo"), "E101");
}

#[test]
fn http_mapping_and_status() {
    let s = r#"module Accounts {
    operation find {
        input { id: string
                page: long
                token: string }
        output {}
    }
}
contract Accounts.find {
    http GET "/orders/{id}"
    input { token: string from header "Authorization" }
    response 204
}"#;
    let d = ok(s);
    let inputs = &d.index.transports["Accounts.find"].inputs;
    assert_eq!(inputs["id"], "path");
    assert_eq!(inputs["page"], "query");
    assert_eq!(inputs["token"], "header \"Authorization\"");
    error(&s.replace("token: string from", "token: long from"), "E201");
    error(
        &s.replace("token: string from", "typo: string from"),
        "E101",
    );
    error(&s.replace("{id}", "{bad}"), "E101");
    error(&s.replace("204", "700"), "E202");
    error(&s.replace("output {}", "output { id: string }"), "E202");
    error(
        "contract Ledger.transfer { http GET \"/get\" response 200 }",
        "E201",
    );
}

#[test]
fn kafka_requires_correlation_and_valid_keys() {
    let s = kafka();
    ok(&s);
    for (from, to, code) in [
        ("correlate order.id with header \"transfer-id\"", "", "E001"),
        ("key header \"transfer-id\"", "key header \"wrong\"", "E202"),
        ("correlate order.id", "correlate order.unknown", "E101"),
        ("key order.id", "key order", "E201"),
        ("kafka payments_bus", "kafka unknown", "E101"),
    ] {
        error(&s.replace(from, to), code)
    }
}

#[test]
fn kafka_assignment_fails_even_before_contract() {
    let body = "implement Transfers.create { let verdict = Antifraud.check(:order) }";
    let d = source(&format!("{body}\n{}", kafka()));
    let e = d
        .diagnostics
        .iter()
        .find(|e| e.message.contains("отдельный обработчик"))
        .unwrap();
    assert_eq!(e.related.len(), 1);
    let http = "contract Antifraud.check { http POST \"/check\" response 200 }";
    let d = ok(&format!("{body}\n{http}"));
    assert_eq!(d.index.calls.len(), 1);
    assert!(d.render().unwrap().contains("Antifraud.check"));
}

#[test]
fn output_type_and_early_return() {
    let s = include_str!("../examples/contracts/check.form")
        .split_once('\n')
        .unwrap()
        .1;
    ok(s);
    for (from, to, code) in [
        ("decision = rejected", "decision = 123", "E201"),
        ("decision = approved", "decision = unknown", "E101"),
        (
            "decision = approved",
            "decision = approved, bad = true",
            "E101",
        ),
        ("decision = approved", "", "E202"),
        ("return { decision = approved }", "", "E202"),
        ("100000", "\"large\"", "E201"),
    ] {
        error(&s.replace(from, to), code)
    }
    error(&format!("{s}\n{s}"), "E102");
    let changed = diff(&ok(s), &ok(&s.replace("100000", "200000")))
        .unwrap()
        .join("\n");
    assert!(changed.contains("Эквивалентность поведения не проверена"));
}

#[test]
fn match_must_return_on_every_path() {
    let s = "implement Ledger.transfer {\nlet verdict = Antifraud.check(:order)\nmatch :verdict.decision {\napproved => { return { result = booked } }\nrejected => { return { result = declined } }\n}\n}";
    let text = ok(s)
        .render_implementation_sequence("Ledger.transfer")
        .unwrap();
    assert!(text.contains("p0->>p1: Вызвать Antifraud.check"));
    assert!(text.contains("alt verdict.decision — approved"));
    assert!(text.contains("else verdict.decision — rejected"));
    assert_eq!(text.matches("p0-->>caller: Вернуть результат").count(), 2);
    error(&s.replace("return { result = booked }", ""), "E202");
    error(&s.replace("approved =>", "typo =>"), "E101");
    error(&s.replace("result = declined", "result = approved"), "E101");
}

#[test]
fn transport_diff_is_independent_of_placement() {
    let old = ok(&kafka());
    let new = ok(&kafka()
        .replace("at_least_once", "at_most_once")
        .replace("idempotent by order.id", "idempotent by order.amount"));
    let report = diff(&old, &new).unwrap().join("\n");
    assert!(report.contains("Ревью delivery") && report.contains("Ревью idempotent by"));
    assert!(!report.contains("миграцию клиентов"));
}

#[test]
fn separated_http_uses_existing_read_write_checks() {
    let s = r#"resource db: postgres {
    table items {
        key primary key varchar(8): key
        data jsonb: long
    }
}
type key = string { length <= 8 }
module Store { operation get { input { k: key } output { data: long } } }
implement Store.get {
    let n = select data from items where key = :k
    update items set data = :n where key = :k
    return { data = :n }
}
contract Store.get { http GET "/items/{k}" response 200 }
contract legacy {
    http POST "/"
    input { k: key }
    response 200 { body = :k }
}"#;
    let d = ok(s);
    assert!(d.diagnostics.iter().any(|e| e.code == "W301"));
    assert!(d.diagnostics.iter().any(|e| e.code == "W303"));
    assert!(d.render().unwrap().contains("legacy"));
    assert!(
        !ok(&s.replace("GET", "POST"))
            .diagnostics
            .iter()
            .any(|e| e.code == "W301")
    );
}

#[test]
fn only_one_contract_and_body_across_packages() {
    let tmp = tempfile::tempdir().unwrap();
    for (name, text) in [
        (
            "cap.form",
            "module A { operation run { input {} output {} } }",
        ),
        (
            "a.form",
            "import cap { A }\ncontract A.run { http POST \"/run\" response 204 }\nimplement A.run {}",
        ),
        (
            "b.form",
            "import cap { A }\ncontract A.run { grpc \"/A/Run\" }\nimplement A.run {}",
        ),
    ] {
        std::fs::write(tmp.path().join(name), text).unwrap()
    }
    let path = tmp.path().join("forma.toml");
    let manifest = ["a", "b", "cap"]
        .map(|name| {
            format!("[[packages]]\nname='{name}'\nversion='1.0.0'\nfiles=['{name}.form']\n")
        })
        .join("\n");
    std::fs::write(&path, manifest).unwrap();
    let d = load_project(&path).unwrap().document;
    assert_eq!(d.diagnostics.len(), 2);
    assert!(d.diagnostics.iter().all(|e| e.code == "E102"
        && e.pos.file.ends_with("b.form")
        && e.related[0].file.ends_with("a.form")));
}

#[test]
fn implementation_sequence_marks_early_return() {
    let text = snapshot(HTTP)
        .render_implementation_sequence("Antifraud.check")
        .unwrap();
    assert!(text.contains("opt 100000 меньше order.amount\n        break Досрочный возврат"));
    assert!(
        text.contains(
            "Вернуть результат\n        end\n    end\n    p0-->>caller: Вернуть результат"
        )
    );
    assert!(text.contains("return { decision = rejected }"));
    assert!(text.contains("return { decision = approved }"));
}
