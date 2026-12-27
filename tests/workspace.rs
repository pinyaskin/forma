use forma::workspace::{ApplyOptions, Batch, Workspace};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

fn cli(dir: &Path, args: &[&str], input: &str, ok: bool) -> String {
    let mut child = Command::new(env!("CARGO_BIN_EXE_forma"))
        .current_dir(dir)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(
        out.status.success(),
        ok,
        "{args:?} {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}
#[test]
fn wizard_cancel_eof_commit_and_discovery() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    cli(root, &["init"], "", true);
    let file = root.join("model.form");
    let args = ["entity", "add"];
    cli(root, &args, "Order\ny\nid\n1\nn\nn\n", true);
    cli(root, &args, "Order\ny\nid\n1\nn\n", false);
    assert_eq!(fs::read_to_string(&file).unwrap(), "");
    let diff = cli(root, &args, "Order\nда\nid\n1\nнет\nда\n", true);
    assert!(diff.contains("+    id: string"));
    cli(root, &["init"], "", false);
    let sub = root.join("sub");
    fs::create_dir(&sub).unwrap();
    cli(&sub, &["field", "add"], "1\namount\n3\ny\n", true);
    cli(&sub, &["check"], "", true);
    cli(&sub, &["render"], "", true);
    assert_eq!(
        fs::read_to_string(file).unwrap(),
        "entity Order {\n    id: string\n    amount: decimal\n}\n"
    );
}
#[test]
fn linked_rename_preserves_markdown_and_other_fields() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let model = root.join("a.form");
    let md = root.join("b.md");
    fs::write(root.join("forma.toml"),"[[packages]]\nname='a'\nversion='1'\nfiles=['a.form']\n[[packages]]\nname='b'\nversion='1'\nfiles=['b.md']").unwrap();
    fs::write(
        &model,
        "entity Order { id: string }\nentity Other { id: long }\n",
    )
    .unwrap();
    let source = "Заказ Order.id\r\n\r\n~~~forma\r\nimport a { Order }\r\ninput { order: Order }\r\nlet id = :order.id // Order.id\r\n~~~\r\n";
    fs::write(&md, source).unwrap();
    cli(
        root,
        &["field", "rename", "Order.id", "key", "--dry-run"],
        "",
        true,
    );
    assert_eq!(fs::read_to_string(&md).unwrap(), source);
    cli(root, &["field", "rename", "Order.id", "key"], "", true);
    cli(root, &["entity", "rename", "a.Order", "Purchase"], "", true);
    assert_eq!(
        fs::read_to_string(&md).unwrap(),
        source
            .replace(":order.id", ":order.key")
            .replace("{ Order }", "{ Purchase }")
            .replace(": Order", ": Purchase")
    );
    assert_eq!(
        fs::read_to_string(&model).unwrap(),
        "entity Purchase { key: string }\nentity Other { id: long }\n"
    );
    cli(
        root,
        &[
            "entity",
            "add",
            "Cart",
            "--package",
            "b",
            "--field",
            "items:list[Other]",
        ],
        "",
        true,
    );
    assert!(
        fs::read_to_string(md)
            .unwrap()
            .contains("import a { Other }")
    );
}
#[test]
fn annotated_fields_keep_comments_and_crlf() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = root.join("one.form");
    let source =
        "entity A {\r\n    @title \"Сумма\" @json \"amt\" amount: list[long]? // notes\r\n}\r\n";
    fs::write(&path, source).unwrap();
    cli(
        root,
        &[
            "field",
            "set",
            "A.amount",
            "--type",
            "decimal",
            "--project",
            "one.form",
        ],
        "",
        true,
    );
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        source.replace("list[long]?", "decimal")
    );
    cli(
        root,
        &["field", "remove", "A.amount", "--project", "one.form"],
        "",
        true,
    );
    let text = fs::read_to_string(path).unwrap();
    assert!(text.contains("// notes\r\n") && !text.contains("@title"));
}
#[test]
fn studio_snapshot_tracks_separate_edits_and_invalid_sources() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("forma.toml");
    let file = dir.path().join("model.form");
    Workspace::init(dir.path(), "shop").unwrap();
    let mut ws = Workspace::inspect(&path).unwrap();
    let add_entity: Batch =
        serde_json::from_str(r#"{"version":1,"commands":[{"kind":"add_entity","name":"Order"}]}"#)
            .unwrap();
    let add_field: Batch = serde_json::from_str(
        r#"{"version":1,"commands":[{"kind":"add_field","entity":"shop.Order","name":"id","field_type":{"kind":"string"}}]}"#,
    ).unwrap();
    for batch in [&add_entity, &add_field] {
        let before = fs::read_to_string(&file).unwrap();
        let plan = ws.plan(batch).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), before);
        ws.apply(plan, ApplyOptions::default()).unwrap();
    }
    let reopened = Workspace::open(&path).unwrap();
    assert_eq!(ws.sources(), reopened.sources());
    let entries = reopened.query(forma::workspace::Query::List).unwrap();
    assert_eq!(entries[0].fields["id"], "string");
    fs::write(file, "entity Broken {").unwrap();
    assert!(Workspace::open(&path).is_err());
    let invalid = Workspace::inspect(&path).unwrap();
    assert!(!invalid.document().valid());
    assert!(invalid.plan(&add_entity).is_err());
}

#[test]
fn batch_validates_before_writing_and_rejects_stale_snapshot() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    Workspace::init(root, "shop").unwrap();
    let file = root.join("model.form");
    let json = r#"{"version":1,"commands":[{"kind":"add_entity","name":"Order"},{"kind":"add_field","entity":"Order","name":"id","field_type":{"kind":"string"}}]}"#;
    let batch: Batch = serde_json::from_str(json).unwrap();
    let mut ws = Workspace::open(&root.join("forma.toml")).unwrap();
    let plan = ws.plan(&batch).unwrap();
    fs::write(&file, "// user\n").unwrap();
    assert!(ws.apply(plan, ApplyOptions::default()).is_err());
    let changes = root.join("changes.json");
    fs::write(&changes, json.replace("\"id\"", "\"Bad\"")).unwrap();
    cli(root, &["apply", "changes.json"], "", false);
    fs::write(&changes, json).unwrap();
    let preview = cli(root, &["plan", "changes.json", "--json"], "", true);
    assert!(
        serde_json::from_str::<serde_json::Value>(&preview).unwrap()["diff"]
            .as_str()
            .unwrap()
            .contains("+    id: string")
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), "// user\n");
    cli(root, &["apply", "changes.json"], "", true);
    assert!(fs::read_to_string(file).unwrap().contains("id: string"));
    cli(
        root,
        &[
            "field",
            "add",
            "Order.name",
            "--type",
            "string\n}\nentity Extra {",
        ],
        "",
        false,
    );
    cli(root, &["entity", "remove", "Order"], "", true);
    assert!(cli(root, &["list"], "", true).is_empty());
}
#[test]
fn edit_menu_selects_action_and_validates_field_name() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    Workspace::init(root, "shop").unwrap();
    cli(
        root,
        &["entity", "add"],
        "Tags\ny\nvalues\n8\n7\n1\nn\ny\n",
        true,
    );
    assert!(
        fs::read_to_string(root.join("model.form"))
            .unwrap()
            .contains("values: list[string]?")
    );
    cli(root, &["entity", "remove", "Tags"], "", true);
    cli(root, &["edit"], "1\nOrder\ny\nInvalid\nid\n1\nn\ny\n", true);
    cli(root, &["edit"], "5\n1\n1\n2\ny\n", true);
    cli(root, &["edit"], "6\n1\n1\norder_id\ny\n", true);
    let result = cli(root, &["show", "Order", "--json"], "", true);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&result).unwrap()[0]["fields"]["order_id"],
        "long"
    );
    cli(root, &["edit"], "7\n1\n1\nn\n", true);
    assert!(
        fs::read_to_string(root.join("model.form"))
            .unwrap()
            .contains("order_id: long")
    );
}
