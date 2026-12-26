use forma::{Document, compile, diff};
use std::{
    env, fs,
    io::{self, Write},
    path::Path,
    process::ExitCode,
};
const USAGE: &str =
    "forma check файл [--json] [--strict] | render файл [-o путь] | refs файл имя | diff файл файл";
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
    let &[cmd, file, ref opts @ ..] = args else {
        return Err(USAGE.into());
    };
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
        "diff" => opts.len() == 1,
        _ => false,
    };
    if !valid {
        return Err(USAGE.into());
    }
    if (cmd == "render" && file.ends_with(".toml"))
        || (cmd == "diff" && (file.ends_with(".toml") || opts[0].ends_with(".toml")))
    {
        return Err("Для проектов пока доступны check и refs".into());
    }
    let doc = read(file)?;
    let other = if cmd == "diff" {
        Some(read(opts[0])?)
    } else {
        None
    };
    let mut diagnostics: Vec<_> = doc
        .diagnostics
        .iter()
        .chain(other.iter().flat_map(|d| &d.diagnostics))
        .collect();
    diagnostics.sort_by_key(|d| &d.pos.file);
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
        "render" if opts.is_empty() => write!(out, "{}", doc.render()?)?,
        "render" => save(file, opts[1], &doc.render()?)?,
        "refs" => {
            if file.ends_with(".toml") {
                for (label, entries) in [
                    ("Импорт", &doc.index.imports),
                    ("Использование", &doc.index.uses),
                ] {
                    for (at, target) in entries {
                        if doc.index.symbols.get(target).is_some_and(|s| s == opts[0]) {
                            writeln!(out, "{label}  {}", at.pos)?;
                        }
                    }
                }
            } else {
                for p in doc.index.refs(opts[0]) {
                    writeln!(out, "{p}")?
                }
            }
        }
        "diff" => {
            for line in diff(&doc, &other.unwrap())? {
                writeln!(out, "{line}")?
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
            eprintln!("{e}");
            2.into()
        }
    }
}
