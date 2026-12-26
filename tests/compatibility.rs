use forma::{Comparison, compare, compile};
use std::{fs, process::Command};

const BEFORE: &str = "examples/compatibility/before/forma.toml";
const AFTER: &str = "examples/compatibility/after/forma.toml";
fn cli(args: &[&str], status: i32) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_forma"))
        .args(args)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(status), "{args:?} {out:?}");
    String::from_utf8(out.stdout).unwrap().replace("\r\n", "\n")
}
fn check(a: &str, b: &str) -> Comparison {
    let old = compile("old.form", a);
    let new = compile("new.form", b);
    assert!(
        old.valid() && new.valid(),
        "{:?} {:?}",
        old.diagnostics,
        new.diagnostics
    );
    let result = compare(&old, &new).unwrap();
    assert!(old.valid() && new.valid());
    result
}
#[test]
fn corrected_candidate_still_breaks_released_match() {
    for file in [BEFORE, AFTER] {
        assert_eq!(
            cli(
                &["check", file, "--strict", "--level", "deployment", "--json"],
                0
            )
            .trim(),
            "[]"
        );
    }
    let normal = cli(&["diff", BEFORE, AFTER], 0);
    assert_eq!(
        normal,
        cli(&["diff", BEFORE, AFTER, "--fail-on-breaking"], 1)
    );
    assert_eq!(
        normal,
        cli(&["diff", "--fail-on-breaking", BEFORE, AFTER], 1)
    );
    assert_eq!(
        normal,
        include_str!("resources/compatibility.txt").replace("\r\n", "\n")
    );
    assert!(normal.contains("before/journeys.form.md:8:20") && normal.contains("manual_review"));
    assert_eq!(normal.matches("несовместимо").count(), 1);
    assert!(!normal.contains("Ledger"));
    cli(&["diff", AFTER, AFTER, "--fail-on-breaking"], 0);
}

#[test]
fn old_body_and_scenario_are_checked_but_producer_is_not_a_consumer() {
    let a = "enum Verdict { yes, no }\nmodule Api { operation decide { input {} output { value: Verdict } } }\nmodule Client { operation run { input {} output {} } }\nimplement Api.decide { return { value = yes } }\n";
    let b = a.replace("yes, no", "yes, no, pending");
    assert!(!check(a, &b).breaking);
    let body = "let x = Api.decide()\nmatch :x.value { yes => {}\nno => {} }";
    let old =
        format!("{a}scenario test for Client.run {{ {body} }}\nimplement Client.run {{ {body} }}");
    let new = old
        .replace("yes, no", "yes, no, pending")
        .replace("no => {}", "no => {}\npending => {}");
    let result = check(&old, &new);
    assert!(result.breaking);
    let report = result.lines.join("\n");
    assert_eq!(report.matches("В match пропущен").count(), 2);
    assert!(
        report.contains("несовместимо    implement Client.run")
            && report.contains("несовместимо    test")
    );
    assert!(!report.contains("несовместимо    implement Api.decide"));
}

#[test]
fn required_and_optional_arguments() {
    let a = "module Api { operation get { input { id: string } output {} } }\nscenario old { let r = Api.get(\"x\") }";
    let b = a
        .replace("id: string", "id: string\ncurrency: string")
        .replace("get(\"x\")", "get(\"x\", \"RUB\")");
    let r = check(a, &b);
    assert!(r.breaking);
    assert!(
        r.lines
            .join("\n")
            .contains("обязательные аргументы currency")
    );
    assert!(!check(a, &a.replace("id: string", "id: string\ncurrency: string?")).breaking);
    let draft = a.replace("let r = Api.get(\"x\")", "call Api.get");
    let r = check(
        &draft,
        &draft.replace("id: string", "id: string\ncurrency: string"),
    );
    assert!(!r.breaking && r.lines.join("\n").contains("Черновой вызов"));
}

#[test]
fn old_result_readers_are_located_even_when_new_scenario_is_gone() {
    let old = "module A { operation read { input {} output { code: long } } }\nscenario get {\nlet r = A.read()\nlet one = :r.code\nlet two = :r.code\n}";
    let new = "module A { operation read { input {} output {} } }";
    let r = check(old, new);
    let report = r.lines.join("\n");
    assert!(r.breaking && report.contains("Удалено поле результата A.read.code"));
    assert!(report.contains("old.form:4:") && report.contains("old.form:5:"));
    assert!(check(old.lines().next().unwrap(), new).breaking);
}

#[test]
fn follow_nested_types_and_old_caller_inputs() {
    let a = "entity Order { id: string }\nmodule A { operation put { input { order: Order } output {} } }\nmodule C { operation run { input { order: Order } output {} } }\nscenario s for C.run { let r = A.put(:order) }";
    let b = a.replace("id: string", "id: string\namount: long");
    let r = check(a, &b);
    assert!(r.breaking && r.lines.join("\n").contains("A.put.order.amount"));
    let a = "enum D { yes, no }\nentity Row { verdict: D }\nmodule A { operation run { input {} output { row: Row } } }\nscenario s { let r = A.run()\nmatch :r.row.verdict { yes => {}\nno => {} } }";
    let b = a
        .replace("yes, no", "yes, no, later")
        .replace("no => {}", "no => {}\nlater => {}");
    assert!(check(a, &b).breaking);
}

#[test]
fn transport_changes_and_reviews_have_different_exit_statuses() {
    cli(
        &[
            "diff",
            "examples/contracts/http.toml",
            "examples/contracts/kafka.toml",
            "--fail-on-breaking",
        ],
        1,
    );
    cli(
        &[
            "diff",
            "examples/deployment/banking.toml",
            "examples/deployment/accounting.toml",
            "--fail-on-breaking",
        ],
        0,
    );
    let a = "module A { operation get { input { key: string } output {} } }\ncontract A.get { grpc \"/A/Get\" idempotent by key }";
    assert!(check(a, &a.replace("/A/Get", "/A/Find")).breaking);
    assert!(!check(a, &a.replace("idempotent by key", "")).breaking);
    let r = check(a, a.lines().next().unwrap());
    assert!(!r.breaking && r.lines.join("\n").contains("Не проверено"));
    let a = "module A { operation get { input {} output { status: string } } }\nimplement A.get { return { status = \"yes\" } }";
    assert!(!check(a, &a.replace("yes", "no")).breaking);
}

#[test]
fn candidate_kafka_is_replayed_against_old_sync_body() {
    let a = "module A { operation get { input { id: string } output {} } }\nmodule B { operation run { input {} output {} } }\nimplement B.run { let r = A.get(\"k\") }";
    let b = format!(
        "{}\nresource bus: kafka {{}}\ncontract A.get {{ kafka bus request \"a\" key id response \"b\" key header \"id\" correlate id with header \"id\" delivery at_least_once }}",
        a.lines().take(2).collect::<Vec<_>>().join("\n")
    );
    let r = check(a, &b);
    assert!(r.breaking && r.lines.join("\n").contains("отдельный обработчик"));
}

#[test]
fn invalid_candidate_is_not_a_compatibility_result() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("bad.toml");
    fs::write(&path, "[[packages]").unwrap();
    assert!(
        cli(
            &["diff", BEFORE, path.to_str().unwrap(), "--fail-on-breaking"],
            1
        )
        .is_empty()
    );
    cli(&["diff", BEFORE, "--fail-on-breaking"], 2);
    cli(
        &[
            "diff",
            BEFORE,
            AFTER,
            "--fail-on-breaking",
            "--fail-on-breaking",
        ],
        2,
    );
    cli(
        &["diff", BEFORE, "no-such-file.toml", "--fail-on-breaking"],
        2,
    );
}

#[test]
fn aliases_and_removed_operations_keep_source_identity() {
    let src = "type RefId = string\nmodule Directory { operation find { input {} output { id: RefId } } }\nscenario user { let item = Directory.find() }";
    let changed = check(src, &src.replace("string", "long"));
    assert!(changed.breaking && changed.lines.join("\n").contains("string → long"));
    let deleted = check(src, "module Directory {}");
    assert!(
        deleted.breaking
            && deleted
                .lines
                .join("\n")
                .contains("Удалена операция Directory.find")
    );
}

#[test]
fn ci_allows_review_and_unknown_but_rejects_route_change() {
    let tmp = tempfile::tempdir().unwrap();
    let a = tmp.path().join("a.form");
    let b = tmp.path().join("b.form");
    let src = "module Catalog { operation get { input { id: string } output {} } }\ncontract Catalog.get { http GET \"/one/{id}\" response 204 idempotent by id }";
    fs::write(&a, src).unwrap();
    let args = [
        "diff",
        a.to_str().unwrap(),
        b.to_str().unwrap(),
        "--fail-on-breaking",
    ];
    fs::write(&b, src.replace("idempotent by id", "")).unwrap();
    assert!(cli(&args, 0).contains("Ревью"));
    fs::write(&b, src.lines().next().unwrap()).unwrap();
    assert!(cli(&args, 0).contains("Не проверено"));
    fs::write(&b, src.replace("/one/", "/two/")).unwrap();
    assert!(cli(&args, 1).contains("Транспорт · несовместимо"));
}
