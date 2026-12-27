use forma::{Document, compile, load_project};
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

const FIXTURE: &str = "examples/reproducibility/forma.toml";
const REVERSED: &str = "examples/reproducibility/reordered.toml";
const KAFKA: &str = "examples/contracts/kafka.toml";

fn cli(args: &[&str], exit: i32) -> Output {
    let result = Command::new(env!("CARGO_BIN_EXE_forma"))
        .args(args)
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(exit), "{args:?} {result:?}");
    result
}
fn render(file: &str, view: &str) -> Output {
    let mut args = vec!["render", file, "--view", view];
    if view == "sequence" {
        args.extend(["--scenario", "checkout"])
    }
    cli(&args, 0)
}
fn document(path: &Path) -> Document {
    let d = load_project(path).unwrap().document;
    assert!(d.valid(), "{:?}", d.diagnostics);
    d
}

#[test]
fn cli_outputs_are_byte_identical() {
    for view in ["logical", "services", "integrations", "sequence"] {
        let first = render(FIXTURE, view);
        assert!(!first.stdout.is_empty());
        assert!(first.stderr.is_empty());
        assert_eq!(first.stdout, render(FIXTURE, view).stdout);
        assert_eq!(first.stdout, render(REVERSED, view).stdout);
    }
    for level in ["logical", "deployment", "implementation"] {
        let check = |p| cli(&["check", p, "--level", level, "--json"], 0);
        assert_eq!(check(FIXTURE).stdout, check(REVERSED).stdout);
    }
    let compare = |p| cli(&["diff", FIXTURE, p, "--fail-on-breaking"], 0);
    assert_eq!(compare(FIXTURE).stdout, compare(REVERSED).stdout);
}

#[test]
fn all_file_and_package_orders_preserve_analysis() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("forma.toml");
    let orders = ["orders.form", "checkout.form.md", "placement.form"];
    let stock = ["stock.form", "release.form"];
    for src in orders.iter().chain(&stock) {
        fs::copy(
            Path::new(FIXTURE).parent().unwrap().join(src),
            temp.path().join(src),
        )
        .unwrap();
    }
    let mut baseline = None;
    let mut checked = 0;
    for i in 0..3 {
        for j in (0..3).filter(|j| *j != i) {
            let files = [orders[i], orders[j], orders[3 - i - j]];
            for inventory in [stock, [stock[1], stock[0]]] {
                let a =
                    format!("[[packages]]\nname='bank.orders'\nversion='1.0.0'\nfiles={files:?}\n");
                let b = format!(
                    "[[packages]]\nname='bank.stock'\nversion='1.0.0'\nfiles={inventory:?}\n"
                );
                for manifest in [format!("{a}{b}"), format!("{b}{a}")] {
                    fs::write(&path, manifest).unwrap();
                    let d = document(&path);
                    let result = (
                        d.render_logical().unwrap(),
                        d.render_services().unwrap(),
                        d.render_integrations().unwrap(),
                        d.render_sequence("checkout").unwrap(),
                        serde_json::to_vec(&d.implementation_warnings()).unwrap(),
                        serde_json::to_vec(&d.index.project_refs("bank.stock.Stock.reserve"))
                            .unwrap(),
                    );
                    if let Some(first) = &baseline {
                        assert_eq!(first, &result)
                    } else {
                        baseline = Some(result)
                    }
                    checked += 1;
                }
            }
        }
    }
    assert_eq!(checked, 24);
}

#[test]
fn cyclic_graph_keeps_every_site_but_sequence_is_finite() {
    let refs = |file, name| String::from_utf8(cli(&["refs", file, name], 0).stdout).unwrap();
    let reserve = refs(FIXTURE, "bank.stock.Stock.reserve");
    assert_eq!(reserve.matches("Вызов  ").count(), 3);
    for name in [
        "bank.stock.Stock.reserve",
        "bank.stock.Stock.release",
        "bank.orders.Orders.submit",
    ] {
        let positions = refs(FIXTURE, name);
        assert!(positions.contains("Вызов  "));
        assert_eq!(positions, refs(REVERSED, name));
    }
    let d = document(Path::new(FIXTURE));
    assert_eq!(d.index.calls.len(), 5);
    assert_eq!(d.render_logical().unwrap().matches(" --> ").count(), 3);
    let sequence = d.render_sequence("bank.orders.checkout").unwrap();
    assert_eq!(
        sequence,
        include_str!("resources/checkout.md").replace("\r\n", "\n")
    );
    assert_eq!(sequence.matches("p0->>p1: reserve").count(), 2);
    assert!(sequence.contains("транспорт не задан"));
    assert!(!sequence.contains("resubmit"));
    assert!(!sequence.contains("checkout.form.md:25:"));
    assert_eq!(sequence.matches("alt :").count(), 2);
    let backward = d.render_sequence("resubmit").unwrap();
    assert!(backward.contains("submit → submitted"));
    assert!(!backward.contains("reserve"));
}

#[test]
fn sequence_uses_selected_transport_and_preserves_branches() {
    let short = cli(
        &[
            "render",
            KAFKA,
            "--view",
            "sequence",
            "--scenario",
            "own_transfer",
        ],
        0,
    );
    let full = cli(
        &[
            "render",
            KAFKA,
            "--scenario",
            "bank.architecture.own_transfer",
            "--view",
            "sequence",
        ],
        0,
    );
    assert_eq!(short.stdout, full.stdout);
    assert_eq!(
        String::from_utf8(short.stdout).unwrap(),
        include_str!("resources/sequence.md").replace("\r\n", "\n")
    );
    let http = document(Path::new("examples/contracts/http.toml"))
        .render_sequence("own_transfer")
        .unwrap();
    assert!(http.contains("p0->>p1: check → verdict · HTTP"));
    let manual = document(Path::new("examples/compatibility/after/forma.toml"))
        .render_sequence("own_transfer")
        .unwrap();
    assert!(manual.contains("else :verdict.decision = manual_review"));
    assert_eq!(manual.matches("transfer → posting").count(), 1);
    let draft = compile(
        "external.form",
        "module A { operation log }\nscenario external { let tag = \"a|b\"\ncall A.log\ncall A.log }",
    );
    let external = draft.render_sequence("external").unwrap();
    assert!(external.contains("actor p0 as external"));
    assert_eq!(external.matches("call log · транспорт не задан").count(), 2);
    assert!(external.contains("Note over p0: let tag"));
    assert!(!external.contains("p1->>p0"));
}

#[test]
fn scenario_selection_is_explicit_and_file_safe() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("forma.toml");
    let mut manifest = String::new();
    for name in ["west", "east"] {
        manifest.push_str(&format!(
            "[[packages]]\nname='{name}'\nversion='1.0.0'\nfiles=['{name}.form']\n"
        ));
        fs::write(
            tmp.path().join(format!("{name}.form")),
            "scenario example {}",
        )
        .unwrap();
    }
    fs::write(&path, manifest).unwrap();
    let file = path.to_str().unwrap();
    let output = tmp.path().join("sequence.md");
    fs::write(&output, "keep").unwrap();
    let dest = output.to_str().unwrap();
    let err = cli(
        &[
            "render",
            file,
            "--view",
            "sequence",
            "--scenario",
            "example",
            "-o",
            dest,
        ],
        2,
    );
    assert!(
        String::from_utf8(err.stderr)
            .unwrap()
            .contains("east.example, west.example")
    );
    cli(
        &[
            "render",
            file,
            "--view",
            "sequence",
            "--scenario",
            "missing",
            "-o",
            dest,
        ],
        2,
    );
    cli(&["render", file, "--view", "sequence"], 2);
    cli(
        &[
            "render",
            file,
            "--view",
            "services",
            "--scenario",
            "example",
        ],
        2,
    );
    assert_eq!(fs::read_to_string(&output).unwrap(), "keep");
    cli(
        &[
            "render",
            file,
            "-o",
            dest,
            "--scenario",
            "west.example",
            "--view",
            "sequence",
        ],
        0,
    );
    assert!(
        fs::read_to_string(&output)
            .unwrap()
            .contains("actor p0 as west.example")
    );
    let src = tmp.path().join("east.form");
    cli(
        &[
            "render",
            file,
            "--view",
            "sequence",
            "--scenario",
            "west.example",
            "-o",
            src.to_str().unwrap(),
        ],
        2,
    );
    assert_eq!(fs::read_to_string(src).unwrap(), "scenario example {}");
}

#[test]
fn implementation_sequence_is_scoped_to_one_body() {
    let output = cli(
        &[
            "render",
            FIXTURE,
            "--view",
            "sequence",
            "--implement",
            "Orders.submit",
        ],
        0,
    );
    let text = String::from_utf8(output.stdout).unwrap();
    assert_eq!(
        text,
        document(Path::new(REVERSED))
            .render_implementation_sequence("bank.orders.Orders.submit")
            .unwrap()
    );
    assert_eq!(
        text.matches("p0->>p1: reserve(:id) → first · HTTP").count(),
        1
    );
    assert!(text.contains("bank.orders.warehouse"));
    assert!(!text.contains("retry"));
    assert!(!text.contains("release"));
    cli(
        &[
            "render",
            FIXTURE,
            "--view",
            "sequence",
            "--implement",
            "Orders.submit",
            "--scenario",
            "checkout",
        ],
        2,
    );
    assert!(
        document(Path::new(FIXTURE))
            .render_implementation_sequence("Stock.reserve")
            .is_err()
    );
}

#[test]
fn implementation_sequence_preserves_local_steps_and_loops() {
    let d = compile(
        "loop.form",
        r#"module Batch { operation run { input { ids: list[long] } output {} } }
implement Batch.run {
    when :ids is not empty {
        for each id in :ids {
            let copy = :id
        }
    }
}"#,
    );
    assert!(d.valid(), "{:?}", d.diagnostics);
    let text = d.render_implementation_sequence("Batch.run").unwrap();
    assert!(text.contains("opt :ids is not empty\n        loop for each id in :ids\n            Note over p0: let copy = :id\n        end\n    end"));
}

#[test]
fn depth_counts_calls_and_preserves_return_targets() {
    let args = [
        "render",
        "examples/nested.form",
        "--view",
        "sequence",
        "--implement",
        "Checkout.submit",
    ];
    let render = |depth| {
        String::from_utf8(cli(&[&args[..], &["--depth", depth]].concat(), 0).stdout).unwrap()
    };
    let zero = render("0");
    assert_eq!(zero.as_bytes(), cli(&args, 0).stdout);
    assert!(!zero.contains("Risk.check"));
    let one = render("1");
    assert!(one.contains("p1->>p2: check(:amount) → risk"));
    assert!(!one.contains("p2-->>"));
    let two = render("2");
    assert_eq!(two.matches("p2-->>p1: return").count(), 2);
    assert!(two.contains("p1-->>p0: return"));
    assert!(two.contains("p0-->>caller: return"));
    assert_eq!(two, render("100"));
    for value in ["-1", "abc"] {
        cli(&[&args[..], &["--depth", value]].concat(), 2);
    }
    cli(
        &[
            "render",
            FIXTURE,
            "--view",
            "sequence",
            "--scenario",
            "checkout",
            "--depth",
            "1",
        ],
        2,
    );
}

#[test]
fn expansion_stops_only_on_the_active_path() {
    let d = compile(
        "cycle.form",
        r#"module A { operation run { input {} output {} } }
module B { operation run { input {} output {} } }
implement A.run {
    when true {
        let first = B.run()
    }
    let second = B.run()
}
implement B.run {
    let again = A.run()
    return {}
}"#,
    );
    assert!(d.valid(), "{:?}", d.diagnostics);
    let text = d
        .render_implementation_sequence_with_depth("A.run", 50)
        .unwrap();
    assert_eq!(text.matches("p1->>p0: run()").count(), 2);
    assert_eq!(text.matches("Рекурсивный вызов").count(), 2);
    assert_eq!(text.matches("p1-->>p0: return").count(), 2);
    assert!(!text.contains("break return"));
}
