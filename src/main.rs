use forma::{DiagramOptions, Document, Entry, GroupBy, compare, compile};
mod editor;
mod server;
use std::{
    env, fs,
    io::{self, Write},
    path::Path,
    process::ExitCode,
};
const USAGE: &str = "forma check файл [--level logical|deployment|implementation] [--json] [--strict] | render файл [--view logical|services|integrations|sequence|flowchart] [--scenario имя | --implement модуль.операция [--depth N] [--trace]] [--group-by operation|module|service|resource] [--show-operations] [--lang ru|en] [--dict файл.toml] [-o путь] | refs файл имя | diff файл файл [--fail-on-breaking]";
fn save(input: &str, output: &str, text: &str) -> io::Result<()> {
    let path = Path::new(output);
    if path.try_exists()? && same_file::is_same_file(input, path)? {
        return Err(io::Error::other("Нельзя перезаписать исходник"));
    }
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(dir)?;
    let mut tmp = tempfile::Builder::new()
        .prefix(".forma-")
        .tempfile_in(dir)?;
    tmp.write_all(text.as_bytes())?;
    tmp.persist(path)?;
    Ok(())
}
fn read(file: &str) -> io::Result<Document> {
    if file.ends_with(".toml") {
        return Ok(forma::load_project(Path::new(file))?.document);
    }
    Ok(compile(file, &fs::read_to_string(file)?))
}
fn run(args: &[&str]) -> Result<u8, Box<dyn std::error::Error>> {
    if !matches!(args.first(), Some(&("check" | "render" | "refs" | "diff"))) {
        return editor::run(args);
    }
    if let [cmd @ ("check" | "render"), rest @ ..] = args
        && rest.first().is_none_or(|s| s.starts_with('-'))
    {
        let path = forma::workspace::Workspace::discover(&env::current_dir()?)?;
        let mut full = vec![*cmd, path.to_str().ok_or("Нужен путь UTF-8")?];
        full.extend_from_slice(rest);
        return run(&full);
    }
    let normalized;
    let (args, fail_on_breaking) = match args {
        ["diff", "--fail-on-breaking", a, b] | ["diff", a, b, "--fail-on-breaking"] => {
            normalized = ["diff", *a, *b];
            (normalized.as_slice(), true)
        }
        _ => (args, false),
    };
    let &[cmd, file, ref opts @ ..] = args else {
        return Err(USAGE.into());
    };
    let mut flags = opts.to_vec();
    let selector = match cmd {
        "check" => "--level",
        "render" => "--view",
        _ => "",
    };
    let mut mode = if cmd == "render" && file.ends_with(".toml") {
        "logical"
    } else {
        ""
    };
    if !selector.is_empty()
        && let Some(i) = flags.iter().position(|s| *s == selector)
    {
        mode = flags.get(i + 1).copied().unwrap_or("");
        if !matches!(
            (cmd, mode),
            (_, "logical")
                | (
                    "render",
                    "services" | "integrations" | "sequence" | "flowchart"
                )
                | ("check", "deployment" | "implementation")
        ) {
            return Err(USAGE.into());
        }
        flags.drain(i..i + 2);
    }
    let diagram = matches!(mode, "sequence" | "flowchart");
    let entry = if diagram
        && let Some(i) = flags
            .iter()
            .position(|s| matches!(*s, "--scenario" | "--implement"))
    {
        let name = flags
            .get(i + 1)
            .copied()
            .filter(|s| !s.is_empty() && !s.starts_with('-'))
            .ok_or(USAGE)?;
        let option = flags[i];
        flags.drain(i..i + 2);
        Some(if option == "--implement" {
            Entry::Implementation(name)
        } else {
            Entry::Scenario(name)
        })
    } else {
        None
    };
    if mode == "sequence" && entry.is_none() {
        return Err(
            "Для --view sequence укажите --scenario имя или --implement модуль.операция".into(),
        );
    }
    let mut language = forma::Language::default();
    let mut dictionary_path = None;
    if mode == "sequence" {
        for flag in ["--lang", "--dict"] {
            if let Some(i) = flags.iter().position(|s| *s == flag) {
                let value = flags
                    .get(i + 1)
                    .copied()
                    .filter(|v| !v.is_empty() && !v.starts_with('-'))
                    .ok_or(USAGE)?;
                if flag == "--lang" {
                    language = value.parse()?
                } else {
                    dictionary_path = Some(value)
                }
                flags.drain(i..i + 2);
            }
        }
    }
    let mut show_operations = false;
    if mode == "flowchart"
        && let Some(i) = flags.iter().position(|s| *s == "--show-operations")
    {
        flags.remove(i);
        show_operations = true;
    }
    let mut options = DiagramOptions::default();
    if diagram && let Some(i) = flags.iter().position(|s| *s == "--group-by") {
        options.group_by = match flags.get(i + 1).copied() {
            Some("operation") => GroupBy::Operation,
            Some("module") => GroupBy::Module,
            Some("service") => GroupBy::Service,
            Some("resource") => GroupBy::Resource,
            _ => {
                return Err(
                    "Для --group-by укажите operation, module, service или resource".into(),
                );
            }
        };
        flags.drain(i..i + 2);
    }
    if matches!(entry, Some(Entry::Implementation(_)))
        && let Some(i) = flags.iter().position(|s| *s == "--trace")
    {
        options.trace = true;
        flags.remove(i);
    }
    if matches!(entry, Some(Entry::Implementation(_)))
        && let Some(i) = flags.iter().position(|s| *s == "--depth")
    {
        options.depth = Some(
            flags
                .get(i + 1)
                .and_then(|s| s.parse::<usize>().ok())
                .ok_or("Для --depth укажите целое неотрицательное число")?,
        );
        flags.drain(i..i + 2);
    }
    let opts = flags.as_slice();
    let valid = match cmd {
        "check" => matches!(
            opts,
            [] | ["--strict"] | ["--json"] | ["--strict", "--json"] | ["--json", "--strict"]
        ),
        "render" => matches!(opts, [] | ["-o", _]),
        "refs" => {
            opts.len() == 1
                && regex::Regex::new(r"^[a-zA-Z][a-zA-Z0-9_]*(\.[a-zA-Z][a-zA-Z0-9_]*)*$")?
                    .is_match(opts[0])
        }
        "diff" => opts.len() == 1 && !file.starts_with("--") && !opts[0].starts_with("--"),
        _ => false,
    };
    if !valid {
        return Err(USAGE.into());
    }
    if cmd == "diff" && file.ends_with(".toml") != opts[0].ends_with(".toml") {
        return Err("Для сравнения укажите два проекта или два документа".into());
    }
    let doc = if cmd == "render" && file.ends_with(".toml") {
        let project = forma::load_project(Path::new(file))?;
        if let ["-o", output] = opts
            && Path::new(output).try_exists()?
        {
            for src in project.files.keys() {
                if same_file::is_same_file(src, output)? {
                    return Err("Нельзя перезаписать исходник".into());
                }
            }
        }
        project.document
    } else {
        read(file)?
    };
    let other = if cmd == "diff" {
        Some(read(opts[0])?)
    } else {
        None
    };
    let extra = if mode == "implementation" && doc.valid() {
        doc.implementation_warnings()
    } else if mode == "deployment" && doc.valid() {
        doc.deployment_warnings()
    } else {
        vec![]
    };
    let mut diagnostics: Vec<_> = doc
        .diagnostics
        .iter()
        .chain(&extra)
        .chain(other.iter().flat_map(|d| &d.diagnostics))
        .collect();
    diagnostics.sort_by_key(|d| (&d.pos, d.code));
    let mut out = io::stdout().lock();
    if cmd == "check" && opts.contains(&"--json") {
        writeln!(out, "{}", serde_json::to_string(&diagnostics)?)?
    } else {
        for d in &diagnostics {
            let related: String = d.related.iter().map(|p| format!(" (см. {p})")).collect();
            eprintln!("{} {} {} {}{related}", d.pos, d.severity, d.code, d.message)
        }
    }
    if !doc.valid()
        || other.as_ref().is_some_and(|d| !d.valid())
        || cmd == "check" && opts.contains(&"--strict") && !diagnostics.is_empty()
    {
        return Ok(1);
    }
    match cmd {
        "render" => {
            let text = match mode {
                "logical" => doc.render_logical()?,
                "services" => doc.render_services()?,
                "integrations" => doc.render_integrations()?,
                "flowchart" => {
                    doc.render_flowchart_with_operations(entry, options, show_operations)?
                }
                "sequence" => {
                    let dictionary = if let Some(path) = dictionary_path {
                        let source =
                            fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
                        if let ["-o", output] = opts
                            && Path::new(output).try_exists()?
                            && same_file::is_same_file(path, output)?
                        {
                            return Err("Нельзя перезаписать словарь".into());
                        }
                        Some(
                            forma::SequenceDictionary::from_toml(&source)
                                .map_err(|e| format!("{path}: {e}"))?,
                        )
                    } else {
                        None
                    };
                    doc.render_sequence_with_options(
                        entry.ok_or(USAGE)?,
                        forma::SequenceRenderOptions {
                            diagram: options,
                            language,
                            dictionary: dictionary.as_ref(),
                        },
                    )?
                }
                _ => doc.render()?,
            };
            if opts.is_empty() {
                write!(out, "{text}")?
            } else {
                save(file, opts[1], &text)?
            }
        }
        "refs" => {
            if file.ends_with(".toml") {
                for (label, pos) in doc.index.project_refs(opts[0]) {
                    writeln!(out, "{label}  {pos}")?;
                }
            } else {
                for p in doc.index.refs(opts[0]) {
                    writeln!(out, "{p}")?
                }
            }
        }
        "diff" => {
            let comparison = compare(&doc, other.as_ref().unwrap())?;
            for line in comparison.lines {
                writeln!(out, "{line}")?
            }
            if fail_on_breaking && comparison.breaking {
                out.flush()?;
                return Ok(1);
            }
        }
        _ => (),
    }
    out.flush()?;
    Ok(0)
}
fn main() -> ExitCode {
    let args: Vec<_> = env::args().skip(1).collect();
    match run(&args.iter().map(String::as_str).collect::<Vec<_>>()) {
        Ok(code) => code.into(),
        Err(e) => {
            if args.iter().any(|s| s == "--json")
                && !matches!(
                    args.first().map(String::as_str),
                    Some("check" | "render" | "refs" | "diff")
                )
            {
                eprintln!("{}", serde_json::json!({"error":e.to_string()}));
            } else {
                eprintln!("{e}");
            }
            2.into()
        }
    }
}
