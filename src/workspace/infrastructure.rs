//! Deployment projections and checked source generation.
use super::*;
use edit::{append, newline, offset};

#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum DeploymentSpec {
    Service {
        name: String,
        owner: Option<String>,
        modules: Vec<String>,
    },
    Contract {
        operation: String,
        protocol: TransportSpec,
        idempotent: Option<String>,
    },
}
#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum TransportSpec {
    Http {
        verb: String,
        path: String,
        status: u16,
    },
    Grpc {
        path: String,
    },
    Kafka {
        bus: String,
        request: String,
        key: String,
        response: String,
        response_key: String,
        correlation: String,
        header: String,
        delivery: String,
    },
}
#[derive(Serialize)]
pub struct DeploymentView {
    location: Pos,
    item: DeploymentSpec,
    custom_input: bool,
}
fn reference(r: &Ref) -> String {
    r.to_string()[1..].into()
}
impl Workspace {
    pub fn deployment(&self) -> Vec<DeploymentView> {
        if !self.document().valid() {
            return vec![];
        }
        self.document()
            .nodes()
            .filter_map(|n| {
                let mut custom_input = false;
                let item = match &n.kind {
                    Service { owners, modules } => DeploymentSpec::Service {
                        name: n.name.to_string(),
                        owner: owners.first().map(ToString::to_string),
                        modules: modules.iter().map(ToString::to_string).collect(),
                    },
                    Transport(t, w) => DeploymentSpec::Contract {
                        operation: t.to_string(),
                        idempotent: w.idempotent.as_ref().map(reference),
                        protocol: match &w.protocol {
                            Protocol::Http {
                                verb,
                                path,
                                status,
                                input,
                            } => {
                                custom_input = input.is_some();
                                TransportSpec::Http {
                                    verb: verb.to_string(),
                                    path: path.decoded(),
                                    status: status.s().parse().ok()?,
                                }
                            }
                            Protocol::Grpc(path) => TransportSpec::Grpc {
                                path: path.decoded(),
                            },
                            Protocol::Kafka(k) => TransportSpec::Kafka {
                                bus: k.bus.to_string(),
                                request: k.request.decoded(),
                                key: reference(&k.key),
                                response: k.response.decoded(),
                                response_key: k.response_key.decoded(),
                                correlation: reference(&k.correlation),
                                header: k.header.decoded(),
                                delivery: k.delivery.to_string(),
                            },
                        },
                    },
                    _ => return None,
                };
                Some(DeploymentView {
                    location: n.name.pos.clone(),
                    item,
                    custom_input,
                })
            })
            .collect()
    }
}
fn path_ref(s: &str) -> Result<&str> {
    for part in s.split('.') {
        identifier(part)?;
    }
    Ok(s)
}
fn quote(s: &str) -> String {
    serde_json::to_string(s).unwrap()
}
fn short(s: &str) -> &str {
    s.rsplit('.').next().unwrap()
}

pub(super) fn save(
    p: &Project,
    sources: &mut Sources,
    file: &str,
    item: &DeploymentSpec,
) -> Result<()> {
    let package = p.files.get(file).ok_or_else(|| invalid("Нет исходника"))?;
    let text = sources.get_mut(file).ok_or_else(|| invalid("Нет файла"))?;
    let nl = newline(text);
    let mut imports = Set::new();
    let mut resolve = |token: &Token| {
        let pkg = &p.files[&token.pos.file];
        let name = short(token.s()).to_owned();
        if pkg != package
            && !p
                .document
                .index
                .imports
                .iter()
                .any(|(at, to)| at.pos.file == file && to.pos == token.pos)
        {
            imports.insert((pkg, name.clone()));
        }
        name
    };
    let mut lines = vec![];
    let (title, existing) = match item {
        DeploymentSpec::Service {
            name,
            owner,
            modules,
        } => {
            let local = identifier(short(name))?;
            let full = if package.is_empty() {
                local.into()
            } else {
                format!("{package}.{local}")
            };
            if name.contains('.') && *name != full {
                return Err(invalid("Другой пакет сервиса"));
            }
            if let Some(owner) = owner {
                lines.push(format!("owner {}", identifier(owner)?));
            }
            for module in modules {
                let (token, _) = architecture::module(&p.document, module)?;
                lines.push(format!("implements {}", resolve(token)));
            }
            (
                format!("service {local}"),
                p.document
                    .nodes()
                    .find(|n| matches!(n.kind, Service { .. }) && n.name.s() == full),
            )
        }
        DeploymentSpec::Contract {
            operation,
            protocol,
            idempotent,
        } => {
            let (module, op) = operation
                .rsplit_once('.')
                .ok_or_else(|| invalid("Выберите операцию"))?;
            let (token, ops) = architecture::module(&p.document, module)?;
            if !ops.iter().any(|o| o.name.s() == op) {
                return Err(invalid("Нет операции"));
            }
            let title = format!("contract {}.{op}", resolve(token));
            match protocol {
                TransportSpec::Http { verb, path, status } => {
                    lines.push(format!("http {} {}", identifier(verb)?, quote(path)));
                    lines.push(format!("response {status}"));
                }
                TransportSpec::Grpc { path } => lines.push(format!("grpc {}", quote(path))),
                TransportSpec::Kafka {
                    bus,
                    request,
                    key,
                    response,
                    response_key,
                    correlation,
                    header,
                    delivery,
                } => {
                    let resource = p
                        .document
                        .nodes()
                        .find(|n| matches!(n.kind, Resource(..)) && n.name.s() == bus)
                        .ok_or_else(|| invalid("Выберите ресурс Kafka"))?;
                    lines.push(format!("kafka {}", resolve(&resource.name)));
                    lines.push(format!("request {} key {}", quote(request), path_ref(key)?));
                    lines.push(format!(
                        "response {} key header {}",
                        quote(response),
                        quote(response_key)
                    ));
                    lines.push(format!(
                        "correlate {} with header {}",
                        path_ref(correlation)?,
                        quote(header)
                    ));
                    lines.push(format!("delivery {}", identifier(delivery)?));
                }
            }
            if let Some(key) = idempotent {
                lines.push(format!("idempotent by {}", path_ref(key)?));
            }
            (
                title,
                p.document
                    .nodes()
                    .find(|n| matches!(&n.kind,Transport(t,_) if t.to_string()==*operation)),
            )
        }
    };
    let mut code = format!("{title} {{{nl}");
    for line in lines {
        code.push_str(&format!("    {line}{nl}"));
    }
    code.push('}');
    if let Some(n) = existing {
        if n.name.pos.file != file {
            return Err(invalid("Укажите файл существующего объявления"));
        }
        if matches!(&n.kind,Transport(_,wire) if matches!(wire.protocol,Protocol::Http{input:Some(_),..}))
        {
            return Err(invalid("Измените контракт с явным input в редакторе кода"));
        }
        let mut ranges = parser::Ranges::new();
        parser::parse_with_ranges(file, text, Some(&mut ranges));
        let (a, b) = ranges
            .get(&n.name.pos)
            .ok_or_else(|| invalid("Границы блока не найдены"))?;
        let span = offset(text, &a.pos)..offset(text, &b.pos) + b.s().len();
        if parser::contains_comment(&text[span.clone()]) {
            return Err(invalid(
                "В блоке есть комментарии. Измените его в редакторе кода, чтобы сохранить их",
            ));
        }
        text.replace_range(span, &code);
    } else {
        append(text, file, &code);
        if file.ends_with(".md")
            && parser::parse(file, text).nodes().count()
                <= p.document
                    .nodes()
                    .filter(|n| n.name.pos.file == file)
                    .count()
        {
            return Err(invalid(
                "Новый блок не распознан. Проверьте разметку Markdown",
            ));
        }
    }
    for (pkg, name) in imports {
        append(text, file, &format!("import {pkg} {{ {name} }}"));
    }
    Ok(())
}
