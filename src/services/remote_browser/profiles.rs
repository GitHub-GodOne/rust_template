//! Storage outside the served files. Both path components are server-assigned
//! UUIDs. Only the owning account can enumerate or resume a folder.
use chrono::{DateTime, Utc};
use std::{
    env, fs, io,
    path::{Path, PathBuf},
};
use uuid::Uuid;

fn root() -> io::Result<PathBuf> {
    #[cfg(windows)]
    let base = env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(not(windows))]
    let base = if super::process::needs_service_account() {
        Some(PathBuf::from("/var/lib"))
    } else {
        env::var_os("HOME").map(|v| PathBuf::from(v).join(".local/share"))
    };
    Ok(base
        .filter(|p| p.is_absolute())
        .ok_or_else(|| io::Error::other("无法确定浏览器数据目录"))?
        .join("gpt-images")
        .join("remote-browser"))
}

fn directory(path: &Path) -> io::Result<()> {
    let builder = fs::DirBuilder::new();
    #[cfg(unix)]
    let mut builder = builder;
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(if super::process::needs_service_account() {
            0o711
        } else {
            0o700
        });
    }
    match builder.create(path) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e),
    }
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_dir() || meta.file_type().is_symlink() {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::MetadataExt;
        if super::process::needs_service_account() && (meta.uid() != 0 || meta.mode() & 0o022 != 0)
        {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
    }
    Ok(())
}

fn account(owner: Uuid) -> io::Result<PathBuf> {
    let root = root()?;
    let parent = root.parent().ok_or(io::ErrorKind::InvalidInput)?;
    if let Some(base) = parent.parent() {
        fs::create_dir_all(base)?;
    }
    directory(parent)?;
    directory(&root)?;
    let account = root.join(owner.to_string());
    directory(&account)?;
    Ok(account)
}

const PRIVATE: &str = ".gpt-browser-private";

pub(crate) fn saved(owner: Uuid) -> io::Result<Vec<(Uuid, DateTime<Utc>)>> {
    let mut entries = vec![];
    let path = root()?.join(owner.to_string());
    if !path.try_exists()? {
        return Ok(entries);
    }
    for entry in fs::read_dir(account(owner)?)? {
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            continue;
        }
        if let Ok(id) = Uuid::parse_str(&entry.file_name().to_string_lossy()) {
            if !entry.path().join(PRIVATE).try_exists()? {
                entries.push((id, entry.metadata()?.modified()?.into()));
            }
        }
    }
    Ok(entries)
}

// The server already picked a random UUID. Use that exact name from launch:
// Windows may continue to hold files open after Chromium exits, and a profile
// can contain absolute paths. Only the retention marker needs to change.
pub(crate) fn temporary(owner: Uuid, id: Uuid) -> io::Result<tempfile::TempDir> {
    let folder = tempfile::Builder::new()
        .prefix(&id.to_string())
        .rand_bytes(0)
        .tempdir_in(account(owner)?)?;
    fs::File::create_new(folder.path().join(PRIVATE))?;
    Ok(folder)
}

pub(crate) fn retain(folder: tempfile::TempDir) -> io::Result<()> {
    let path = folder.keep();
    fs::remove_file(path.join(PRIVATE))
}

pub(crate) fn prepare(owner: Uuid, id: Uuid, existing: bool) -> io::Result<PathBuf> {
    let path = account(owner)?.join(id.to_string());
    if path.try_exists()? != existing {
        return Err(io::Error::other("浏览器配置不存在或已改变"));
    }
    directory(&path)?;
    Ok(path)
}

pub(crate) async fn remove(owner: Uuid, id: Uuid) -> io::Result<()> {
    tokio::task::spawn_blocking(move || {
        let path = account(owner)?.join(id.to_string());
        if !path.try_exists()? {
            return Ok(());
        }
        directory(&path)?;
        fs::remove_dir_all(path)
    })
    .await?
}
