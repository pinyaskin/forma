//! Transport-independent schema queries and checked edits of local source snapshots.
use crate::*;
use schemars::JsonSchema;
use serde::Deserialize;
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};
pub mod algorithm;
mod architecture;
pub mod infrastructure;

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    #[default]
    Logical,
    Deployment,
    Implementation,
}

impl Document {
    pub fn checked_diagnostics(&self, level: Level) -> Vec<Diagnostic> {
        let mut diagnostics = self.diagnostics.clone();
        if self.valid() {
            match level {
                Level::Logical => (),
                Level::Deployment => diagnostics.extend(self.deployment_warnings()),
                Level::Implementation => diagnostics.extend(self.implementation_warnings()),
            }
        }
        diagnostics.sort_by(|a, b| (&a.pos, a.code).cmp(&(&b.pos, b.code)));
        diagnostics
    }
}
mod edit;
pub use architecture::{
    Architecture, CallView, ModuleView, OperationView, ParameterView, SignatureView,
};
pub type Result<T> = io::Result<T>;
fn invalid(msg: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.into())
}

#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Batch {
    #[schemars(range(min = 1, max = 1))]
    pub version: u32,
    #[schemars(length(min = 1))]
    pub commands: Vec<Command>,
}

#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    SaveDeployment {
        file: String,
        item: Box<infrastructure::DeploymentSpec>,
    },
    SaveAlgorithm {
        file: String,
        algorithm: algorithm::AlgorithmSpec,
    },
    AddModule {
        name: String,
        package: Option<String>,
        file: Option<String>,
    },
    RenameModule {
        target: String,
        new_name: String,
    },
    AddOperation {
        module: String,
        name: String,
        signature: Option<SignatureSpec>,
    },
    SetSignature {
        target: String,
        signature: SignatureSpec,
    },
    AddEntity {
        name: String,
        package: Option<String>,
        file: Option<String>,
        #[serde(default)]
        fields: Vec<FieldSpec>,
    },
    AddField {
        entity: String,
        name: String,
        field_type: TypeSpec,
    },
    SetField {
        target: String,
        field_type: TypeSpec,
    },
    RenameEntity {
        target: String,
        new_name: String,
    },
    RenameField {
        target: String,
        new_name: String,
    },
    RemoveEntity {
        target: String,
    },
    RemoveField {
        target: String,
    },
}
#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SignatureSpec {
    pub input: Vec<FieldSpec>,
    pub output: Vec<FieldSpec>,
}
#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FieldSpec {
    pub name: String,
    pub field_type: TypeSpec,
}

#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum TypeSpec {
    String,
    Long,
    Decimal,
    Bool,
    Date,
    Datetime,
    Named { name: String },
    List { item: Box<TypeSpec> },
    Optional { item: Box<TypeSpec> },
}
impl std::str::FromStr for TypeSpec {
    type Err = io::Error;
    fn from_str(s: &str) -> Result<Self> {
        if s.len() > 512 {
            return Err(invalid("Слишком длинный тип"));
        }
        Ok(match s {
            "string" => Self::String,
            "long" => Self::Long,
            "decimal" => Self::Decimal,
            "bool" => Self::Bool,
            "date" => Self::Date,
            "datetime" => Self::Datetime,
            _ if s.ends_with("??") => return Err(invalid("Лишний знак ?")),
            _ if s.ends_with('?') => Self::Optional {
                item: Box::new(s[..s.len() - 1].parse()?),
            },
            _ if s.starts_with("list[") && s.ends_with(']') => Self::List {
                item: Box::new(s[5..s.len() - 1].parse()?),
            },
            _ => Self::Named {
                name: identifier(s)?.into(),
            },
        })
    }
}
fn field_type_name(field: &Field, qualified: bool) -> String {
    let ty = if qualified {
        field.ty.s()
    } else {
        field.ty.s().rsplit('.').next().unwrap()
    };
    format!(
        "{}{}{}{}",
        "list[".repeat(field.depth),
        ty,
        "]".repeat(field.depth),
        if field.optional { "?" } else { "" }
    )
}
fn identifier(s: &str) -> Result<&str> {
    if s.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
    {
        Ok(s)
    } else {
        Err(invalid(format!("Некорректное имя «{s}»")))
    }
}
impl TypeSpec {
    fn source(&self) -> Result<String> {
        Ok(match self {
            Self::String => "string".into(),
            Self::Long => "long".into(),
            Self::Decimal => "decimal".into(),
            Self::Bool => "bool".into(),
            Self::Date => "date".into(),
            Self::Datetime => "datetime".into(),
            Self::Named { name } => identifier(name)?.into(),
            Self::List { item } => format!("list[{}]", item.source()?),
            Self::Optional { item } => format!("{}?", item.source()?),
        })
    }
}

#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Query {
    List,
    Show { target: String },
    Impact { target: String },
    Types,
}
#[derive(Serialize)]
pub struct Entry {
    pub name: String,
    pub kind: String,
    pub location: Pos,
    pub fields: Map<String, String>,
}

type Sources = Map<String, String>;
pub struct Workspace {
    path: PathBuf,
    sources: Sources,
    project: Project,
}
#[derive(Serialize)]
pub struct ChangeSet {
    #[serde(skip)]
    before: Sources,
    #[serde(skip)]
    after: Sources,
    #[serde(skip)]
    path: PathBuf,
    pub diff: String,
    pub comparison: Vec<String>,
    breaking: bool,
    diagnostics: Vec<Diagnostic>,
}
impl ChangeSet {
    /// Sources matching the line numbers of the preview diagnostics.
    pub fn planned_sources(&self) -> &Map<String, String> {
        &self.after
    }
    pub fn breaking(&self) -> bool {
        self.breaking
    }
    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }
}
#[derive(Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ApplyOptions {
    pub allow_breaking: bool,
    pub strict: bool,
}

fn key(p: &Path) -> String {
    p.display()
        .to_string()
        .replace(std::path::MAIN_SEPARATOR, "/")
}
fn load(path: &Path, mut read: impl FnMut(&Path) -> Result<String>) -> Result<Project> {
    Ok(if path.extension().is_some_and(|x| x == "toml") {
        project::load_with(path, read)?
    } else {
        let file = key(path);
        Project {
            document: compile(&file, &read(path)?),
            files: Map::from([(file, String::new())]),
            ..Project::default()
        }
    })
}
fn checked(p: Project) -> Result<Project> {
    if !p.document.valid() {
        return Err(invalid(
            p.document
                .diagnostics
                .iter()
                .map(|d| format!("{} {} {}", d.pos, d.code, d.message))
                .collect::<Vec<_>>()
                .join("\n"),
        ));
    }
    Ok(p)
}

impl Workspace {
    pub fn discover(dir: &Path) -> Result<PathBuf> {
        for parent in dir.ancestors() {
            let p = parent.join("forma.toml");
            if p.is_file() {
                return Ok(p);
            }
        }
        Err(invalid(
            "Нет forma.toml. Выполните forma init или укажите --project",
        ))
    }
    pub fn init(dir: &Path, package: &str) -> Result<()> {
        if !regex::Regex::new(r"^[a-z][a-z0-9_]*(\.[a-z][a-z0-9_]*)*$")
            .unwrap()
            .is_match(package)
        {
            return Err(invalid("Некорректное имя пакета"));
        }
        fs::create_dir_all(dir)?;
        let manifest = dir.join("forma.toml");
        let model = dir.join("model.form");
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        writeln!(
            tmp,
            "[[packages]]\nname = \"{package}\"\nversion = \"0.1.0\"\nfiles = [\"model.form\"]"
        )?;
        fs::File::create_new(&model)?;
        if let Err(e) = tmp.persist_noclobber(manifest) {
            fs::remove_file(model)?;
            return Err(e.error);
        }
        Ok(())
    }
    pub fn open(path: &Path) -> Result<Self> {
        let mut ws = Self::inspect(path)?;
        ws.project = checked(ws.project)?;
        Ok(ws)
    }
    /// Read a snapshot even if the document has diagnostics. Invalid snapshots can be repaired with source edits.
    pub fn inspect(path: &Path) -> Result<Self> {
        if !matches!(
            path.extension().and_then(|x| x.to_str()),
            Some("toml" | "form" | "md")
        ) {
            return Err(invalid("Укажите файл .toml, .form или .md"));
        }
        let path = std::path::absolute(path)?;
        let mut sources = Sources::new();
        let project = load(&path, |p| {
            let s = fs::read_to_string(p)?;
            sources.insert(key(p), s.clone());
            Ok(s)
        })?;
        Ok(Self {
            path,
            sources,
            project,
        })
    }
    pub fn files(&self) -> &Map<String, String> {
        &self.project.files
    }
    pub fn sources(&self) -> &Map<String, String> {
        &self.sources
    }
    pub fn document(&self) -> &Document {
        &self.project.document
    }
    pub fn plan(&self, batch: &Batch) -> Result<ChangeSet> {
        self.plan_at(batch, Level::Logical)
    }
    pub fn plan_at(&self, batch: &Batch, level: Level) -> Result<ChangeSet> {
        if !self.document().valid() {
            return Err(invalid("Сначала исправьте ошибки проекта"));
        }
        if batch.version != 1 || batch.commands.is_empty() {
            return Err(invalid("Нужна версия 1 и хотя бы одна команда"));
        }
        let mut after = self.sources.clone();
        let mut current = None;
        for cmd in &batch.commands {
            edit::execute(current.as_ref().unwrap_or(&self.project), &mut after, cmd)?;
            current = Some(checked(load(&self.path, |p| {
                after
                    .get(&key(p))
                    .cloned()
                    .ok_or_else(|| invalid("Нет исходника"))
            })?)?);
        }
        self.changes(after, &current.unwrap().document, level)
    }

    pub fn draft(&self, edits: Sources) -> Result<Self> {
        let mut sources = self.sources.clone();
        for (file, text) in edits {
            if !self.files().contains_key(&file) {
                return Err(invalid("Выберите исходник проекта"));
            }
            sources.insert(file, text);
        }
        let project = load(&self.path, |p| {
            sources
                .get(&key(p))
                .cloned()
                .ok_or_else(|| invalid("Нет исходника"))
        })?;
        Ok(Self {
            path: self.path.clone(),
            sources,
            project,
        })
    }
    pub fn plan_sources(&self, edits: Sources, level: Level) -> Result<ChangeSet> {
        let draft = self.draft(edits)?;
        self.changes(draft.sources, &checked(draft.project)?.document, level)
    }
    fn changes(&self, after: Sources, new: &Document, level: Level) -> Result<ChangeSet> {
        let comparison = if self.document().valid() {
            compare(self.document(), new).map_err(invalid)?
        } else {
            Comparison {
                breaking: true,
                lines: vec!["Исходный проект содержит ошибки. Совместимость не проверена.".into()],
            }
        };
        let mut diff = String::new();
        for (file, text) in &after {
            let old = &self.sources[file];
            if old != text {
                diff.push_str(
                    &similar::TextDiff::from_lines(old, text)
                        .unified_diff()
                        .header(file, file)
                        .to_string(),
                );
            }
        }
        Ok(ChangeSet {
            before: self.sources.clone(),
            after,
            path: self.path.clone(),
            diff,
            breaking: comparison.breaking,
            comparison: comparison.lines,
            diagnostics: new.checked_diagnostics(level),
        })
    }

    pub fn apply(&mut self, plan: ChangeSet, opts: ApplyOptions) -> Result<()> {
        if plan.path != self.path || plan.before != self.sources {
            return Err(invalid("План устарел"));
        }
        if plan.breaking && !opts.allow_breaking {
            return Err(invalid(
                "Несовместимые изменения. Проверьте план и укажите --allow-breaking",
            ));
        }
        if opts.strict && !plan.diagnostics.is_empty() {
            return Err(invalid("Есть предупреждения (--strict)"));
        }
        let mut staged = vec![];
        for (file, new) in &plan.after {
            let old = &plan.before[file];
            if old != new {
                let p = Path::new(file);
                if fs::symlink_metadata(p)?.is_symlink() {
                    return Err(invalid("Запись через символическую ссылку запрещена"));
                }
                staged.push((p, stage(p, new)?, stage(p, old)?));
            }
        }
        for (file, old) in &plan.before {
            if fs::read_to_string(file)? != *old {
                return Err(invalid(format!(
                    "Файл изменён: {file}. Повторите планирование"
                )));
            }
        }
        let mut backups: Vec<(&Path, tempfile::NamedTempFile)> = vec![];
        for (p, tmp, backup) in staged {
            if let Err(e) = tmp.persist(p) {
                let mut errors = vec![e.error.to_string()];
                for (dest, old) in backups.into_iter().rev() {
                    if let Err(e) = old.persist(dest) {
                        errors.push(format!("Не удалось восстановить {}: {e}", dest.display()))
                    }
                }
                return Err(io::Error::other(errors.join("\n")));
            }
            backups.push((p, backup));
        }
        *self = Self::open(&self.path)?;
        Ok(())
    }
}
fn stage(path: &Path, text: &str) -> Result<tempfile::NamedTempFile> {
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    tmp.write_all(text.as_bytes())?;
    tmp.as_file()
        .set_permissions(fs::metadata(path)?.permissions())?;
    Ok(tmp)
}
