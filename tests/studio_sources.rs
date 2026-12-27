use forma::workspace::{ApplyOptions, Batch, Level, Workspace};
use serde_json::{Value, json};
use std::fs;

#[test]
fn draft_repairs_errors_without_changing_disk_and_rechecks_every_file() {
    let dir = tempfile::tempdir().unwrap();
    Workspace::init(dir.path(), "orders").unwrap();
    let manifest = dir.path().join("forma.toml");
    let path = dir.path().join("model.form");
    fs::write(&path, "module Broken {").unwrap();
    let mut ws = Workspace::inspect(&manifest).unwrap();
    let file = ws.files().keys().next().unwrap().clone();
    assert!(!ws.document().valid());
    let edits = || [(file.clone(), "module Orders {}".into())].into();
    assert!(ws.draft(edits()).unwrap().document().valid());
    assert!(
        ws.draft([("unknown.form".into(), "".into())].into())
            .is_err()
    );
    let plan = ws.plan_sources(edits(), Level::Deployment).unwrap();
    assert!(plan.breaking());
    assert!(plan.diagnostics().iter().any(|d| d.code == "W403"));
    assert!(
        ws.apply(
            plan,
            ApplyOptions {
                strict: true,
                allow_breaking: true
            }
        )
        .is_err()
    );
    let plan = ws.plan_sources(edits(), Level::Logical).unwrap();
    let original = fs::read_to_string(&manifest).unwrap();
    fs::write(&manifest, format!("{original}\n")).unwrap();
    assert!(
        ws.apply(
            plan,
            ApplyOptions {
                strict: false,
                allow_breaking: true
            }
        )
        .is_err()
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), "module Broken {");
    fs::write(&manifest, original).unwrap();
    let plan = ws.plan_sources(edits(), Level::Logical).unwrap();
    ws.apply(
        plan,
        ApplyOptions {
            strict: false,
            allow_breaking: true,
        },
    )
    .unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "module Orders {}");
}

#[test]
fn linked_deployment_in_markdown_round_trips_kafka_and_protects_comments() {
    let dir = tempfile::tempdir().unwrap();
    let manifest = dir.path().join("forma.toml");
    fs::write(&manifest,"[[packages]]\nname='bank'\nversion='1'\nfiles=['modules.form']\n[[packages]]\nname='ops'\nversion='1'\nfiles=['infra.md']").unwrap();
    fs::write(dir.path().join("modules.form"),"entity Order { id: string }\nmodule Fraud { operation check { input { order: Order } output {} } }").unwrap();
    let page = dir.path().join("infra.md");
    fs::write(
        &page,
        "# Infra\r\n\r\n~~~forma\r\nresource bus: kafka {}\r\n~~~\r\n",
    )
    .unwrap();
    let mut ws = Workspace::open(&manifest).unwrap();
    let file = ws
        .files()
        .keys()
        .find(|k| k.ends_with(".md"))
        .unwrap()
        .clone();
    let batch = |item: Value| -> Batch {
        serde_json::from_value(
            json!({"version":1,"commands":[{"kind":"save_deployment","file":file,"item":item}]}),
        )
        .unwrap()
    };
    let service =
        json!({"kind":"service","name":"ops.risk","owner":"team","modules":["bank.Fraud"]});
    let kafka = json!({"kind":"contract","operation":"bank.Fraud.check","idempotent":null,"protocol":{"kind":"kafka","bus":"ops.bus","request":"fraud.requested","key":"order.id","response":"fraud.completed","response_key":"request-id","correlation":"order.id","header":"request-id","delivery":"at_least_once"}});
    for item in [&service, &kafka] {
        let plan = ws.plan(&batch(item.clone())).unwrap();
        ws.apply(
            plan,
            ApplyOptions {
                allow_breaking: true,
                strict: false,
            },
        )
        .unwrap();
    }
    let text = fs::read_to_string(&page).unwrap();
    assert_eq!(text.matches("import bank { Fraud }").count(), 1);
    assert!(text.contains("service risk {\r\n"));
    let projection = serde_json::to_value(ws.deployment()).unwrap();
    for item in [service.clone(), kafka] {
        assert!(
            projection
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v["item"] == item)
        );
        assert!(ws.plan(&batch(item)).unwrap().diff.is_empty());
    }
    fs::write(&page, text.replace("owner team", "owner team // preserve")).unwrap();
    let ws = Workspace::open(&manifest).unwrap();
    assert!(ws.plan(&batch(service)).is_err());
}
