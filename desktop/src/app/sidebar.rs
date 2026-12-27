//! Store the client sidebar independently of the shared connection configuration.
use super::Identity;
use std::{
    env, fs,
    hash::{Hash, Hasher},
    path::PathBuf,
};

pub(super) fn path(server: &str, account: &Identity) -> Option<PathBuf> {
    let base = env::var_os("LOCALAPPDATA")
        .or_else(|| env::var_os("XDG_CONFIG_HOME"))
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
    let mut id = std::collections::hash_map::DefaultHasher::new();
    (server, account.pid.as_deref().unwrap_or(&account.email)).hash(&mut id);
    Some(
        base.join("gpt-images")
            .join("desktop")
            .join(format!("sidebar-{:016x}", id.finish())),
    )
}

pub(super) fn load(server: &str, account: &Identity) -> bool {
    path(server, account)
        .and_then(|p| fs::read_to_string(p).ok())
        .as_deref()
        == Some("collapsed")
}

pub(super) fn save(server: &str, account: &Identity, collapsed: bool) {
    let Some(p) = path(server, account) else {
        return;
    };
    if let Some(dir) = p.parent() {
        if let Err(e) = fs::create_dir_all(dir)
            .and_then(|()| fs::write(&p, if collapsed { "collapsed" } else { "expanded" }))
        {
            eprintln!("无法保存侧栏偏好 {e}");
        }
    }
}
