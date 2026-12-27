//! Stable Studio projections and source edits for module declarations.
use super::edit::{imports, newline, offset};
use super::*;

#[derive(Serialize)]
pub struct Architecture {
    pub modules: Vec<ModuleView>,
    pub calls: Vec<CallView>,
}
#[derive(Serialize)]
pub struct ModuleView {
    pub name: String,
    pub location: Pos,
    pub operations: Vec<OperationView>,
}
#[derive(Serialize)]
pub struct OperationView {
    pub name: String,
    pub location: Pos,
    pub signature: Option<SignatureView>,
}
#[derive(Serialize)]
pub struct SignatureView {
    pub input: Vec<ParameterView>,
    pub output: Vec<ParameterView>,
}
#[derive(Serialize)]
pub struct ParameterView {
    pub name: String,
    pub ty: String,
}
#[derive(Serialize)]
pub struct CallView {
    pub caller: Option<String>,
    pub callee: String,
    pub context: String,
    pub location: Pos,
}

fn parameters(fields: &[Field]) -> Vec<ParameterView> {
    fields
        .iter()
        .map(|f| ParameterView {
            name: f.name.text.clone(),
            ty: field_type_name(f, true),
        })
        .collect()
}

impl Workspace {
    pub fn architecture(&self) -> Architecture {
        let d = self.document();
        let mut view = Architecture {
            modules: vec![],
            calls: vec![],
        };
        if !d.valid() {
            return view;
        }
        for n in d.nodes() {
            if let Module(ops) = &n.kind {
                view.modules.push(ModuleView {
                    name: n.name.text.clone(),
                    location: n.name.pos.clone(),
                    operations: ops
                        .iter()
                        .map(|op| OperationView {
                            name: op.name.text.clone(),
                            location: op.name.pos.clone(),
                            signature: op.signature.as_ref().map(|s| SignatureView {
                                input: parameters(&s.input),
                                output: parameters(&s.output),
                            }),
                        })
                        .collect(),
                })
            }
        }
        for call in &d.index.calls {
            view.calls.push(CallView {
                caller: d
                    .index
                    .operation_modules
                    .get(&call.caller)
                    .map(|m| format!("{m}.{}", call.caller)),
                callee: d.index.symbols[&call.callee].clone(),
                context: call.scenario.text.clone(),
                location: call.at.pos.clone(),
            });
        }
        view
    }
}

pub(super) fn module<'a>(d: &'a Document, name: &str) -> Result<(&'a Token, &'a [Operation])> {
    let mut choices = d.nodes().filter_map(|n| match &n.kind {
        Module(ops) if n.name.s() == name || n.name.s().rsplit('.').next() == Some(name) => {
            Some((&n.name, ops.as_slice()))
        }
        _ => None,
    });
    let found = choices
        .next()
        .ok_or_else(|| invalid(format!("Модуль «{name}» не найден")))?;
    if choices.next().is_some() {
        return Err(invalid("Укажите полное имя модуля с пакетом"));
    }
    Ok(found)
}

fn declaration(f: &FieldSpec) -> Result<String> {
    Ok(format!(
        "{}: {}",
        identifier(&f.name)?,
        f.field_type.source()?
    ))
}
fn group(fields: &[FieldSpec], nl: &str) -> Result<String> {
    if fields.is_empty() {
        return Ok("{}".into());
    }
    let mut body = String::from("{");
    for f in fields {
        body.push_str(&format!("{nl}            {}", declaration(f)?))
    }
    Ok(format!("{body}{nl}        }}"))
}
fn signature(s: &SignatureSpec, nl: &str) -> Result<String> {
    Ok(format!(
        " {{{nl}        input {}{nl}        output {}{nl}    }}",
        group(&s.input, nl)?,
        group(&s.output, nl)?
    ))
}

// Insert before the closing brace, keeping trailing comments on the preceding line.
fn insert(text: &mut String, end: usize, body: &str, indent: &str) {
    let nl = newline(text);
    let line = text[..end].rfind(['\n', '\r']).map_or(0, |i| i + 1);
    if text[line..end].trim().is_empty() {
        text.insert_str(line, &format!("{body}{nl}"));
    } else {
        let at = text[..end].trim_end_matches([' ', '\t']).len();
        text.replace_range(at..end, &format!("{nl}{body}{nl}{indent}"));
    }
}

// Edit in reverse source order so recorded offsets remain valid. Preserve annotations
// on retained fields and leave surrounding comments and Markdown untouched.
fn update_group(
    text: &mut String,
    ranges: &parser::Ranges,
    end: &Token,
    old: &[Field],
    new: &[FieldSpec],
) -> Result<()> {
    let nl = newline(text);
    let mut rows = Vec::new();
    for (i, f) in new.iter().enumerate() {
        let original = old.iter().find(|v| v.name.s() == f.name).or_else(|| {
            old.get(i)
                .filter(|v| !new.iter().any(|n| n.name == v.name.s()))
        });
        if let Some(v) = original
            && v.name.s() == f.name
            && f.field_type.source()? == field_type_name(v, false)
        {
            let (first, last) = &ranges[&v.name.pos];
            rows.push(
                text[offset(text, &first.pos)..offset(text, &last.pos) + last.s().len()].to_owned(),
            );
            continue;
        }
        let prefix = original.map_or("", |v| {
            let first = &ranges[&v.name.pos].0;
            &text[offset(text, &first.pos)..offset(text, &v.name.pos)]
        });
        rows.push(format!("{prefix}{}", declaration(f)?));
    }
    if rows.len() > old.len() {
        let extra = rows[old.len()..]
            .iter()
            .map(|s| format!("            {s}"))
            .collect::<Vec<_>>()
            .join(nl);
        insert(text, offset(text, &end.pos), &extra, "        ");
    }
    for (i, f) in old.iter().enumerate().rev() {
        let (first, last) = &ranges[&f.name.pos];
        let from = offset(text, &first.pos);
        let to = offset(text, &last.pos) + last.s().len();
        let replacement = rows.get(i).map_or("", String::as_str);
        text.replace_range(from..to, replacement);
    }
    Ok(())
}

pub(super) fn operation(
    p: &Project,
    sources: &mut Sources,
    owner: &str,
    name: &str,
    sig: Option<&SignatureSpec>,
    update: bool,
) -> Result<()> {
    let (module, ops) = module(&p.document, owner)?;
    let file = &module.pos.file;
    let text = sources.get_mut(file).unwrap();
    let mut ranges = parser::Ranges::new();
    parser::parse_with_ranges(file, text, Some(&mut ranges));
    let nl = newline(text);
    let existing = ops.iter().find(|op| op.name.s() == name);
    if update {
        let op = existing.ok_or_else(|| invalid(format!("Операция {owner}.{name} не найдена")))?;
        let spec = sig.ok_or_else(|| invalid("Укажите сигнатуру"))?;
        if let Some(current) = &op.signature {
            let last = &ranges[&op.name.pos].1;
            let groups: Vec<_> = ranges
                .range(op.name.pos.clone()..last.pos.clone())
                .filter(|(_, (first, last))| {
                    matches!(first.s(), "input" | "output") && last.s() == "}"
                })
                .map(|(_, (_, end))| end)
                .collect();
            let [input, output] = groups.as_slice() else {
                return Err(invalid("Не найдены границы сигнатуры"));
            };
            update_group(text, &ranges, output, &current.output, &spec.output)?;
            update_group(text, &ranges, input, &current.input, &spec.input)?;
        } else {
            text.insert_str(
                offset(text, &op.name.pos) + name.len(),
                &signature(spec, nl)?,
            );
        }
    } else {
        if existing.is_some() {
            return Err(invalid(format!("Операция {owner}.{name} уже существует")));
        }
        let body = sig
            .map(|s| signature(s, nl))
            .transpose()?
            .unwrap_or_default();
        let end = offset(text, &ranges[&module.pos].1.pos);
        insert(
            text,
            end,
            &format!("    operation {}{body}", identifier(name)?),
            "",
        );
    }
    if let Some(sig) = sig {
        imports(
            p,
            file,
            text,
            sig.input
                .iter()
                .chain(&sig.output)
                .map(|f| &f.field_type)
                .collect(),
        )?;
    }
    Ok(())
}
