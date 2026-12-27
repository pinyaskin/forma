use super::*;
use clap::{Parser, Subcommand};
use forma::workspace::{ApplyOptions, Batch, Command, FieldSpec, Query, TypeSpec, Workspace};
use std::path::PathBuf;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Parser)]
#[command(name="forma",about="Редактирование схем Forma",after_help=super::USAGE)]
struct Cli {
    #[command(subcommand)]
    action: Action,
    /// Манифест или отдельный исходный файл
    #[arg(long, global = true)]
    project: Option<PathBuf>,
    /// Вывести результат в JSON
    #[arg(long, global = true)]
    json: bool,
    /// Показать изменения без записи
    #[arg(long, global = true)]
    dry_run: bool,
    /// Разрешить несовместимые изменения контрактов
    #[arg(long, global = true)]
    allow_breaking: bool,
    /// Считать предупреждения ошибками
    #[arg(long, global = true)]
    strict: bool,
    /// Запросить параметры и подтверждение
    #[arg(short, long, global = true, conflicts_with = "json")]
    interactive: bool,
}
#[derive(Subcommand)]
enum Action {
    /// Открыть локальный визуальный редактор
    Studio {
        /// Манифест или отдельный исходный файл
        path: Option<PathBuf>,
        /// Только напечатать ссылку
        #[arg(long)]
        no_open: bool,
    },
    /// Выбрать действие, сущность и поля в интерактивном меню
    Edit,
    /// Создать forma.toml и model.form
    Init {
        #[arg(default_value = ".")]
        dir: PathBuf,
        #[arg(long)]
        package: Option<String>,
    },
    /// Сущности проекта
    #[command(subcommand)]
    Entity(Entities),
    /// Поля сущности (Order.id)
    #[command(subcommand)]
    Field(Fields),
    /// Показать сущности проекта
    List,
    /// Показать поля сущности
    Show { target: String },
    /// Зависимые декларации
    Impact { target: String },
    /// Проверить JSON без записи
    Plan { path: PathBuf },
    /// Применить пакет JSON
    Apply { path: PathBuf },
    /// JSON Schema для commands или queries
    Schema {
        #[arg(value_parser=["commands","queries"])]
        what: String,
    },
}
#[derive(Subcommand)]
enum Entities {
    /// Без имени открывает мастер
    Add {
        name: Option<String>,
        #[arg(long)]
        package: Option<String>,
        #[arg(long)]
        file: Option<String>,
        #[arg(long = "field", value_name = "NAME:TYPE")]
        fields: Vec<String>,
    },
    Rename {
        target: String,
        new_name: String,
    },
    Remove {
        target: String,
    },
    List,
    Show {
        target: String,
    },
}
#[derive(Subcommand)]
enum Fields {
    Add {
        target: Option<String>,
        #[arg(long = "type")]
        ty: Option<String>,
    },
    Set {
        target: String,
        #[arg(long = "type")]
        ty: Option<String>,
    },
    Rename {
        target: String,
        new_name: String,
    },
    Remove {
        target: String,
    },
}

fn ask(prompt: &str) -> Result<String> {
    eprint!("{prompt}: ");
    io::stderr().flush()?;
    let mut line = String::new();
    if io::stdin().read_line(&mut line)? == 0 {
        return Err("Ввод завершён. Изменения отменены".into());
    }
    Ok(line.trim().to_owned())
}
fn confirm(prompt: &str) -> Result<bool> {
    loop {
        match ask(&format!("{prompt} [д/Н]"))?.to_lowercase().as_str() {
            "y" | "yes" | "д" | "да" => return Ok(true),
            "" | "n" | "no" | "н" | "нет" => return Ok(false),
            _ => eprintln!("Введите да или нет"),
        }
    }
}
fn required(prompt: &str) -> Result<String> {
    loop {
        let value = ask(prompt)?;
        if !value.is_empty() {
            return Ok(value);
        }
    }
}
fn choose(prompt: &str, items: &[String], custom: bool) -> Result<String> {
    if items.is_empty() {
        return Err("Нет доступных вариантов".into());
    }
    for (i, item) in items.iter().enumerate() {
        eprintln!("  {}. {item}", i + 1)
    }
    loop {
        let answer = required(prompt)?;
        if let Ok(i) = answer.parse::<usize>() {
            if let Some(item) = i.checked_sub(1).and_then(|i| items.get(i)) {
                return Ok(item.clone());
            }
        } else if custom || items.contains(&answer) {
            return Ok(answer);
        }
        eprintln!("Выберите номер из списка");
    }
}
fn read_type(ws: &Workspace, ty: Option<String>) -> Result<TypeSpec> {
    if let Some(t) = ty {
        return Ok(t.parse()?);
    }
    let mut items = ["string", "long", "decimal", "bool", "date", "datetime"]
        .map(String::from)
        .to_vec();
    for entry in ws.query(Query::Types)? {
        let name = entry.name.rsplit('.').next().unwrap().to_owned();
        if !items.contains(&name) {
            items.push(name)
        }
    }
    const LIST: &str = "Список значений";
    const OPTIONAL: &str = "Необязательное поле";
    let mut list = false;
    let mut optional = false;
    loop {
        let mut options = items.clone();
        if !list {
            options.push(LIST.into())
        }
        if !optional && !list {
            options.push(OPTIONAL.into())
        }
        let prompt = if list {
            "Тип элемента списка"
        } else if optional {
            "Тип необязательного поля"
        } else {
            "Тип (номер или имя)"
        };
        let value = choose(prompt, &options, true)?;
        if value == LIST {
            list = true;
            continue;
        }
        if value == OPTIONAL {
            optional = true;
            continue;
        }
        let value = if list {
            format!("list[{value}]")
        } else {
            value
        };
        let value = if optional { format!("{value}?") } else { value };
        match value.parse() {
            Ok(t) => return Ok(t),
            Err(e) => eprintln!("{e}"),
        }
    }
}
fn field_name(prompt: &str) -> Result<String> {
    let valid = regex::Regex::new("^[a-z][a-z0-9_]*$")?;
    loop {
        let value = required(prompt)?;
        if valid.is_match(&value) {
            return Ok(value);
        }
        eprintln!("Начните со строчной латинской буквы. Допустимы a–z, цифры и _");
    }
}
fn read_field(ws: &Workspace) -> Result<FieldSpec> {
    Ok(FieldSpec {
        name: field_name("Имя поля")?,
        field_type: read_type(ws, None)?,
    })
}
fn menu(ws: &Workspace) -> Result<Command> {
    let entries = ws.query(Query::List)?;
    let mut actions = vec!["Создать сущность"];
    if !entries.is_empty() {
        actions.extend([
            "Добавить поле",
            "Переименовать сущность",
            "Удалить сущность",
        ]);
        if entries.iter().any(|e| !e.fields.is_empty()) {
            actions.extend(["Изменить тип поля", "Переименовать поле", "Удалить поле"]);
        }
    }
    let options: Vec<_> = actions.iter().map(|s| s.to_string()).collect();
    let choice = choose("Действие", &options, false)?;
    let index = options.iter().position(|s| s == &choice).unwrap();
    if index == 0 {
        return command(
            Action::Entity(Entities::Add {
                name: None,
                package: None,
                file: None,
                fields: vec![],
            }),
            ws,
            true,
        );
    }
    let names: Vec<_> = entries
        .iter()
        .filter(|e| index < 4 || !e.fields.is_empty())
        .map(|e| e.name.clone())
        .collect();
    let target = choose("Сущность", &names, false)?;
    Ok(match index {
        1 => {
            let f = read_field(ws)?;
            Command::AddField {
                entity: target,
                name: f.name,
                field_type: f.field_type,
            }
        }
        2 => Command::RenameEntity {
            target,
            new_name: required("Новое имя")?,
        },
        3 => Command::RemoveEntity { target },
        _ => {
            let entry = entries.iter().find(|e| e.name == target).unwrap();
            let fields: Vec<_> = entry.fields.keys().cloned().collect();
            let name = choose("Поле", &fields, false)?;
            eprintln!("Текущий тип — {}", entry.fields[&name]);
            let target = format!("{target}.{name}");
            match index {
                4 => Command::SetField {
                    target,
                    field_type: read_type(ws, None)?,
                },
                5 => Command::RenameField {
                    target,
                    new_name: field_name("Новое имя")?,
                },
                _ => Command::RemoveField { target },
            }
        }
    })
}
fn command(action: Action, ws: &Workspace, wizard: bool) -> Result<Command> {
    Ok(match action {
        Action::Edit => return menu(ws),
        Action::Entity(Entities::Add {
            name,
            package,
            mut file,
            fields,
        }) => {
            let name = match name {
                Some(n) => n,
                None => required("Название сущности")?,
            };
            let mut specs = vec![];
            for f in fields {
                let (name, ty) = f.split_once(':').ok_or("Используйте --field имя:тип")?;
                specs.push(FieldSpec {
                    name: name.into(),
                    field_type: ty.parse()?,
                })
            }
            if wizard {
                if file.is_none() {
                    let files: Vec<_> = ws
                        .files()
                        .iter()
                        .filter(|(_, p)| package.as_ref().is_none_or(|v| v == *p))
                        .map(|(path, _)| path.clone())
                        .collect();
                    if files.len() > 1 {
                        file = Some(choose("Файл", &files, false)?)
                    }
                }
                while confirm("Добавить поле?")? {
                    specs.push(read_field(ws)?)
                }
            }
            Command::AddEntity {
                name,
                package,
                file,
                fields: specs,
            }
        }
        Action::Entity(Entities::Rename { target, new_name }) => {
            Command::RenameEntity { target, new_name }
        }
        Action::Entity(Entities::Remove { target }) => Command::RemoveEntity { target },
        Action::Field(Fields::Add { target, ty }) => {
            let (entity, name) = if let Some(t) = target {
                let (e, n) = t.rsplit_once('.').ok_or("Укажите Сущность.поле")?;
                (e.into(), n.into())
            } else {
                let items: Vec<_> = ws.query(Query::List)?.into_iter().map(|e| e.name).collect();
                (choose("Сущность", &items, false)?, field_name("Имя поля")?)
            };
            Command::AddField {
                entity,
                name,
                field_type: read_type(ws, ty)?,
            }
        }
        Action::Field(Fields::Set { target, ty }) => Command::SetField {
            target,
            field_type: read_type(ws, ty)?,
        },
        Action::Field(Fields::Rename { target, new_name }) => {
            Command::RenameField { target, new_name }
        }
        Action::Field(Fields::Remove { target }) => Command::RemoveField { target },
        _ => unreachable!(),
    })
}
pub(super) fn run(args: &[&str]) -> Result<u8> {
    let cli = Cli::parse_from(std::iter::once("forma").chain(args.iter().copied()));
    let wizard = cli.interactive
        || matches!(
            &cli.action,
            Action::Edit
                | Action::Entity(Entities::Add { name: None, .. })
                | Action::Field(
                    Fields::Add { target: None, .. }
                        | Fields::Add { ty: None, .. }
                        | Fields::Set { ty: None, .. }
                )
        );
    if wizard && cli.json {
        return Err("Для --json укажите все параметры".into());
    }
    let preview = cli.dry_run || matches!(&cli.action, Action::Plan { .. });
    match cli.action {
        Action::Studio { path, no_open } => {
            if cli.dry_run || cli.json || cli.allow_breaking || cli.interactive {
                return Err("Для studio доступны только --project, --strict и --no-open".into());
            }
            let path = match (path, cli.project) {
                (Some(_), Some(_)) => return Err("Укажите только один проект".into()),
                (Some(p), _) | (_, Some(p)) => p,
                _ => Workspace::discover(&env::current_dir()?)?,
            };
            super::server::run(path, no_open, cli.strict)?;
            return Ok(0);
        }
        Action::Init { dir, package } => {
            if cli.project.is_some() || wizard {
                return Err("Для init укажите каталог и при необходимости --package".into());
            }
            if preview {
                return Err("init не поддерживает --dry-run".into());
            }
            let default = dir
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("model")
                .to_ascii_lowercase()
                .replace('-', "_");
            Workspace::init(&dir, package.as_deref().unwrap_or(&default))?;
            if cli.json {
                println!("{}", serde_json::json!({"project":dir.join("forma.toml")}))
            } else {
                println!("Создан проект {}", dir.display())
            }
            return Ok(0);
        }
        Action::Schema { what } => {
            let schema = if what == "commands" {
                schemars::schema_for!(Batch)
            } else {
                schemars::schema_for!(Query)
            };
            println!("{}", serde_json::to_string_pretty(&schema)?);
            return Ok(0);
        }
        _ => (),
    }
    let path = match cli.project {
        Some(p) => p,
        None => Workspace::discover(&env::current_dir()?)?,
    };
    let mut ws = Workspace::open(&path)?;
    let query = match &cli.action {
        Action::List | Action::Entity(Entities::List) => Some(Query::List),
        Action::Show { target } | Action::Entity(Entities::Show { target }) => Some(Query::Show {
            target: target.clone(),
        }),
        Action::Impact { target } => Some(Query::Impact {
            target: target.clone(),
        }),
        _ => None,
    };
    if let Some(q) = query {
        let entries = ws.query(q)?;
        if cli.json {
            println!("{}", serde_json::to_string_pretty(&entries)?)
        } else {
            for e in entries {
                println!("{} {}  {}", e.kind, e.name, e.location);
                for (name, ty) in e.fields {
                    println!("    {name}: {ty}")
                }
            }
        }
        return Ok(0);
    }
    let batch = match cli.action {
        Action::Plan { path } | Action::Apply { path } => {
            serde_json::from_str(&fs::read_to_string(path)?)?
        }
        action => Batch {
            version: 1,
            commands: vec![command(action, &ws, wizard)?],
        },
    };
    let plan = ws.plan(&batch)?;
    let json = cli
        .json
        .then(|| serde_json::to_string_pretty(&plan))
        .transpose()?;
    if !cli.json {
        print!("{}", plan.diff);
        io::stdout().flush()?;
        for diag in plan.diagnostics() {
            eprintln!("{} {} {}", diag.pos, diag.code, diag.message)
        }
        if plan.breaking() {
            for line in &plan.comparison {
                eprintln!("{line}")
            }
        }
    }
    if preview {
        if let Some(json) = json {
            println!("{json}")
        }
        return Ok(u8::from(cli.strict && !plan.diagnostics().is_empty()));
    }
    if wizard && !confirm("Применить изменения?")? {
        eprintln!("Отменено");
        return Ok(0);
    }
    ws.apply(
        plan,
        ApplyOptions {
            allow_breaking: cli.allow_breaking,
            strict: cli.strict,
        },
    )?;
    if let Some(json) = json {
        println!("{json}")
    } else {
        eprintln!("Изменения применены")
    }
    Ok(0)
}
