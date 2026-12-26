use forma::{compile, load_project};
use std::{path::Path, process::Command};

const PROJECT: &str = "examples/logical/forma.toml";
const DRAFT: &str = "examples/logical/draft.form";
const MODULES: &str = include_str!("../examples/logical/modules.form");
const PROCESS: &str = r#"
scenario own_transfer for Transfers.create {
    let verdict = Antifraud.check(:order)
    match :verdict.decision {
        approved => { let posting = Ledger.transfer(:order) }
        rejected => {}
    }
}
"#;

fn check_error(s: &str, code: &str) {
    let d = compile("bad.form", s);
    assert!(
        d.diagnostics.iter().any(|e| e.code == code),
        "{s}\n{:?}",
        d.diagnostics
    );
}

#[test]
fn draft_has_two_independent_calls() {
    let d = compile(DRAFT, include_str!("../examples/logical/draft.form"));
    assert!(d.valid());
    assert_eq!(
        d.diagnostics.iter().map(|e| e.code).collect::<Vec<_>>(),
        ["W401", "W401", "W401", "W402", "W402"]
    );
    assert_eq!(d.index.calls.len(), 2);
    assert!(
        d.index
            .calls
            .iter()
            .all(|c| d.index.symbols[&c.caller] == "Transfers.create")
    );
    assert_eq!(d.render_logical().unwrap().matches(" --> ").count(), 2);
    assert!(d.render().unwrap().contains("черновик"));
}

#[test]
fn signatures_and_external_actor() {
    let src = "module A { operation run { input {} output {} } }\nscenario external { let result = A.run() }";
    let d = compile("a.form", src);
    assert!(d.diagnostics.is_empty(), "{:?}", d.diagnostics);
    assert_eq!(d.index.calls[0].caller.text, "external");
    check_error(&src.replace("run()", "run(1)"), "E202");
    check_error(&src.replace(" { input {} output {} }", ""), "E201");
    check_error(&src.replace("let result = A.run()", "call A.typo"), "E101");
    check_error(&src.replace("A.run()", "Unknown.run()"), "E101");
    check_error("module A { operation x\noperation x }", "E102");
    check_error("module A {}\nmodule A {}", "E102");
}

#[test]
fn typed_calls_and_branch_scopes() {
    let src = format!("{MODULES}\n{PROCESS}");
    let d = compile("ok.form", &src);
    assert!(d.diagnostics.is_empty(), "{:?}", d.diagnostics);
    for (from, to, code) in [
        ("check(:order)", "check(:order.amount)", "E201"),
        ("check(:order)", "check()", "E202"),
        ("verdict.decision", "verdict.unknown", "E101"),
        (":verdict.decision", ":order.amount", "E201"),
        (
            "rejected => {}",
            "rejected => { let x = :posting.result }",
            "E101",
        ),
        (
            "rejected => {}",
            "rejected => { let order = :order }",
            "E102",
        ),
        (
            "rejected => {}",
            "rejected => { let posting = Ledger.transfer(:order) }",
            "ok",
        ),
    ] {
        let s = src.replace(from, to);
        if code == "ok" {
            assert!(compile("ok.form", &s).valid())
        } else {
            check_error(&s, code)
        }
    }
}

#[test]
fn exhaustive_match() {
    let s = format!("{MODULES}\n{PROCESS}");
    check_error(&s.replace("rejected => {}", ""), "E202");
    check_error(&s.replace("rejected => {}", "unknown => {}"), "E101");
    check_error(&s.replace("rejected => {}", "approved => {}"), "E102");
    check_error(
        &s.replace("approved, rejected", "approved, approved"),
        "E102",
    );
    let d = compile(
        "rfc.form",
        &s.replace("approved, rejected", "approved, rejected, manual_review"),
    );
    assert_eq!(d.diagnostics.len(), 1);
    assert!(d.diagnostics[0].message.contains("manual_review"));
    assert_eq!(d.diagnostics[0].related.len(), 1);
}

#[test]
fn project_graph_and_output_references() {
    let d = load_project(Path::new(PROJECT)).unwrap().document;
    assert!(d.diagnostics.is_empty(), "{:?}", d.diagnostics);
    let calls = d.index.project_refs("bank.capabilities.Ledger.transfer");
    assert_eq!(calls.len(), 1);
    assert_eq!(
        (calls[0].0, calls[0].1.line, calls[0].1.column),
        ("Вызов", 10, 27)
    );
    let fields = d
        .index
        .refs("bank.capabilities.Antifraud.check.output.decision");
    assert_eq!((fields[0].line, fields[0].column), (8, 20));
    assert_eq!(
        d.index
            .refs("bank.capabilities.Transfers.create.input.order")
            .len(),
        2
    );
    assert_eq!(
        d.index.project_refs("bank.capabilities.Transfers.create")[0].0,
        "Источник сценария"
    );
    assert_eq!(
        d.render_logical().unwrap(),
        include_str!("resources/logical.md").replace("\r\n", "\n")
    );
}

#[test]
fn cyclic_calls_keep_all_sites_and_one_edge_per_pair() {
    let d = compile(
        "cycle.form",
        "module A { operation a }\nmodule B { operation b }\nscenario first for A.a { call B.b\ncall B.b }\nscenario second for B.b { call A.a }",
    );
    assert!(d.valid());
    assert_eq!(d.index.calls.len(), 3);
    assert_eq!(d.index.refs("B.b").len(), 3);
    assert_eq!(d.render_logical().unwrap().matches(" --> ").count(), 2);
    assert!(
        !d.index
            .affected(&[d.index.calls[0].caller.clone()].into())
            .is_empty()
    );
}

#[test]
fn cli_levels_and_render() {
    let cli = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_forma"))
            .args(args)
            .output()
            .unwrap()
    };
    let strict = cli(&["check", DRAFT, "--level", "logical", "--strict", "--json"]);
    assert_eq!(strict.status.code(), Some(1));
    assert_eq!(
        serde_json::from_slice::<Vec<serde_json::Value>>(&strict.stdout)
            .unwrap()
            .len(),
        5
    );
    let ok = cli(&["check", PROJECT, "--level", "logical", "--strict", "--json"]);
    assert!(ok.status.success());
    assert_eq!(String::from_utf8(ok.stdout).unwrap().trim(), "[]");
    let render = cli(&["render", PROJECT, "--view", "logical"]);
    assert!(render.status.success());
    assert_eq!(
        String::from_utf8(render.stdout).unwrap(),
        include_str!("resources/logical.md").replace("\r\n", "\n")
    );
    let draft = cli(&["render", DRAFT, "--view", "logical"]);
    assert!(draft.status.success());
    assert!(String::from_utf8(draft.stderr).unwrap().contains("W401"));
    assert!(!String::from_utf8(draft.stdout).unwrap().contains("W401"));
}
