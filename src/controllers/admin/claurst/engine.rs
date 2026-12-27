//! Paths and executable lifetime. The engine always comes from the bundle.
//! Browser input can select a working directory and argv, never an executable.
use super::{ApiError, ApiResult};
use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};
use tempfile::TempDir;
use tokio::process::Command;
use uuid::Uuid;

const BUNDLE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/claurst.gz"));
static BINARY: Mutex<Option<Arc<Engine>>> = Mutex::new(None);

pub(super) struct Engine {
    _dir: TempDir,
    pub(super) exe: PathBuf,
}

pub(super) fn failure() -> ApiError {
    ApiError::internal("Claurst 引擎或工作目录不可用")
}

pub(super) fn profile(pid: Uuid) -> ApiResult<PathBuf> {
    let dir = std::env::current_dir()
        .map_err(|_| failure())?
        .join("storage/claurst")
        .join(pid.to_string());
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder
        .create(dir.join("sessions"))
        .map_err(|_| failure())?;
    Ok(dir)
}

fn extract() -> io::Result<Engine> {
    let dir = tempfile::Builder::new()
        .prefix("claurst-")
        .tempdir_in("storage/claurst")?;
    let exe = std::env::current_dir()?
        .join(dir.path())
        .join(format!("claurst{}", std::env::consts::EXE_SUFFIX));
    let mut binary = fs::File::create_new(&exe)?;
    io::copy(&mut GzDecoder::new(BUNDLE), &mut binary)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        binary.set_permissions(fs::Permissions::from_mode(0o700))?;
    }
    Ok(Engine { _dir: dir, exe })
}

pub(super) async fn executable() -> ApiResult<Arc<Engine>> {
    tokio::task::spawn_blocking(|| {
        let mut cache = BINARY.lock().map_err(|_| failure())?;
        if let Some(engine) = cache.as_ref().filter(|e| e.exe.is_file()) {
            return Ok(engine.clone());
        }
        let engine = Arc::new(extract().map_err(|error| {
            tracing::error!(%error,"Claurst extraction failed");
            failure()
        })?);
        *cache = Some(engine.clone());
        Ok(engine)
    })
    .await
    .map_err(|_| failure())?
}

pub(crate) fn shutdown() {
    if let Ok(mut cached) = BINARY.lock() {
        cached.take();
    }
}

// Do not inherit DATABASE_URL, JWT keys, provider keys, proxy secrets, etc.
// This is process hygiene, not an OS sandbox. The operator is a server admin.
pub(super) fn environment(home: &Path) -> Vec<(OsString, OsString)> {
    let mut vars: Vec<_> = std::env::vars_os()
        .filter(|(k, _)| {
            matches!(
                k.to_string_lossy().to_ascii_uppercase().as_str(),
                "PATH"
                    | "PATHEXT"
                    | "SYSTEMROOT"
                    | "SYSTEMDRIVE"
                    | "WINDIR"
                    | "COMSPEC"
                    | "PROGRAMFILES"
                    | "PROGRAMFILES(X86)"
                    | "PROGRAMDATA"
                    | "HOME"
                    | "HOMEDRIVE"
                    | "HOMEPATH"
                    | "USER"
                    | "USERPROFILE"
                    | "USERNAME"
                    | "APPDATA"
                    | "LOCALAPPDATA"
                    | "LANG"
                    | "LC_ALL"
                    | "LC_CTYPE"
                    | "TMP"
                    | "TEMP"
                    | "TMPDIR"
                    | "SHELL"
                    | "DISPLAY"
                    | "WAYLAND_DISPLAY"
                    | "XDG_RUNTIME_DIR"
                    | "TZ"
                    | "SSL_CERT_FILE"
                    | "SSL_CERT_DIR"
            )
        })
        .collect();
    vars.push(("CLAURST_HOME".into(), home.as_os_str().to_owned()));
    vars.push(("TERM".into(), "xterm-256color".into()));
    vars.push(("COLORTERM".into(), "truecolor".into()));
    vars
}

pub(super) fn command(engine: &Engine, home: &Path, cwd: &Path) -> Command {
    let mut cmd = Command::new(&engine.exe);
    cmd.env_clear()
        .envs(environment(home))
        .current_dir(cwd)
        .kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    #[cfg(unix)]
    cmd.process_group(0);
    cmd
}

/// Check for the patched executable, including when CLAURST_BIN was supplied.
/// Running an incompatible engine would silently skip account quota checks.
pub(super) async fn tools(home: &Path) -> ApiResult<&'static Vec<String>> {
    static TOOLS: tokio::sync::OnceCell<Vec<String>> = tokio::sync::OnceCell::const_new();
    TOOLS
        .get_or_try_init(|| async {
            let engine = executable().await?;
            let output = tokio::time::timeout(
                Duration::from_secs(12),
                command(&engine, home, home)
                    .arg("--web-tools-json-v3")
                    .output(),
            )
            .await
            .map_err(|_| failure())?
            .map_err(|_| failure())?;
            serde_json::from_slice::<Vec<String>>(&output.stdout)
                .ok()
                .filter(|tools| {
                    output.status.success() && tools.iter().any(|name| name == "AskUserQuestion")
                })
                .ok_or_else(|| ApiError::internal("内嵌引擎不支持托管网页工具，请重新构建 Claurst"))
        })
        .await
}

#[derive(Deserialize)]
struct CatalogEntry {
    info: Model,
}
#[derive(Serialize, Deserialize)]
pub(super) struct Model {
    id: String,
    provider_id: String,
    name: String,
}

pub(super) async fn models(home: &Path) -> ApiResult<Vec<Model>> {
    static SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
    let _permit = SLOTS
        .try_acquire()
        .map_err(|_| ApiError::bad_request("模型目录加载中，请稍后重试"))?;
    let engine = executable().await?;
    let result = tokio::time::timeout(
        Duration::from_secs(25),
        command(&engine, home, home)
            .args(["models", "--json"])
            .output(),
    )
    .await
    .map_err(|_| failure())?
    .map_err(|_| failure())?;
    if !result.status.success() {
        return Err(failure());
    }
    let entries = serde_json::from_slice::<BTreeMap<String, CatalogEntry>>(&result.stdout)
        .map_err(|error| {
            tracing::warn!(%error,"unreadable Claurst model catalog");
            failure()
        })?;
    Ok(entries.into_values().map(|entry| entry.info).collect())
}

#[derive(Clone, Deserialize, Serialize)]
pub(super) struct Summary {
    id: String,
    model: String,
    title: Option<String>,
    working_dir: Option<String>,
    updated_at: String,
    #[serde(default)]
    total_tokens: u64,
    #[serde(default)]
    total_cost: f64,
    #[serde(default)]
    tags: Vec<String>,
}
#[derive(Serialize, Deserialize)]
pub(super) struct Snapshot {
    #[serde(flatten)]
    meta: Summary,
    // Content blocks belong to Claurst's evolving wire format, including plugin results.
    messages: Vec<serde_json::Value>,
}
fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 240
        && !id.starts_with('.')
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b'.'))
}

pub(super) fn snapshot(home: &Path, id: &str) -> ApiResult<Snapshot> {
    let missing = || ApiError::not_found("找不到 Claurst 会话");
    if !valid_id(id) {
        return Err(missing());
    }
    let path = home.join("sessions").join(format!("{id}.json"));
    let meta = fs::symlink_metadata(&path).map_err(|_| missing())?;
    if !meta.is_file() || meta.len() > 64 * 1024 * 1024 {
        return Err(missing());
    }
    let bytes = fs::read(path).map_err(|_| missing())?;
    let mut session: Snapshot = serde_json::from_slice(&bytes).map_err(|_| missing())?;
    if session.meta.id != id {
        return Err(missing());
    }
    if session
        .meta
        .title
        .as_deref()
        .unwrap_or_default()
        .trim()
        .is_empty()
    {
        session.meta.title = session.messages.iter().find_map(|m| {
            if m.get("role")?.as_str()? != "user" {
                return None;
            }
            let content = m.get("content")?;
            let text = content.as_str().or_else(|| {
                content
                    .as_array()?
                    .iter()
                    .find_map(|part| part.get("text")?.as_str())
            })?;
            Some(text.trim().chars().take(64).collect())
        });
    }
    Ok(session)
}

// Reload only changed sessions. Large tool outputs and message histories
// are dropped immediately; the cache contains at most 1024 short summaries.
struct Cached {
    modified: std::time::SystemTime,
    size: u64,
    summary: Summary,
}

fn summary(home: &Path, entry: fs::DirEntry) -> Option<Summary> {
    static CACHE: Mutex<BTreeMap<PathBuf, Cached>> = Mutex::new(BTreeMap::new());
    let path = entry.path();
    if path.extension()? != "json" {
        return None;
    }
    let meta = entry.metadata().ok()?;
    if !meta.is_file() {
        return None;
    }
    let modified = meta.modified().ok()?;
    let size = meta.len();
    if let Some(hit) = CACHE.lock().ok()?.get(&path) {
        if hit.modified == modified && hit.size == size {
            return Some(hit.summary.clone());
        }
    }
    let summary = snapshot(home, path.file_stem()?.to_str()?).ok()?.meta;
    if let Ok(mut cache) = CACHE.lock() {
        if cache.len() >= 1024 {
            cache.pop_first();
        }
        cache.insert(
            path,
            Cached {
                modified,
                size,
                summary: summary.clone(),
            },
        );
    }
    Some(summary)
}

pub(super) fn sessions(home: &Path) -> ApiResult<Vec<Summary>> {
    let mut rows: Vec<_> = fs::read_dir(home.join("sessions"))
        .map_err(|_| failure())?
        .flatten()
        .filter_map(|entry| summary(home, entry))
        .collect();
    rows.sort_unstable_by(|a, b| b.updated_at.cmp(&a.updated_at));
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_foreign_session_paths() {
        for id in [
            "",
            ".",
            "..",
            "../secret",
            "a/b",
            "a\\b",
            "C:foo",
            "%2F",
            "x\0y",
        ] {
            assert!(!valid_id(id));
        }
        assert!(valid_id("abc-1.example_2"));
    }
    #[test]
    fn profiles_only_read_their_own_snapshots() {
        let home = tempfile::tempdir().unwrap();
        let dir = home.path().join("sessions");
        fs::create_dir(&dir).unwrap();
        let data = r#"{"id":"one","updated_at":"2026","model":"demo","messages":[{"role":"user","content":[{"type":"text","text":"hello"}]}]}"#;
        fs::write(dir.join("one.json"), data).unwrap();
        fs::write(dir.join("other.json"), data).unwrap();
        let items = sessions(home.path()).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title.as_deref(), Some("hello"));
        assert_eq!(sessions(home.path()).unwrap()[0].id, "one");
        fs::write(dir.join("one.json"), data.replace("hello", "changed")).unwrap();
        assert_eq!(
            sessions(home.path()).unwrap()[0].title.as_deref(),
            Some("changed")
        );
        fs::remove_file(dir.join("one.json")).unwrap();
        assert!(sessions(home.path()).unwrap().is_empty());
    }
}
