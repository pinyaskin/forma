use forma::workspace::{ApplyOptions, Batch, Workspace};
use serde_json::{Value, json};
use std::fs;

fn save(file: &str, spec: Value) -> Batch {
    serde_json::from_value(
        json!({"version":1,"commands":[{"kind":"save_algorithm","file":file,"algorithm":spec}]}),
    )
    .unwrap()
}
fn apply(ws: &mut Workspace, file: &str, spec: Value) {
    let plan = ws.plan(&save(file, spec)).unwrap();
    ws.apply(plan, ApplyOptions::default()).unwrap();
}

#[test]
fn linked_scenario_context_and_scope() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    let manifest = dir.join("forma.toml");
    fs::write(&manifest,"[[packages]]\nname='bank'\nversion='1'\nfiles=['modules.form']\n[[packages]]\nname='stories'\nversion='1'\nfiles=['story.md']").unwrap();
    fs::write(
        dir.join("modules.form"),
        include_str!("../examples/logical/modules.form"),
    )
    .unwrap();
    let story = dir.join("story.md");
    fs::write(&story, "# Story\r\n").unwrap();
    let mut ws = Workspace::open(&manifest).unwrap();
    let file = ws
        .files()
        .keys()
        .find(|p| p.ends_with("story.md"))
        .unwrap()
        .clone();
    let call = |operation: &str, result: &str| json!({"kind":"call","operation":operation,"result":result,"args":[{"kind":"reference","value":"order"}]});
    let spec = json!({"scenario":"own_transfer","operation":"bank.Transfers.create","steps":[
 call("bank.Antifraud.check","verdict"),
 {"kind":"match","reference":"verdict.decision","arms":[{"variant":"approved","steps":[call("bank.Ledger.transfer","posting")]},{"variant":"rejected","steps":[]}]}]});
    let context = |path: Vec<usize>, index: usize| {
        ws.algorithm_context(serde_json::from_value(json!({"file":file,"algorithm":spec,"path":path,"index":index,"expected":"bank.Order","expression":{"kind":"reference","value":"verdict.decision"}})).unwrap()).unwrap()
    };
    let point = context(vec![1, 0], 1);
    assert_eq!(point["references"]["posting.result"], "bank.Posting");
    assert_eq!(point["expression_type"], "bank.Decision");
    assert_eq!(
        point["variants"]["bank.Decision"],
        json!(["approved", "rejected"])
    );
    assert_eq!(point["compatible"], json!(["order"]));
    assert!(context(vec![1, 1], 0)["references"]["posting.result"].is_null());
    apply(&mut ws, &file, spec);
    let before = fs::read_to_string(&story).unwrap();
    assert!(before.contains("import bank { Ledger }"));
    assert!(before.contains("approved => {\r\n            let posting = Ledger.transfer(:order)"));
    let reopened = Workspace::open(&manifest).unwrap();
    let mut spec = serde_json::to_value(&reopened.algorithms()[0].algorithm).unwrap();
    assert!(
        reopened
            .plan(&save(&file, spec.clone()))
            .unwrap()
            .diff
            .is_empty()
    );
    spec["steps"].as_array_mut().unwrap().swap(0, 1);
    assert!(reopened.plan(&save(&file, spec)).is_err());
    assert_eq!(fs::read_to_string(&story).unwrap(), before);
}

#[test]
fn existing_implement_keeps_nested_unsupported_code_and_notes() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("notes.form");
    let source = "module M { operation get { input { id: long? } output {} } }\nimplement M.get {\n    when present(:id) {\n        let first = [1, 2] // keep\n        return {}\n    }\n    let x = 1 // untouched\n}\n";
    fs::write(&file, source).unwrap();
    let mut ws = Workspace::open(&file).unwrap();
    let path = ws.files().keys().next().unwrap().clone();
    let mut spec = serde_json::to_value(&ws.algorithms()[0].algorithm).unwrap();
    spec["steps"]
        .as_array_mut()
        .unwrap()
        .push(json!({"kind":"return","fields":[]}));
    apply(&mut ws, &path, spec);
    assert_eq!(
        fs::read_to_string(file).unwrap(),
        source.replace("// untouched\n", "// untouched\n    return {}\n")
    );
}

#[test]
fn booking_branch_and_opaque_step_round_trip() {
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("trace.form");
    let original = include_str!("../examples/trace.form").replace("\r\n", "\n");
    fs::write(
        &file,
        original
            .split_once("implement Booking.save")
            .unwrap()
            .0
            .trim_end()
            .to_owned()
            + "\n",
    )
    .unwrap();
    let mut ws = Workspace::open(&file).unwrap();
    let path = ws.files().keys().next().unwrap().clone();
    let call = |operation: &str, result: &str| json!({"kind":"call","operation":operation,"result":result,"args":[]});
    apply(
        &mut ws,
        &path,
        json!({"operation":"Booking.save","steps":[{"kind":"when","condition":{"kind":"present","value":"id"},"body":[call("Db.replace","changed"),{"kind":"return","fields":[]}]},call("Db.insert","created")]}),
    );
    assert_eq!(fs::read_to_string(&file).unwrap().trim(), original.trim());
    let views = ws.algorithms();
    let mut create = serde_json::to_value(&views[0].algorithm).unwrap();
    assert_eq!(create["steps"][0]["kind"], "original");
    create["steps"]
        .as_array_mut()
        .unwrap()
        .push(json!({"kind":"return","fields":[]}));
    apply(&mut ws, &path, create);
    assert!(
        fs::read_to_string(&file)
            .unwrap()
            .contains("let slot = Slot {}\n    let result = Booking.write(:slot)\n    return {}")
    );
    let mut wrong = serde_json::to_value(&ws.algorithms()[0].algorithm).unwrap();
    wrong["steps"].as_array_mut().unwrap().remove(0);
    assert!(ws.plan(&save(&path, wrong)).is_err());
}
