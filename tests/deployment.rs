use forma::{Boundary, Document, compile, diff, load_project};
use std::{fs, path::Path, process::Command};

const MONO: &str = "examples/deployment/monolith.toml";
const BANK: &str = "examples/deployment/banking.toml";
const SPLIT: &str = "examples/deployment/accounting.toml";

fn snapshot(path: &str) -> Document {
    let d = load_project(Path::new(path)).unwrap().document;
    assert!(d.diagnostics.is_empty(), "{:?}", d.diagnostics);
    d
}
fn cli(args: &[&str], code: i32) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_forma"))
        .args(args)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(code), "{:?}", output);
    String::from_utf8(output.stdout)
        .unwrap()
        .replace("\r\n", "\n")
}
fn report(a: &str, b: &str) -> String {
    let left = compile("left.form", a);
    let right = compile("right.form", b);
    assert!(
        left.valid() && right.valid(),
        "{:?} {:?}",
        left.diagnostics,
        right.diagnostics
    );
    diff(&left, &right).unwrap().join("\n")
}

#[test]
fn one_process_three_placements() {
    let logical = snapshot("examples/logical/forma.toml")
        .render_logical()
        .unwrap();
    for (n, file) in [MONO, BANK, SPLIT].into_iter().enumerate() {
        let d = snapshot(file);
        assert_eq!(d.render_logical().unwrap(), logical);
        assert_eq!(
            d.index
                .calls
                .iter()
                .filter(|c| d.index.boundary(c) == Boundary::CrossService)
                .count(),
            n
        );
        assert_eq!(d.deployment_warnings().len(), n);
        assert_eq!(d.render_services().unwrap().matches(" --> ").count(), n);
    }
    let first = cli(&["diff", MONO, BANK], 0);
    assert!(first.contains("Antifraud.check") && !first.contains("Ledger.transfer"));
    let second = cli(&["diff", BANK, SPLIT], 0);
    assert_eq!(
        second,
        include_str!("resources/deployment.txt").replace("\r\n", "\n")
    );
    assert_eq!(
        second.matches("внутри сервиса → между сервисами").count(),
        1
    );
    assert!(second.contains("journeys.form.md:10:27") && !second.contains("Antifraud.check"));
    let back = cli(&["diff", SPLIT, BANK], 0);
    assert!(back.contains("между сервисами → внутри сервиса"));
    assert!(!back.contains("Ревью"));
}

#[test]
fn grouped_references_and_services() {
    let refs = cli(&["refs", SPLIT, "bank.capabilities.Ledger"], 0);
    assert!(refs.contains("Размещение  examples/deployment/accounting.form:15:16"));
    let out = cli(&["render", SPLIT, "--view", "services"], 0);
    assert_eq!(
        out,
        include_str!("resources/services.md").replace("\r\n", "\n")
    );
    assert_eq!(out, cli(&["render", SPLIT, "--view", "services"], 0));
}

#[test]
fn deployment_level_is_cumulative() {
    cli(&["check", SPLIT, "--strict"], 0);
    cli(&["check", MONO, "--level", "deployment", "--strict"], 0);
    cli(&["check", BANK, "--level", "deployment"], 0);
    let json = cli(
        &[
            "check",
            SPLIT,
            "--level",
            "deployment",
            "--strict",
            "--json",
        ],
        1,
    );
    let messages: Vec<serde_json::Value> = serde_json::from_str(&json).unwrap();
    assert_eq!(messages.len(), 2);
    assert_eq!(messages[1]["code"], "W405");
    assert_eq!(messages[1]["line"], 10);
    assert_eq!(messages[1]["column"], 27);
    assert!(
        messages[1]["related"][0]["file"]
            .as_str()
            .unwrap()
            .ends_with("modules.form")
    );
    let json = cli(
        &[
            "check",
            "examples/logical/draft.form",
            "--json",
            "--level",
            "deployment",
        ],
        0,
    );
    assert!(json.contains("W401") && json.contains("W402") && json.contains("W403"));
}

#[test]
fn placement_errors_across_files() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("forma.toml");
    fs::write(
        &path,
        "[[packages]]\nname='test'\nversion='1.0.0'\nfiles=['b.form','a.form']",
    )
    .unwrap();
    fs::write(
        temp.path().join("a.form"),
        "service first { implements A }\nmodule A {}",
    )
    .unwrap();
    fs::write(
        temp.path().join("b.form"),
        "service second {\n implements A\n}",
    )
    .unwrap();
    let result = cli(&["check", path.to_str().unwrap(), "--json"], 1);
    let errors: Vec<serde_json::Value> = serde_json::from_str(&result).unwrap();
    assert_eq!(errors.len(), 1);
    let e = &errors[0];
    assert_eq!(e["code"], "E102");
    assert!(e["file"].as_str().unwrap().ends_with("b.form"));
    assert_eq!(e["line"], 2);
    assert!(
        e["related"][0]["file"]
            .as_str()
            .unwrap()
            .ends_with("a.form")
    );
    assert_eq!(e["related"][0]["line"], 1);
    cli(&["diff", BANK, path.to_str().unwrap()], 1);
    for (src, code) in [
        ("service a { implements Typo }", "E101"),
        ("service a { owner x\nowner y }", "E102"),
        (
            "module A {}\nservice a { implements A\nimplements A }",
            "E102",
        ),
    ] {
        assert_eq!(compile("x.form", src).diagnostics[0].code, code);
    }
}

#[test]
fn partial_and_external_calls_are_not_network_edges() {
    let src = "module A { operation run }\nmodule B { operation get }\nservice first { implements B }\nscenario s for A.run { call B.get }\nscenario user { call B.get }";
    let d = compile("a.form", src);
    assert!(d.valid());
    let warnings = d.deployment_warnings();
    assert_eq!(
        warnings.iter().map(|w| w.code).collect::<Vec<_>>(),
        ["W403", "W404"]
    );
    assert_eq!(d.index.boundary(&d.index.calls[0]), Boundary::Unknown);
    assert_eq!(d.index.boundary(&d.index.calls[1]), Boundary::External);
    let render = d.render_services().unwrap();
    assert!(!render.contains("-->"));
    assert!(render.contains("не назначен") && render.contains("не задан"));
}

#[test]
fn owner_change_without_calls() {
    let s = "module A {}\nservice first { owner team_a\n implements A }";
    let out = report(s, &s.replace("team_a", "team_b"));
    assert!(out.contains("first (team_a) → first (team_b)"));
    assert!(out.contains("не содержит сценариев"));
    assert!(!out.contains("Ревью"));
}

#[test]
fn moved_caller_and_repeated_sites() {
    let a = "module A { operation x }\nmodule B { operation y }\nservice main { owner core\nimplements B\nimplements A }\nscenario s for A.x { call B.y\ncall B.y }";
    let b = a.replace("implements A", "}\nservice next { owner team\nimplements A");
    let out = report(a, &b);
    assert!(out.contains("A.x · main (core) → next (team)"));
    assert_eq!(out.matches("Ревью").count(), 1);
    assert_eq!(out.matches("Место вызова").count(), 4);
    assert!(out.contains("Сигнатура      не проверено"));
    let renamed = report(&b, &b.replace("owner team", "owner other"));
    assert!(renamed.contains("next (team) → next (other)"));
    assert!(!renamed.contains("Ревью"));
}

#[test]
fn indirect_consumers_and_nested_schema_changes() {
    let a = "entity Data { value: long }\nmodule A { operation x }\nmodule B { operation y }\nmodule C { operation z { input { data: Data } output {} } }\nservice one { owner core\nimplements A\nimplements B\nimplements C }\nscenario s for A.x { call B.y }\nscenario t for B.y { call C.z }\nscenario cycle for B.y { call A.x }";
    let b = a
        .replace("implements C", "}\nservice two { owner team\nimplements C")
        .replace("value: long", "value: string");
    let out = report(a, &b);
    assert!(out.contains("Косвенный потребитель    A.x · one (core)"));
    assert!(out.contains("Сигнатура      изменена"));
}
