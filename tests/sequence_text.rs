use forma::{
    DiagramOptions, Entry, GroupBy, Language, SequenceDictionary, SequenceRenderOptions, compile,
    load_project,
};
use std::{fs, path::Path, process::Command};

fn render(args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_forma"))
        .arg("render")
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn localized_documents() {
    for (lang, expected) in [
        ("ru", include_str!("resources/booking-ru.md")),
        ("en", include_str!("resources/booking-en.md")),
    ] {
        let actual = render(&[
            "examples/sequence.form",
            "--view",
            "sequence",
            "--implement",
            "Booking.create",
            "--trace",
            "--dict",
            "examples/diagrams.toml",
            "--lang",
            lang,
        ]);
        assert_eq!(actual, expected.replace("\r\n", "\n"));
    }
    let en = render(&[
        "examples/contracts/kafka.toml",
        "--lang",
        "en",
        "--view",
        "sequence",
        "--scenario",
        "own_transfer",
    ]);
    assert_eq!(
        en,
        include_str!("resources/sequence-en.md").replace("\r\n", "\n")
    );
    let http = render(&[
        "examples/contracts/http.toml",
        "--view",
        "sequence",
        "--scenario",
        "own_transfer",
        "--lang",
        "en",
    ]);
    assert!(http.contains("order from body"));
}

#[test]
fn precedence_notes_and_fallback() {
    let source = r#"module A {
    // @label ru Записать
    operation log
}
scenario external {
    // private
    call A.log
    // @note ru Первая
    // @note ru Вторая
    // @label ru Ещё раз
    call A.log
}"#;
    let source = format!("\x60\x60\x60forma\n{source}\n\x60\x60\x60\n").replace('\n', "\r\n");
    let doc = compile("a.form.md", &source);
    assert!(doc.valid(), "{:?}", doc.diagnostics);
    let ru = doc.render_sequence("external").unwrap();
    assert!(ru.contains("p0->>p1: Записать\n    Note over p0: Первая\n    Note over p0: Вторая\n    p0->>p1: Ещё раз"));
    assert!(!ru.contains("private"));
    let dict = SequenceDictionary::from_toml(
        r#"
[ru.operations]
"A.log"="Сохранить"
[ru.templates]
call="Запрос {operation}"
[en.templates]
call="Request {operation}"
"#,
    )
    .unwrap();
    let view = |language, dictionary| {
        doc.render_sequence_with_options(
            Entry::Scenario("external"),
            SequenceRenderOptions {
                language,
                dictionary,
                ..Default::default()
            },
        )
        .unwrap()
    };
    let translated = view(Language::Ru, Some(&dict));
    assert!(translated.contains("p0->>p1: Сохранить") && translated.contains("p0->>p1: Ещё раз"));
    let en = view(Language::En, Some(&dict));
    assert_eq!(en.matches("Request A.log").count(), 2);
    assert!(!en.contains("Note over"));
    assert_eq!(view(Language::En, None).matches("Call A.log").count(), 2);
}

#[test]
fn project_preserves_positions_and_match_labels() {
    let dir = tempfile::tempdir().unwrap();
    let root = Path::new("examples/reproducibility");
    for name in [
        "forma.toml",
        "orders.form",
        "checkout.form.md",
        "placement.form",
        "stock.form",
        "release.form",
    ] {
        let source = fs::read_to_string(root.join(name))
            .unwrap()
            .replace(
                "operation reserve",
                "// @label ru Резервировать\noperation reserve",
            )
            .replace(
                "match :first.state",
                "// @label ru Статус\nmatch :first.state",
            )
            .replacen("available =>", "// @label ru В наличии\navailable =>", 1)
            .replace("let retry", "// @label ru Повторить\nlet retry");
        fs::write(dir.path().join(name), source).unwrap();
    }
    let doc = load_project(&dir.path().join("forma.toml"))
        .unwrap()
        .document;
    let ru = doc.render_sequence("checkout").unwrap();
    for part in [
        "Резервировать · HTTP",
        "Повторить · HTTP",
        "alt В наличии",
        "else Статус — unavailable",
    ] {
        assert!(ru.contains(part), "{ru}")
    }
    let dict = SequenceDictionary::from_toml(
        "[ru.operations]\n'bank.stock.Stock.reserve'='Забронировать'",
    )
    .unwrap();
    let view = doc
        .render_sequence_with_options(
            Entry::Scenario("checkout"),
            SequenceRenderOptions {
                dictionary: Some(&dict),
                ..Default::default()
            },
        )
        .unwrap();
    assert!(view.contains("Забронировать · HTTP"));
}

#[test]
fn trace_drops_hidden_notes_and_escapes_text() {
    let doc = compile(
        "steps.form",
        r#"module A {
    operation run { input {} output {} }
    operation log { input {} output {} }
}
implement A.run {
    when false {
        // @note en unreachable
        let skipped = A.log()
    }
    // @note en <tag>; %% #60;
    // @label en Send & save
    let sent = A.log()
}"#,
    );
    for group_by in [
        GroupBy::Operation,
        GroupBy::Module,
        GroupBy::Service,
        GroupBy::Resource,
    ] {
        let view = doc
            .render_sequence_with_options(
                Entry::Implementation("A.run"),
                SequenceRenderOptions {
                    language: Language::En,
                    diagram: DiagramOptions {
                        trace: true,
                        group_by,
                        depth: None,
                    },
                    ..Default::default()
                },
            )
            .unwrap();
        assert!(!view.contains("unreachable"));
        assert_eq!(
            view.contains("Send #38; save"),
            group_by != GroupBy::Resource
        );
        assert_eq!(
            view.contains("#60;tag#62;#59; #37;#37; #35;60#59;"),
            group_by != GroupBy::Resource
        );
    }
}

#[test]
fn invalid_directives_only_affect_sequences() {
    for comments in [
        "// @label de falsch",
        "// @note en",
        "// @label ru X\n// @label ru Y",
        "// @label ru X\n",
    ] {
        let doc = compile(
            "bad.form",
            &format!(
                "module A {{ operation log }}\nscenario external {{\n{comments}\ncall A.log\n}}"
            ),
        );
        assert!(doc.valid());
        assert!(
            doc.render_sequence("external")
                .unwrap_err()
                .contains("bad.form:")
        );
        assert!(
            doc.render_flowchart(Some(Entry::Scenario("external")), Default::default())
                .is_ok()
        );
    }
}

#[test]
fn invalid_cli_and_dictionary_do_not_overwrite_output() {
    for value in [
        "unknown='text'",
        "call='{name}'",
        "call='{operation'",
        "call='}'",
        "return=3",
    ] {
        assert!(SequenceDictionary::from_toml(&format!("[ru.templates]\n{value}")).is_err());
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("result.md");
    fs::write(&path, "keep").unwrap();
    for args in [
        ["--lang", "fr"],
        ["--dict", "missing-dictionary.toml"],
        ["--dict", "examples/contracts/http.toml"],
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_forma"))
            .args([
                "render",
                "examples/sequence.form",
                "--view",
                "sequence",
                "--implement",
                "Booking.create",
            ])
            .args(args)
            .arg("-o")
            .arg(&path)
            .output()
            .unwrap();
        assert!(!out.status.success());
        assert_eq!(fs::read_to_string(&path).unwrap(), "keep");
    }
}
