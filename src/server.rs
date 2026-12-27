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
use forma::workspace::{ApplyOptions, Batch, ChangeSet, Command, Query, Workspace};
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
        let current = Workspace::inspect(&self.path).map_err(invalid)?;
        if self.ws.sources() != current.sources() {
            self.revision += 1;
            self.preview = None;
            self.ws = current;
        }
        Ok(())
    }

    fn snapshot(&self) -> Reply {
        let valid = self.ws.document().valid();
        let types = if valid {
            self.ws.query(Query::Types).map_err(invalid)?
        } else {
            vec![]
        };
        Ok(Json(json!({
            "revision": self.revision,
            "strict": self.strict,
            "project": self.path.file_name().unwrap().to_string_lossy(),
            "files": self.ws.files(),
            "architecture": self.ws.architecture(),
            "sources": self.ws.sources(),
            "entities": types.iter().filter(|entry| entry.kind == "entity").collect::<Vec<_>>(),
            "types": types.iter().map(|entry| &entry.name).collect::<Vec<_>>(),
            "diagnostics": self.ws.document().diagnostics,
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
struct Preview {
    revision: u64,
    batch: Batch,
}

async fn plan(State(state): State<Shared>, Json(input): Json<Preview>) -> Reply {
    let mut s = state.lock().await;
    s.refresh()?;
    if input.revision != s.revision {
        return Err(stale());
    }
    for command in &input.batch.commands {
        if let Command::AddEntity {
            file: Some(file), ..
        }
        | Command::AddModule {
            file: Some(file), ..
        } = command
            && !s.ws.files().contains_key(file)
        {
            return Err((StatusCode::BAD_REQUEST, "Файл отсутствует в проекте".into()));
        }
    }
    let changes = s.ws.plan(&input.batch).map_err(invalid)?;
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
        "default-src 'self'; frame-ancestors 'none'; base-uri 'none'; object-src 'none'"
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
            .route("/api/layout", get(layout::get).post(layout::save))
            .route("/api/check", post(project))
            .route("/api/impact", post(impact))
            .route("/api/plan", post(plan))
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
