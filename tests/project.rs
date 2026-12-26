use forma::{Project, load_project};
use std::{fs, path::Path, process::Command};

const MANIFEST: &str = r#"
[[packages]]
name = "model"
version = "1.0.0"
files = ["model.form"]
[[packages]]
name = "client"
version = "2.0.0"
files = ["client.form", "other.form"]
"#;

fn build(model: &str, client: &str, other: &str, manifest: &str) -> Project {
    let tmp = tempfile::tempdir().unwrap();
    for (file, text) in [
        ("model.form", model),
        ("client.form", client),
        ("other.form", other),
        ("forma.toml", manifest),
        ("ignored.form", "invalid"),
    ] {
        fs::write(tmp.path().join(file), text).unwrap();
    }
    load_project(&tmp.path().join("forma.toml")).unwrap()
}

#[test]
fn markdown_links_to_original_declaration() {
    let p = load_project(Path::new("examples/packages/forma.toml")).unwrap();
    assert_eq!(p.versions["bank.model"], "1.0.0");
    let d = p.document;
    assert!(d.valid(), "{:?}", d.diagnostics);
    let (site, target) = d
        .index
        .uses
        .iter()
        .find(|(site, _)| site.pos.line == 13 && site.text == "id")
        .unwrap();
    assert_eq!(site.pos.column, 17);
    assert!(target.pos.file.ends_with("model/order.form"));
    assert_eq!((target.pos.line, target.pos.column), (2, 5));
    assert_eq!(d.types[target].base, "bank.model.TransferId");
    assert_eq!(d.index.refs("bank.model.Order").len(), 2);
    assert_eq!(d.index.imports.len(), 1);
}

#[test]
fn imports_are_document_local_and_not_transitive() {
    let d = build(
        "type Id = string\nentity Order { id: Id }",
        "import model { Order }\ntype Alias = Order",
        "type Bad = Order\ntype AlsoBad = Id\ntype Good = Alias",
        MANIFEST,
    )
    .document;
    assert_eq!(d.diagnostics.len(), 2, "{:?}", d.diagnostics);
    assert!(
        d.diagnostics
            .iter()
            .all(|e| e.code == "E101" && e.pos.file.ends_with("other.form"))
    );
    let d = build(
        "type Id = string",
        "import model { Id }",
        "",
        &MANIFEST.replace("client.form\", \"other.form", "other.form\", \"client.form"),
    )
    .document;
    assert!(d.valid());
    assert!(d.index.consumers.is_empty());
}

#[test]
fn import_errors_and_related_locations() {
    for (src, code) in [
        ("import missing { Id }", "E101"),
        ("import model { Typo }", "E101"),
        ("import model { Id, Id }", "E102"),
    ] {
        let d = build("type Id = string", src, "", MANIFEST).document;
        assert_eq!(d.diagnostics[0].code, code);
    }
    let d = build(
        "type Id = string",
        "import model { Id }",
        "type Id = long",
        MANIFEST,
    )
    .document;
    let e = &d.diagnostics[0];
    assert_eq!(e.code, "E102");
    assert!(e.pos.file.ends_with("client.form"));
    assert!(e.related[0].file.ends_with("other.form"));
}

#[test]
fn invalid_manifests() {
    for (m, code) in [
        (
            MANIFEST.replace("name = \"client\"", "name = \"model\""),
            "E102",
        ),
        (MANIFEST.replace("other.form", "./model.form"), "E102"),
        (MANIFEST.replace("other.form", "/absolute.form"), "E202"),
        (
            MANIFEST.replace("other.form", "https://example.org/x.form"),
            "E202",
        ),
        (MANIFEST.replace("1.0.0", "1.x"), "E202"),
        (MANIFEST.replace("1.0.0", "^1"), "E202"),
        ("[[packages]".into(), "E001"),
        ("".into(), "E001"),
    ] {
        let d = build("", "", "", &m).document;
        let e = &d.diagnostics[0];
        assert_eq!(e.code, code);
        assert!(e.pos.file.ends_with("forma.toml"));
        if code == "E102" {
            assert_eq!(e.related.len(), 1);
        }
    }
}

#[test]
fn value_dependencies_and_examples_ignore_manifest_order() {
    for m in [
        MANIFEST.to_string(),
        MANIFEST.replace("client.form\", \"other.form", "other.form\", \"client.form"),
    ] {
        let d = build(
            "entity Order { amount: long }",
            "import model { Order }\nlet row = Order { amount = :number }\n:row.to_json()",
            "let number = 42",
            &m,
        )
        .document;
        assert!(d.valid(), "{:?}", d.diagnostics);
        assert_eq!(
            d.examples.values().next().unwrap(),
            "{\n  \"amount\": 42\n}"
        );
    }
}

#[test]
fn nominal_types_keep_their_defining_package() {
    let d = build(
        "type Id = long\nentity Order { id: Id }",
        "import model { Order }\nlet row = Order { id = :number }",
        "let number = 42",
        MANIFEST,
    )
    .document;
    assert_eq!(d.diagnostics[0].code, "E201");
    assert!(d.diagnostics[0].message.contains("model.Id"));
}

#[test]
fn value_cycles_are_diagnosed() {
    let d = build("", "let a = :b", "let b = :a", MANIFEST).document;
    assert_eq!(d.diagnostics[0].code, "E102");
}

#[test]
fn cli_checks_files_and_prints_grouped_refs() {
    let cli = || Command::new(env!("CARGO_BIN_EXE_forma"));
    let path = "examples/packages/forma.toml";
    let out = cli()
        .args(["check", path, "--strict", "--json"])
        .output()
        .unwrap();
    assert!(out.status.success());
    assert_eq!(String::from_utf8(out.stdout).unwrap().trim(), "[]");
    let out = cli()
        .args(["refs", path, "bank.model.Order"])
        .output()
        .unwrap();
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8(out.stdout).unwrap().replace("\r\n", "\n"),
        "Импорт  examples/packages/client/preview.form.md:4:21\nИспользование типа  examples/packages/client/preview.form.md:11:12\n"
    );
    let tmp = tempfile::tempdir().unwrap();
    fs::write(tmp.path().join("forma.toml"), MANIFEST).unwrap();
    let out = cli()
        .current_dir(tmp.path())
        .args(["check", "forma.toml"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("model.form"));
}
