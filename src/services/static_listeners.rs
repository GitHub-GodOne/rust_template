//! Additional loopback HTTP listeners for static hosting. Reserve new sockets
//! before persisting edits, then publish all route changes after the DB write.
use std::{collections::BTreeMap, sync::Arc};

use loco_rs::app::AppContext;
use tokio::{
    net::TcpListener,
    sync::{watch, Mutex, OwnedMutexGuard},
    task::JoinHandle,
};

use super::static_hosting::{
    invalidate_cache, load_sites, normalize_sites, StaticSiteConfig, SITES_SETTING_KEY,
};
use crate::{
    errors::{ApiError, ApiResult},
    middleware::static_hosting::local_router,
};

type Mounts = BTreeMap<u16, Vec<StaticSiteConfig>>;
type Registry = Arc<Mutex<LocalListeners>>;

#[derive(Default)]
pub(crate) struct LocalListeners {
    running: BTreeMap<u16, Listener>,
    failed: BTreeMap<u16, String>,
}

struct Listener {
    sites: watch::Sender<Arc<Vec<StaticSiteConfig>>>,
    server: JoinHandle<()>,
}

pub(crate) struct Pending {
    mounts: Mounts,
    sockets: BTreeMap<u16, TcpListener>,
}

fn mounts(sites: &[StaticSiteConfig]) -> Mounts {
    let mut groups = Mounts::new();
    for site in sites.iter().filter(|site| site.enabled) {
        if let Some(port) = site.local_port {
            let mut mount = site.clone();
            mount.url_path.clone_from(&site.local_url_path);
            groups.entry(port).or_default().push(mount);
        }
    }
    groups
}

async fn bind(port: u16) -> ApiResult<TcpListener> {
    let address = format!("127.0.0.1:{port}");
    super::listener::bind(&address).await.map_err(|error| {
        ApiError::bad_request(format!(
            "无法监听 {address}，请检查端口占用或使用权限（{error}）"
        ))
    })
}

pub(crate) fn install(ctx: &AppContext) {
    ctx.shared_store.insert(Registry::default());
}

/// Serialize read-modify-write operations on the single JSON settings row.
pub(crate) async fn lock(ctx: &AppContext) -> ApiResult<OwnedMutexGuard<LocalListeners>> {
    let registry = ctx
        .shared_store
        .get::<Registry>()
        .ok_or_else(|| ApiError::internal("静态托管监听服务尚未初始化"))?;
    Ok(registry.lock_owned().await)
}

pub(crate) async fn restore(ctx: &AppContext) {
    let result = async {
        let mut listeners = lock(ctx).await?;
        let groups = mounts(&load_sites(ctx).await?);
        let mut sockets = BTreeMap::new();
        for &port in groups.keys() {
            match bind(port).await {
                Ok(socket) => {
                    sockets.insert(port, socket);
                }
                Err(error) => {
                    tracing::error!(
                        port,
                        error = error.message(),
                        "failed to restore static listener"
                    );
                    listeners.failed.insert(port, error.message().into());
                }
            }
        }
        listeners
            .apply(Pending {
                mounts: groups,
                sockets,
            })
            .await;
        Ok::<_, ApiError>(())
    }
    .await;
    if let Err(error) = result {
        tracing::error!(
            error = error.message(),
            "failed to load static listener settings"
        );
    }
}

impl LocalListeners {
    pub(crate) fn error(&self, port: u16) -> Option<&String> {
        self.failed.get(&port)
    }

    pub(crate) async fn prepare(
        &self,
        sites: &[StaticSiteConfig],
        changed_key: Option<&str>,
    ) -> ApiResult<Pending> {
        let mounts = mounts(sites);
        let mut sockets = BTreeMap::new();
        for (&port, group) in &mounts {
            // A port unavailable at startup must not prevent repairs to another site.
            let retry = changed_key.is_none_or(|key| group.iter().any(|site| site.key == key));
            if !self.running.contains_key(&port) && (retry || !self.failed.contains_key(&port)) {
                sockets.insert(port, bind(port).await?);
            }
        }
        Ok(Pending { mounts, sockets })
    }

    pub(crate) async fn apply(&mut self, mut pending: Pending) {
        self.failed
            .retain(|port, _| pending.mounts.contains_key(port));
        let obsolete: Vec<_> = self
            .running
            .keys()
            .copied()
            .filter(|port| !pending.mounts.contains_key(port))
            .collect();
        for port in obsolete {
            if let Some(listener) = self.running.remove(&port) {
                // Existing keep-alive connections must also lose their routes.
                listener.sites.send_replace(Arc::default());
                listener.server.abort();
                let _ = listener.server.await;
            }
        }
        for (port, routes) in pending.mounts {
            let routes = Arc::new(routes);
            if let Some(active) = self.running.get(&port) {
                active.sites.send_replace(routes);
            } else if let Some(socket) = pending.sockets.remove(&port) {
                let (sites, view) = watch::channel(routes);
                let server = tokio::spawn(async move {
                    if let Err(error) = axum::serve(socket, local_router(view)).await {
                        tracing::error!(port, %error, "static listener stopped");
                    }
                });
                self.running.insert(port, Listener { sites, server });
                self.failed.remove(&port);
            }
        }
    }
}

pub(crate) async fn stop(ctx: &AppContext) {
    if let Ok(mut listeners) = lock(ctx).await {
        listeners
            .apply(Pending {
                mounts: Mounts::new(),
                sockets: BTreeMap::new(),
            })
            .await;
    }
}

/// The generic system settings editor may also update or rename the JSON row.
pub(crate) struct SettingsEdit(OwnedMutexGuard<LocalListeners>, Pending);

impl SettingsEdit {
    pub(crate) async fn stage(
        ctx: &AppContext,
        old_key: Option<&str>,
        new_key: Option<&str>,
        value: &str,
    ) -> ApiResult<Option<Self>> {
        if old_key != Some(SITES_SETTING_KEY) && new_key != Some(SITES_SETTING_KEY) {
            return Ok(None);
        }
        let sites = if new_key == Some(SITES_SETTING_KEY) {
            normalize_sites(
                serde_json::from_str(value)
                    .map_err(|_| ApiError::bad_request("静态托管站点配置不是有效 JSON"))?,
            )?
        } else {
            Vec::new()
        };
        let listeners = lock(ctx).await?;
        let pending = listeners.prepare(&sites, None).await?;
        Ok(Some(Self(listeners, pending)))
    }

    pub(crate) async fn finish(edit: Option<Self>) {
        if let Some(Self(mut listeners, pending)) = edit {
            listeners.apply(pending).await;
            invalidate_cache().await;
        }
    }
}
