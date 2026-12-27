//! Optional project-local canvas positions, separate from the Forma sources.
use super::*;
use serde::Serialize;
use std::{collections::BTreeMap, fs, path::Path};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Point {
    x: f64,
    y: f64,
}
type Positions = BTreeMap<String, Point>;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Layout {
    version: u32,
    projects: BTreeMap<String, Positions>,
}

fn read(path: &Path) -> Result<Layout, Error> {
    for p in [path.parent().unwrap(), path] {
        match fs::symlink_metadata(p) {
            Ok(meta) if meta.is_symlink() => {
                return Err((
                    StatusCode::BAD_REQUEST,
                    "Недопустимая ссылка на раскладку".into(),
                ));
            }
            Ok(_) => (),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Ok(Layout {
                    version: 1,
                    projects: BTreeMap::new(),
                });
            }
            Err(e) => return Err(invalid(e)),
        }
    }
    let layout: Layout =
        serde_json::from_slice(&fs::read(path).map_err(invalid)?).map_err(|e| invalid(e.into()))?;
    if layout.version != 1 {
        return Err((
            StatusCode::BAD_REQUEST,
            "Неизвестная версия раскладки".into(),
        ));
    }
    Ok(layout)
}
fn path(session: &Session) -> PathBuf {
    session.path.with_file_name(".forma").join("layout.json")
}
fn key(session: &Session) -> String {
    session
        .path
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned()
}

pub(super) async fn get(State(state): State<Shared>) -> Reply {
    let s = state.lock().await;
    let mut layout = read(&path(&s))?;
    Ok(Json(json!(
        layout.projects.remove(&key(&s)).unwrap_or_default()
    )))
}
#[derive(Deserialize)]
pub(super) struct Update {
    revision: u64,
    positions: Positions,
}

pub(super) async fn save(State(state): State<Shared>, Json(update): Json<Update>) -> Reply {
    let mut s = state.lock().await;
    s.refresh()?;
    if s.revision != update.revision {
        return Err(stale());
    }
    let path = path(&s);
    let mut layout = read(&path)?;
    let modules = s.ws.architecture().modules;
    if update
        .positions
        .iter()
        .any(|(id, p)| !modules.iter().any(|m| m.name == *id) || p.x.abs() > 1e7 || p.y.abs() > 1e7)
    {
        return Err((
            StatusCode::BAD_REQUEST,
            "Некорректная позиция модуля".into(),
        ));
    }
    layout.projects.insert(key(&s), update.positions);
    let dir = path.parent().unwrap();
    fs::create_dir_all(dir).map_err(invalid)?;
    let tmp = tempfile::NamedTempFile::new_in(dir).map_err(invalid)?;
    serde_json::to_writer_pretty(tmp.as_file(), &layout).map_err(|e| invalid(e.into()))?;
    tmp.persist(path).map_err(|e| invalid(e.error))?;
    Ok(Json(json!({})))
}
