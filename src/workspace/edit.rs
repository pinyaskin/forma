use super::*;
use Command::*;

fn entity<'a>(d: &'a Document, name: &str) -> Result<(&'a Token, &'a [Field])> {
    let mut found = d.nodes().filter_map(|n| match &n.kind {
        Entity(fields) if n.name.s() == name || n.name.s().rsplit('.').next() == Some(name) => {
            Some((&n.name, fields.as_slice()))
        }
        _ => None,
    });
    let first = found
        .next()
        .ok_or_else(|| invalid(format!("Сущность «{name}» не найдена")))?;
    if found.next().is_some() {
        return Err(invalid(format!(
            "Укажите полное имя сущности «{name}» с пакетом"
        )));
    }
    Ok(first)
}
fn field<'a>(d: &'a Document, target: &str) -> Result<&'a Field> {
    let (owner, name) = target
        .rsplit_once('.')
        .ok_or_else(|| invalid("Укажите Сущность.поле"))?;
    entity(d, owner)?
        .1
        .iter()
        .find(|f| f.name.s() == name)
        .ok_or_else(|| invalid(format!("Поле «{target}» не найдено")))
}
impl Workspace {
    pub fn query(&self, q: Query) -> Result<Vec<Entry>> {
        let d = &self.project.document;
        if let Query::Impact { target } = q {
            let token = match entity(d, &target) {
                Ok((t, _)) => t,
                Err(_) => &field(d, &target)?.name,
            };
            let mut result = vec![];
            for t in d.index.affected(&Set::from([token.clone()])) {
                result.push(Entry {
                    name: d
                        .index
                        .symbols
                        .get(&t)
                        .cloned()
                        .unwrap_or_else(|| t.text.clone()),
                    location: t.pos,
                    kind: "consumer".into(),
                    fields: Map::new(),
                });
            }
            return Ok(result);
        }
        let show = if let Query::Show { target } = &q {
            Some(entity(d, target)?.0)
        } else {
            None
        };
        let mut results = vec![];
        for n in d.nodes() {
            if show.is_some_and(|t| t != &n.name) {
                continue;
            }
            let mut fields = Map::new();
            let kind = match &n.kind {
                Entity(fs) => {
                    for f in fs {
                        fields.insert(f.name.text.clone(), field_type_name(f, true));
                    }
                    "entity"
                }
                Alias(..) if matches!(q, Query::Types) => "type",
                Enum(..) if matches!(q, Query::Types) => "enum",
                _ => continue,
            };
            results.push(Entry {
                name: n.name.text.clone(),
                location: n.name.pos.clone(),
                kind: kind.into(),
                fields,
            });
        }
        Ok(results)
    }
}

pub(super) fn offset(text: &str, pos: &Pos) -> usize {
    let start = if pos.line == 1 {
        0
    } else {
        parser::NEWLINE
            .find_iter(text)
            .nth(pos.line - 2)
            .unwrap()
            .end()
    };
    start
        + text[start..]
            .chars()
            .take(pos.column - 1)
            .map(char::len_utf8)
            .sum::<usize>()
}
pub(super) fn newline(text: &str) -> &'static str {
    if text.contains("\r\n") {
        "\r\n"
    } else if text.contains('\r') {
        "\r"
    } else {
        "\n"
    }
}
pub(super) fn append(text: &mut String, file: &str, code: &str) {
    let nl = newline(text);
    if !text.is_empty() {
        if !text.ends_with(['\r', '\n']) {
            text.push_str(nl)
        }
        text.push_str(nl);
    }
    if file.ends_with(".md") {
        text.push_str(&format!("```forma{nl}{code}{nl}```{nl}"))
    } else {
        text.push_str(code);
        text.push_str(nl)
    }
}

pub(super) fn destination<'a>(
    p: &'a Project,
    package: Option<&str>,
    file: Option<&str>,
) -> Result<&'a str> {
    let dir = Path::new(&p.document.file).parent().unwrap();
    let mut choices = p.files.iter().filter(|(path, pkg)| {
        package.is_none_or(|v| v == pkg.as_str())
            && file.is_none_or(|v| {
                dir.join(v)
                    .canonicalize()
                    .ok()
                    .is_some_and(|f| Path::new(path).canonicalize().ok() == Some(f))
            })
    });
    let (path, _) = choices
        .next()
        .ok_or_else(|| invalid("Файл или пакет отсутствует в проекте"))?;
    if choices.next().is_some() {
        return Err(invalid("Укажите --file из манифеста проекта"));
    }
    Ok(path)
}

pub(super) fn imports(
    p: &Project,
    file: &str,
    text: &mut String,
    types: Vec<&TypeSpec>,
) -> Result<()> {
    if p.versions.is_empty() {
        return Ok(());
    }
    let local = &p.files[file];
    let mut added = Set::new();
    for mut ty in types {
        while let TypeSpec::Optional { item } | TypeSpec::List { item } = ty {
            ty = item
        }
        if let TypeSpec::Named { name } = ty {
            let choices: Vec<_> = p
                .document
                .nodes()
                .filter(|n| {
                    matches!(n.kind, Entity(..) | Alias(..) | Enum(..))
                        && n.name.s().rsplit('.').next() == Some(name)
                })
                .collect();
            if let [n] = choices.as_slice() {
                let pkg = &p.files[&n.name.pos.file];
                if pkg != local
                    && !p
                        .document
                        .index
                        .imports
                        .keys()
                        .any(|t| t.pos.file == file && t.s() == name)
                    && added.insert(name)
                {
                    append(text, file, &format!("import {pkg} {{ {name} }}"));
                }
            }
        }
    }
    Ok(())
}

pub(super) fn execute(p: &Project, sources: &mut Sources, cmd: &Command) -> Result<()> {
    let d = &p.document;
    let token = match cmd {
        SaveDeployment { file, item } => return infrastructure::save(p, sources, file, item),
        SaveAlgorithm { file, algorithm } => return algorithm::save(p, sources, file, algorithm),
        AddModule {
            name,
            package,
            file,
        } => {
            let path = destination(p, package.as_deref(), file.as_deref())?;
            let text = sources.get_mut(path).unwrap();
            append(
                text,
                path,
                &format!("module {} {{{}}}", identifier(name)?, newline(text)),
            );
            if !parser::parse(path, text)
                .nodes()
                .any(|n| n.name.s() == name && matches!(n.kind, Module(_)))
            {
                return Err(invalid(
                    "Новый модуль не распознан. Проверьте разметку Markdown",
                ));
            }
            return Ok(());
        }
        RenameModule { target, .. } => architecture::module(d, target)?.0,
        AddOperation {
            module,
            name,
            signature,
        } => return architecture::operation(p, sources, module, name, signature.as_ref(), false),
        SetSignature { target, signature } => {
            let (module, name) = target
                .rsplit_once('.')
                .ok_or_else(|| invalid("Укажите Модуль.операция"))?;
            return architecture::operation(p, sources, module, name, Some(signature), true);
        }
        AddEntity {
            name,
            fields,
            package,
            file,
        } => {
            let path = destination(p, package.as_deref(), file.as_deref())?;
            let text = sources.get_mut(path).unwrap();
            let nl = newline(text);
            let mut code = format!("entity {} {{", identifier(name)?);
            for f in fields {
                code.push_str(&format!(
                    "{nl}    {}: {}",
                    identifier(&f.name)?,
                    f.field_type.source()?
                ));
            }
            code.push_str(nl);
            code.push('}');
            imports(
                p,
                path,
                text,
                fields.iter().map(|f| &f.field_type).collect(),
            )?;
            append(text, path, &code);
            if path.ends_with(".md")
                && !parser::parse(path, text)
                    .nodes()
                    .any(|n| n.name.s() == name && matches!(n.kind, Entity(_)))
            {
                return Err(invalid(
                    "Новый блок Forma не распознан. Проверьте разметку Markdown",
                ));
            }
            return Ok(());
        }
        AddField { entity: target, .. } | RemoveEntity { target } | RenameEntity { target, .. } => {
            entity(d, target)?.0
        }
        SetField { target, .. } | RemoveField { target } | RenameField { target, .. } => {
            &field(d, target)?.name
        }
    };
    if let RenameEntity { new_name, .. }
    | RenameField { new_name, .. }
    | RenameModule { new_name, .. } = cmd
    {
        identifier(new_name)?;
        let old = token.s().rsplit('.').next().unwrap();
        let mut positions = Set::from([&token.pos]);
        positions.extend(
            d.index
                .uses
                .iter()
                .chain(&d.index.imports)
                .filter(|(_, t)| *t == token)
                .map(|(at, _)| &at.pos),
        );
        for pos in positions.into_iter().rev() {
            let text = sources.get_mut(&pos.file).unwrap();
            let start = offset(text, pos);
            if !text[start..].starts_with(old) {
                return Err(invalid(format!(
                    "Не удалось определить границы ссылки {pos}"
                )));
            }
            text.replace_range(start..start + old.len(), new_name);
        }
        return Ok(());
    }
    let file = &token.pos.file;
    let text = sources.get_mut(file).unwrap();
    let mut ranges = parser::Ranges::new();
    parser::parse_with_ranges(file, text, Some(&mut ranges));
    let (first, last) = ranges
        .get(&token.pos)
        .ok_or_else(|| invalid("Декларация не найдена"))?;
    let start = offset(text, &first.pos);
    let last_start = offset(text, &last.pos);
    let end = last_start + last.s().len();
    let nl = newline(text);
    match cmd {
        AddField {
            name, field_type, ..
        } => {
            let line = text[..last_start].rfind(['\n', '\r']).map_or(0, |i| i + 1);
            let prefix = &text[line..last_start];
            let decl = format!("{}: {}", identifier(name)?, field_type.source()?);
            if prefix.trim().is_empty() {
                text.insert_str(line, &format!("{prefix}    {decl}{nl}"));
            } else {
                let at = text[..last_start].trim_end_matches([' ', '\t']).len();
                text.replace_range(at..last_start, &format!("{nl}    {decl}{nl}"));
            }
            imports(p, file, text, vec![field_type])?;
        }
        SetField { field_type, .. } => {
            let name_end = offset(text, &token.pos) + token.s().len();
            let colon = name_end + text[name_end..end].find(':').unwrap() + 1;
            let at = end - text[colon..end].trim_start().len();
            text.replace_range(at..end, &field_type.source()?);
            imports(p, file, text, vec![field_type])?;
        }
        RemoveField { .. } | RemoveEntity { .. } => {
            let line = text[..start].rfind(['\n', '\r']).map_or(0, |i| i + 1);
            let next = parser::NEWLINE
                .find(&text[end..])
                .map_or(text.len(), |m| end + m.end());
            if text[line..start].trim().is_empty() && text[end..next].trim().is_empty() {
                text.replace_range(line..next, "");
            } else {
                text.replace_range(start..end, "")
            }
        }
        _ => unreachable!(),
    }
    Ok(())
}
