use forma::*;
use std::{
    fs,
    process::{Command, Output},
};
const INCOME: &str = include_str!("../examples/income.form.md");
const GROUPS: &str = include_str!("../examples/account-groups.form.md");
const EDIT: &str = include_str!("../examples/income-edited.form.md");
const FIX: &str = include_str!("../examples/income-fixed.form.md");
fn md(s: &str) -> Document {
    compile("пример.form.md", s)
}
fn codes(s: &str) -> Vec<&'static str> {
    md(s).diagnostics.iter().map(|d| d.code).collect()
}
fn cli(args: &[&str], exit: i32) -> Output {
    let o = Command::new(env!("CARGO_BIN_EXE_forma"))
        .args(args)
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(exit), "{o:?}");
    o
}
#[test]
fn originals() {
    assert!(codes(INCOME).is_empty());
    assert_eq!(codes(GROUPS), ["W303", "W301", "W302", "W303"]);
    let d = md(GROUPS);
    assert_eq!(d.diagnostics[2].related[0].line, 64);
    let c = &d.index.conditions;
    assert_eq!(c.values().next().unwrap()[0].to_string(), ":closed");
    assert!(c.values().last().unwrap().is_empty())
}
#[test]
fn edit_and_repair() {
    let e = md(EDIT);
    assert_eq!(codes(EDIT), ["W210"]);
    let w = &e.diagnostics[0];
    assert_eq!((w.pos.line, w.pos.column), (19, 55));
    assert_eq!(
        w.related,
        [Pos {
            file: e.file.clone(),
            line: 11,
            column: 36
        }]
    );
    assert_eq!(
        diff(&md(INCOME), &e).unwrap(),
        [
            "Изменено let eligible -309",
            "Зависимые правила incomes, income"
        ]
    );
    let f = md(FIX);
    assert!(f.diagnostics.is_empty());
    assert!(!f.render().unwrap().contains("309"));
    assert_eq!(
        diff(&e, &f).unwrap(),
        ["Изменено let incomes -309", "Зависимые правила income"]
    )
}
#[test]
fn unreachable() {
    assert_eq!(codes(&INCOME.replace("101, 230, 309", "101")), ["W211"])
}
#[test]
fn nominal_arguments() {
    let wrong = GROUPS
        .replace(
            "let accounts =",
            "let local_id = :other\n    let accounts =",
        )
        .replace(
            "client_id from principal",
            "client_id from principal\n        other: account_id",
        )
        .replace("fetch_accounts(:client_id)", "fetch_accounts(:local_id)");
    assert!(codes(&wrong).contains(&"E201"));
    assert_eq!(compile("a.form","type aa = long\ntype bb = long\ninput {\na: list[aa]\nb: list[bb]\n}\nlet c = :a except :b").diagnostics[0].code,"E201")
}
#[test]
fn unknown_names() {
    for (a, b, line, name) in [
        (":accounts.id", ":accounts.ix", 58, "ix"),
        ("fetch_accounts(", "fetch_account(", 56, "fetch_account"),
    ] {
        let s = GROUPS.replace(a, b);
        let d = md(&s);
        let p = &d.diagnostics.iter().find(|d| d.code == "E101").unwrap().pos;
        assert_eq!(p.line, line);
        assert!(s.lines().nth(line - 1).unwrap()[p.column - 1..].starts_with(name))
    }
}
#[test]
fn nested_lists() {
    let d = md(&GROUPS.replace(".flatten", ""));
    let msg = &d
        .diagnostics
        .iter()
        .find(|d| d.code == "E201")
        .unwrap()
        .message;
    assert!(msg.contains("list[list[account_id]]") && msg.contains("list[account_id]"))
}
#[test]
fn references() {
    let s = format!(
        "eligible :eligible\n\n{}",
        INCOME.replace(
            "let income =",
            "let second = :eligible // :eligible\nlet income ="
        )
    );
    let lines = |d: Document, n: &str| d.index.refs(n).iter().map(|p| p.line).collect::<Vec<_>>();
    assert_eq!(lines(md(&s), "eligible"), [21, 22]);
    assert_eq!(
        codes(&s.replace("let eligible", "let renamed"))
            .iter()
            .filter(|c| **c == "E101")
            .count(),
        2
    );
    assert_eq!(lines(md(GROUPS), "fetch_groups.client_id"), [56, 57, 64]);
    assert_eq!(lines(md(GROUPS), "update_groups.client_id"), [87])
}
#[test]
fn snapshots() {
    for (s, gold) in [
        (GROUPS, include_str!("resources/account-groups.md")),
        (INCOME, include_str!("resources/income.md")),
    ] {
        for _ in 0..2 {
            assert_eq!(md(s).render().unwrap(), gold)
        }
    }
    let prose="Пример\r\n@@@@md\r\n@@@forma\r\n!\r\n@@@\r\n@@@@\r\n> @@@forma\n> !\n> @@@\n\n- пункт\n\n  @@@forma\n  !\n  @@@\n\n".replace('@',"`");
    assert_eq!(md(&prose).render().unwrap(), prose);
    assert_eq!(
        md(&format!("{prose}~~~~forma\n~~~~~\nконец"))
            .render()
            .unwrap(),
        format!("{prose}\nконец")
    );
    assert!(
        md(&format!("{prose}{INCOME}"))
            .render()
            .unwrap()
            .starts_with(&prose)
    );
    assert_eq!(codes("~~~~forma\n~~~"), ["E001"])
}
#[test]
fn formatting() {
    let formatted = INCOME
        .replace("101, 230, 309]", "309,101,230] // заметка")
        .replace("let ", " let  ");
    assert!(diff(&md(INCOME), &md(&formatted)).unwrap().is_empty());
    assert_eq!(
        diff(&md(INCOME), &md(&format!("# Заголовок\n{INCOME}"))).unwrap(),
        ["Изменён текст Markdown"]
    )
}
#[test]
fn unconditional_write() {
    let line = GROUPS.lines().nth(63).unwrap().trim();
    let d = md(&GROUPS.replace(
        &format!("        {line}\n    }}"),
        &format!("    }}\n    {line}"),
    ));
    assert!(
        d.diagnostics
            .iter()
            .any(|d| d.code == "W301" && d.message.contains("без условия"))
    );
    assert!(d.render().unwrap().contains("\n5. Обновить"));
    assert_eq!(
        diff(&md(GROUPS), &d).unwrap(),
        ["Изменено contract fetch_groups"]
    )
}
#[test]
fn response_paths() {
    let s = md(GROUPS).render().unwrap();
    assert!(s.contains("\n5. Вернуть HTTP 200"));
    let post = s.split_once("## Обновление групп").unwrap().1;
    assert!(post.find("HTTP 400").unwrap() < post.find("2. Обновить").unwrap());
    assert!(post.contains("HTTP 204 и завершить") && !post.contains("fetch-accounts"))
}
#[test]
fn file_safety() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("пример.form.md");
    let dst = dir.path().join("result.md");
    let (a, b) = (src.to_str().unwrap(), dst.to_str().unwrap());
    let bad = "~~~forma\nlet a =\n~~~";
    fs::write(a, bad).unwrap();
    fs::write(b, "старый").unwrap();
    cli(&["render", a, "-o", b], 1);
    assert_eq!(fs::read_to_string(b).unwrap(), "старый");
    assert_eq!(fs::read_to_string(a).unwrap(), bad);
    fs::write(a, INCOME).unwrap();
    cli(&["render", a, "-o", a], 2);
    assert_eq!(fs::read_to_string(a).unwrap(), INCOME);
    cli(&["render", a, "-o", b], 0);
    assert_eq!(fs::read_to_string(b).unwrap(), md(INCOME).render().unwrap())
}
#[test]
fn generic_names() {
    let s = GROUPS
        .replace("account", "thing")
        .replace("analytics_groups", "storage")
        .replace("Название группы", "А | Б `тест`");
    assert_eq!(codes(&s), codes(GROUPS));
    let out = md(&s).render().unwrap();
    assert!(out.contains("А \\| Б \\`тест\\`") && out.contains("storage.groups"))
}
#[test]
fn json_and_strict() {
    let args = [
        "check",
        "examples/income-edited.form.md",
        "--json",
        "--strict",
    ];
    let out = cli(&args, 1);
    assert!(out.stderr.is_empty());
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json[0]["code"], "W210");
    assert_eq!(json[0]["related"][0]["line"], 11);
    cli(&args[..3], 0);
    cli(&["check", "missing.form"], 2);
    cli(&["unknown"], 2);
    cli(&["check", args[1], "--json", "--json"], 2);
}
