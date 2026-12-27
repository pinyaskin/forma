use forma::workspace::Workspace;
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};

fn cli(root: &Path, action: &str, commands: Value, ok: bool) -> String {
    fs::write(
        root.join("commands.json"),
        json!({"version":1,"commands":commands}).to_string(),
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_forma"))
        .current_dir(root)
        .args(action.split_whitespace())
        .args(["commands.json", "--json"])
        .output()
        .unwrap();
    assert_eq!(
        out.status.success(),
        ok,
        "{} {}",
        String::from_utf8_lossy(&out.stderr),
        String::from_utf8_lossy(&out.stdout)
    );
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn draft_modules_calls_and_rename() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    Workspace::init(root, "bank").unwrap();
    let file = root.join("model.form");
    let mut commands = vec![];
    for (module, name) in [
        ("Transfers", "create"),
        ("Antifraud", "check"),
        ("Ledger", "transfer"),
    ] {
        commands.push(json!({"kind":"add_module","name":module}));
        commands.push(json!({"kind":"add_operation","module":module,"name":name}));
    }
    cli(root, "plan", json!(commands), true);
    assert_eq!(fs::read_to_string(&file).unwrap(), "");
    cli(root, "apply", json!(commands), true);
    let draft = include_str!("../examples/logical/draft.form").replace("\r\n", "\n");
    assert_eq!(
        fs::read_to_string(&file).unwrap().trim(),
        draft.split_once("scenario").unwrap().0.trim()
    );
    fs::write(&file, &draft).unwrap();
    let rename = json!([{"kind":"rename_module","target":"bank.Antifraud","new_name":"Risk"}]);
    cli(root, "apply", rename.clone(), false);
    cli(root, "apply --allow-breaking", rename, true);
    let view = Workspace::open(&root.join("forma.toml"))
        .unwrap()
        .architecture();
    assert_eq!(view.modules.len(), 3);
    assert_eq!(view.calls.len(), 2);
    assert_eq!(
        view.calls[0].caller.as_deref(),
        Some("bank.Transfers.create")
    );
    assert_eq!(view.calls[0].callee, "bank.Risk.check");
    assert!(view.modules[0].operations[0].signature.is_none());
    let before = fs::read_to_string(&file).unwrap();
    cli(
        root,
        "apply",
        json!([{"kind":"add_module","name":"Other"},{"kind":"add_operation","module":"Risk","name":"check"}]),
        false,
    );
    assert_eq!(fs::read_to_string(file).unwrap(), before);
}

#[test]
fn signed_operations_preserve_markdown_imports_and_annotations() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let file = root.join("api.md");
    fs::write(root.join("forma.toml"),"[[packages]]\nname='bank'\nversion='1'\nfiles=['api.md']\n[[packages]]\nname='data'\nversion='1'\nfiles=['model.form']").unwrap();
    fs::write(root.join("model.form"), "entity Order {}").unwrap();
    fs::write(&file,"# API\r\n~~~forma\r\nmodule Sales {\r\n    operation get { input { @json \"orderId\" id: long } output {} } // keep\r\n}\r\n~~~\r\n").unwrap();
    cli(
        root,
        "apply",
        json!([
            {"kind":"add_operation","module":"Sales","name":"create","signature":{"input":[],"output":[]}},
            {"kind":"set_signature","target":"Sales.get","signature":{"input":[{"name":"key","field_type":{"kind":"string"}}],"output":[{"name":"order","field_type":{"kind":"named","name":"Order"}}]}}
        ]),
        true,
    );
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.starts_with("# API\r\n~~~forma\r\n"));
    assert!(text.contains("@json \"orderId\" key: string"));
    assert!(text.contains("// keep\r\n"));
    assert!(text.contains("import data { Order }"));
    assert!(!text.replace("\r\n", "").contains('\n'));
    let view = Workspace::open(&root.join("forma.toml"))
        .unwrap()
        .architecture();
    let ops = &view.modules[0].operations;
    assert_eq!(
        ops[0].signature.as_ref().unwrap().output[0].ty,
        "data.Order"
    );
    assert!(ops[1].signature.as_ref().unwrap().input.is_empty());
}
