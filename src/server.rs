//! One local Studio session owns one project and at most one pending preview.
mod layout;
use axum::{
    Json, Router,
    extract::{Request, State},
    http::{Method, StatusCode, header},
    middleware::{self, Next},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
};
use forma::workspace::{ApplyOptions, Batch, ChangeSet, Command, Level, Query, Workspace};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{io, path::PathBuf, sync::Arc};
use tokio::sync::Mutex;

struct Session {
    strict: bool,
    path: PathBuf,
    ws: Workspace,
    revision: u64,
    sequence: u64,
    preview: Option<ChangeSet>,
}
type Shared = Arc<Mutex<Session>>;
type Error = (StatusCode, String);
type Reply = Result<Json<Value>, Error>;

fn invalid(e: io::Error) -> Error {
    (StatusCode::UNPROCESSABLE_ENTITY, e.to_string())
}
fn stale() -> Error {
    (
        StatusCode::CONFLICT,
        "Проект или план изменился. Обновите проект и повторите просмотр.".into(),
    )
}

impl Session {
    fn refresh(&mut self) -> Result<(), Error> {
        if self
            .ws
            .sources()
            .iter()
            .all(|(file, text)| std::fs::read(file).is_ok_and(|bytes| bytes == text.as_bytes()))
        {
            return Ok(());
        }
        let current = Workspace::inspect(&self.path).map_err(invalid)?;
        if self.ws.sources() != current.sources() {
            self.revision += 1;
            self.preview = None;
            self.ws = current;
        }
        Ok(())
    }

    fn snapshot(&self) -> Reply {
        self.view(&self.ws, Level::Logical)
    }
    fn view(&self, ws: &Workspace, level: Level) -> Reply {
        let valid = ws.document().valid();
        let types = if valid {
            ws.query(Query::Types).map_err(invalid)?
        } else {
            vec![]
        };
        Ok(Json(json!({
            "revision": self.revision,
            "strict": self.strict,
            "project": self.path.file_name().unwrap().to_string_lossy(),
            "files": ws.files(),
            "deployment":ws.deployment(),
            "buses":ws.document().nodes().filter(|n|matches!(&n.kind,forma::Kind::Resource(t,_) if t.text=="kafka")).map(|n|n.name.to_string()).collect::<Vec<_>>(),
            "architecture": ws.architecture(),
            "algorithms":ws.algorithms(),
            "sources": ws.sources(),
            "entities": types.iter().filter(|entry| entry.kind == "entity").collect::<Vec<_>>(),
            "types": types.iter().map(|entry| &entry.name).collect::<Vec<_>>(),
            "diagnostics": ws.document().checked_diagnostics(level),
            "valid": valid,
        })))
    }
}

async fn project(State(state): State<Shared>) -> Reply {
    let mut session = state.lock().await;
    session.refresh()?;
    session.snapshot()
}

#[derive(Deserialize)]
struct Check {
    #[serde(default)]
    level: Level,
    revision: Option<u64>,
    sources: Option<std::collections::BTreeMap<String, String>>,
}
async fn check(State(state): State<Shared>, Json(input): Json<Check>) -> Reply {
    let mut s = state.lock().await;
    s.refresh()?;
    if let Some(sources) = input.sources {
        if input.revision != Some(s.revision) {
            return Err(stale());
        }
        s.view(&s.ws.draft(sources).map_err(invalid)?, input.level)
    } else {
        s.view(&s.ws, input.level)
    }
}
async fn revision(State(state): State<Shared>) -> Reply {
    let mut s = state.lock().await;
    s.refresh()?;
    Ok(Json(json!(s.revision)))
}

#[derive(Deserialize)]
struct Impact {
    revision: u64,
    target: String,
}

async fn impact(State(state): State<Shared>, Json(input): Json<Impact>) -> Reply {
    let mut s = state.lock().await;
    s.refresh()?;
    if input.revision != s.revision {
        return Err(stale());
    }
    let consumers =
        s.ws.query(Query::Impact {
            target: input.target.clone(),
        })
        .map_err(invalid)?;
    let references = s.ws.document().index.project_refs(&input.target);
    Ok(Json(
        json!({"references":references, "consumers":consumers}),
    ))
}

#[derive(Deserialize)]
struct ContextRequest {
    revision: u64,
    cursor: forma::workspace::algorithm::Cursor,
}
async fn context(State(state): State<Shared>, Json(input): Json<ContextRequest>) -> Reply {
    let s = state.lock().await;
    if s.revision != input.revision {
        return Err(stale());
    }
    Ok(Json(s.ws.algorithm_context(input.cursor).map_err(invalid)?))
}
#[derive(Deserialize)]
struct RenderRequest {
    revision: u64,
    scenario: bool,
    name: String,
    flowchart: bool,
}
async fn render(State(state): State<Shared>, Json(input): Json<RenderRequest>) -> Reply {
    let mut s = state.lock().await;
    s.refresh()?;
    if s.revision != input.revision {
        return Err(stale());
    }
    let doc = s.ws.document();
    let entry = if input.scenario {
        forma::Entry::Scenario(&input.name)
    } else {
        forma::Entry::Implementation(&input.name)
    };
    let markdown = if input.flowchart {
        doc.render_flowchart(Some(entry), Default::default())
    } else {
        doc.render_sequence_with_options(entry, Default::default())
    }
    .map_err(|message| (StatusCode::UNPROCESSABLE_ENTITY, message))?;
    Ok(Json(json!({"markdown":markdown})))
}

#[derive(Deserialize)]
struct Preview {
    revision: u64,
    #[serde(default)]
    level: Level,
    batch: Option<Batch>,
    sources: Option<std::collections::BTreeMap<String, String>>,
}

fn prepare(s: &mut Session, input: Preview) -> Result<ChangeSet, Error> {
    s.refresh()?;
    if input.revision != s.revision {
        return Err(stale());
    }
    let batch = match (input.batch, input.sources) {
        (None, Some(sources)) => return s.ws.plan_sources(sources, input.level).map_err(invalid),
        (Some(batch), None) => batch,
        _ => {
            return Err((
                StatusCode::BAD_REQUEST,
                "Укажите команды или исходники".into(),
            ));
        }
    };
    for command in &batch.commands {
        if let Command::AddEntity {
            file: Some(file), ..
        }
        | Command::AddModule {
            file: Some(file), ..
        }
        | Command::SaveDeployment { file, .. }
        | Command::SaveAlgorithm { file, .. } = command
            && !s.ws.files().contains_key(file)
        {
            return Err((StatusCode::BAD_REQUEST, "Файл отсутствует в проекте".into()));
        }
    }
    s.ws.plan_at(&batch, input.level).map_err(invalid)
}
async fn validate(State(state): State<Shared>, Json(input): Json<Preview>) -> Reply {
    let mut s = state.lock().await;
    prepare(&mut s, input)?;
    Ok(Json(json!({})))
}
async fn plan(State(state): State<Shared>, Json(input): Json<Preview>) -> Reply {
    let mut s = state.lock().await;
    let changes = prepare(&mut s, input)?;
    s.sequence += 1;
    let response =
        json!({"id": s.sequence, "changes": changes, "sources": changes.planned_sources()});
    s.preview = Some(changes);
    Ok(Json(response))
}

#[derive(Deserialize)]
struct Confirm {
    id: u64,
    #[serde(default)]
    allow_breaking: bool,
}

async fn apply(State(state): State<Shared>, Json(input): Json<Confirm>) -> Reply {
    let mut s = state.lock().await;
    s.refresh()?;
    if input.id != s.sequence {
        return Err(stale());
    }
    let changes = s.preview.take().ok_or_else(stale)?;
    let opts = ApplyOptions {
        allow_breaking: input.allow_breaking,
        strict: s.strict,
    };
    s.ws.apply(changes, opts).map_err(invalid)?;
    s.revision += 1;
    s.snapshot()
}

struct Access {
    host: String,
    token: String,
}

async fn guard(State(access): State<Arc<Access>>, req: Request, next: Next) -> Response {
    let headers = req.headers();
    let api = req.uri().path().starts_with("/api/");
    if !headers
        .get(header::HOST)
        .is_some_and(|h| h == access.host.as_str())
        || (api
            && !headers
                .get("x-forma-token")
                .is_some_and(|h| h == access.token.as_str()))
        || (req.method() == Method::POST
            && !headers
                .get(header::ORIGIN)
                .is_some_and(|h| h == format!("http://{}", access.host).as_str()))
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    let mut resp = next.run(req).await;
    let h = resp.headers_mut();
    h.insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        "default-src 'self'; img-src 'self' blob: data:; style-src 'self' 'unsafe-inline'; frame-ancestors 'none'; base-uri 'none'; object-src 'none'"
            .parse()
            .unwrap(),
    );
    resp
}

pub fn run(path: PathBuf, no_open: bool, strict: bool) -> io::Result<()> {
    let path = std::path::absolute(path)?;
    let session = Session {
        strict,
        ws: Workspace::inspect(&path)?,
        path,
        revision: 1,
        sequence: 0,
        preview: None,
    };
    tokio::runtime::Runtime::new()?.block_on(async {
        let socket = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await?;
        let host = socket.local_addr()?.to_string();
        let mut bytes = [0; 32];
        getrandom::fill(&mut bytes).map_err(|e| io::Error::other(e.to_string()))?;
        let token: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        let url = format!("http://{host}/#{token}");
        let app = Router::new()
            .route(
                "/",
                get(async || Html(include_str!("../studio/dist/index.html"))),
            )
            .route(
                "/studio.js",
                get(async || {
                    (
                        [(header::CONTENT_TYPE, "text/javascript")],
                        include_str!("../studio/dist/studio.js"),
                    )
                }),
            )
            .route(
                "/studio.css",
                get(async || {
                    (
                        [(header::CONTENT_TYPE, "text/css")],
                        include_str!("../studio/dist/studio.css"),
                    )
                }),
            )
            .route("/api/project", get(project))
            .route(
                "/mermaid.js",
                get(async || {
                    (
                        [
                            (header::CONTENT_TYPE, "text/javascript"),
                            (header::CONTENT_ENCODING, "gzip"),
                        ],
                        include_bytes!("../studio/dist/mermaid.js.gz").as_slice(),
                    )
                }),
            )
            .route("/api/context", post(context))
            .route("/api/render", post(render))
            .route("/api/layout", get(layout::get).post(layout::save))
            .route("/api/check", post(check))
            .route("/api/revision", get(revision))
            .route("/api/impact", post(impact))
            .route("/api/plan", post(plan))
            .route("/api/validate", post(validate))
            .route("/api/apply", post(apply))
            .with_state(Arc::new(Mutex::new(session)))
            .layer(middleware::from_fn_with_state(
                Arc::new(Access { host, token }),
                guard,
            ));
        println!("Forma Studio  {url}");
        if !no_open && let Err(e) = open::that_detached(&url) {
            eprintln!("Откройте ссылку вручную: {e}");
        }
        axum::serve(socket, app).await
    })
}
