//! Local snapshots. Only files explicitly listed in the manifest participate.
use super::*;
use std::{fs, io, path::Path};
mod resolve;

#[derive(Debug)]
pub(crate) struct Import {
    pub package: Token,
    pub names: Vec<Token>,
}

#[derive(Debug, Default)]
pub struct Project {
    pub versions: Map<String, String>,
    pub files: Map<String, String>,
    pub document: Document,
}

fn at(d: &Document, offset: usize, text: &str) -> Token {
    let prefix = &d.source[..offset];
    Token {
        text: text.into(),
        pos: Pos {
            file: d.file.clone(),
            line: prefix.bytes().filter(|&b| b == b'\n').count() + 1,
            column: prefix.rsplit('\n').next().unwrap().chars().count() + 1,
        },
    }
}

fn manifest(d: &mut Document) -> Vec<(Token, String, Vec<Token>)> {
    let mut result = vec![];
    let tree = match toml_edit::Document::parse(d.source.clone()) {
        Ok(tree) => tree,
        Err(e) => {
            let t = at(d, e.span().map_or(0, |s| s.start), "");
            d.report("E001", &t, format!("Ошибка TOML: {}", e.message()), None);
            return result;
        }
    };
    let Some(packages) = tree
        .get("packages")
        .and_then(|p| p.as_array_of_tables())
        .filter(|p| !p.is_empty())
    else {
        d.report(
            "E001",
            &at(d, 0, ""),
            "Нужен хотя бы один [[packages]]",
            None,
        );
        return result;
    };
    let valid_name = regex::Regex::new(r"^[a-z][a-z0-9_]*(\.[a-z][a-z0-9_]*)*$").unwrap();
    let mut seen = Map::new();
    for p in packages {
        let start = p.span().map_or(0, |s| s.start);
        let entry = |key: &str| {
            let value = p.get(key)?;
            Some(at(
                d,
                value.span().map_or(start, |s| s.start),
                value.as_str()?,
            ))
        };
        let (Some(name), Some(version), Some(files)) = (
            entry("name"),
            entry("version"),
            p.get("files").and_then(|v| v.as_array()),
        ) else {
            d.report(
                "E001",
                &at(d, start, ""),
                "В пакете нужны строки name, version и массив files",
                None,
            );
            continue;
        };
        if !valid_name.is_match(name.s()) {
            d.report("E202", &name, "Некорректное имя пакета", None);
        }
        if version.s().trim().is_empty()
            || version.s().split('.').any(|s| matches!(s, "x" | "X"))
            || version
                .s()
                .contains(['*', '^', '~', '<', '>', '|', ',', ' '])
        {
            d.report("E202", &version, "Нужна точная версия пакета", None);
        }
        if let Some(old) = seen.insert(name.text.clone(), name.clone()) {
            d.report("E102", &name, format!("Повтор пакета {name}"), Some(&old));
        }
        let mut paths = vec![];
        for file in files {
            let t = at(
                d,
                file.span().map_or(start, |s| s.start),
                file.as_str().unwrap_or(""),
            );
            let path = Path::new(t.s());
            if path.has_root()
                || matches!(
                    path.components().next(),
                    Some(std::path::Component::Prefix(_))
                )
                || t.s().contains("://")
            {
                d.report(
                    "E202",
                    &t,
                    "Путь должен быть локальным и относительным к манифесту",
                    None,
                );
            } else if !(t.s().ends_with(".form") || t.s().ends_with(".md")) {
                d.report("E202", &t, "Ожидался путь к файлу .form или Markdown", None);
            }
            paths.push(t);
        }
        result.push((name, version.text, paths));
    }
    result
}

pub fn load_project(path: &Path) -> io::Result<Project> {
    load_with(path, |p| fs::read_to_string(p))
}

pub(crate) fn load_with(
    path: &Path,
    mut read: impl FnMut(&Path) -> io::Result<String>,
) -> io::Result<Project> {
    let mut project = Project::default();
    let d = &mut project.document;
    d.file = path.display().to_string();
    d.source = read(path)?;
    let packages = manifest(d);
    if !d.valid() {
        return Ok(project);
    }
    let dir = path.parent().unwrap_or(Path::new("."));
    let mut seen = Map::new();
    let mut units = Map::new();
    for (name, version, files) in packages {
        project.versions.insert(name.text.clone(), version);
        for file in files {
            let src = dir.join(file.s());
            let read_error = |e: io::Error| {
                io::Error::new(e.kind(), format!("{}: {}: {e}", file.pos, src.display()))
            };
            let canonical = src.canonicalize().map_err(read_error)?;
            if let Some(old) = seen.insert(canonical, file.clone()) {
                d.report(
                    "E102",
                    &file,
                    format!("Файл {file} уже включён в проект"),
                    Some(&old),
                );
                continue;
            }
            let filename = src
                .display()
                .to_string()
                .replace(std::path::MAIN_SEPARATOR, "/");
            project.files.insert(filename.clone(), name.text.clone());
            let mut unit = parser::parse(&filename, &read(&src).map_err(read_error)?);
            d.diagnostics.append(&mut unit.diagnostics);
            units.insert(filename, unit);
        }
    }
    if d.valid() {
        d.packages.clone_from(&project.versions);
        resolve::link(&mut project, units);
    }
    project
        .document
        .diagnostics
        .sort_by(|a, b| (&a.pos, a.code).cmp(&(&b.pos, b.code)));
    Ok(project)
}
