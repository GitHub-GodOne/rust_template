//! A listener owns one immutable site identity. Never infer it from Host,
//! query strings or a client-supplied site id on the public API.
use super::{
    config::{BlogConfig, Mode},
    controllers,
};
use crate::{
    errors::{ApiError, ApiResult},
    services::listener,
};
use loco_rs::app::AppContext;
use sqlx::PgPool;
use std::{
    collections::HashMap,
    net::{IpAddr, SocketAddr},
    sync::Arc,
};
use tokio::{
    net::TcpListener,
    sync::{watch, Mutex, OwnedMutexGuard},
    task::JoinHandle,
};

#[derive(sqlx::FromRow)]
pub(crate) struct Row {
    pub id: i32,
    pub name: String,
    pub theme: String,
    pub binding: Option<String>,
    pub port: Option<i32>,
    pub public_url: Option<String>,
    pub enabled: Option<bool>,
}

#[derive(Clone, PartialEq)]
pub struct SiteConfig {
    pub id: i32,
    pub name: String,
    pub theme: String,
    pub address: SocketAddr,
    pub public_url: Option<String>,
    pub origin: url::Url,
    pub enabled: bool,
    pub inherited: bool,
}

impl Row {
    pub(crate) fn resolve(self, defaults: &BlogConfig) -> ApiResult<SiteConfig> {
        let inherited = self.port.is_none() && self.id == 1;
        let binding = match self.binding {
            Some(text) => text
                .parse::<IpAddr>()
                .map_err(|_| ApiError::bad_request("请填写有效的监听 IP"))?,
            None => defaults.binding,
        };
        let port = u16::try_from(self.port.unwrap_or(i32::from(defaults.port)))
            .ok()
            .filter(|p| *p != 0)
            .ok_or_else(|| ApiError::bad_request("博客端口范围为 1–65535"))?;
        let public_url = if inherited {
            defaults.public_url.clone()
        } else {
            self.public_url
        };
        let config = BlogConfig {
            binding,
            port,
            public_url: public_url.clone(),
            ..Default::default()
        };
        let origin = config
            .origin()
            .ok()
            .and_then(|s| url::Url::parse(&s).ok())
            .ok_or_else(|| ApiError::bad_request("博客公开地址应为 HTTP(S) 站点根地址"))?;
        Ok(SiteConfig {
            id: self.id,
            name: self.name,
            theme: self.theme,
            address: config.address(),
            public_url,
            origin,
            enabled: self.enabled.unwrap_or(defaults.enabled),
            inherited,
        })
    }
}

pub(crate) fn pool(ctx: &AppContext) -> ApiResult<&PgPool> {
    if !matches!(
        &ctx.db,
        sea_orm::DatabaseConnection::SqlxPostgresPoolConnection(_)
    ) {
        return Err(ApiError::bad_request("博客服务需要 PostgreSQL"));
    }
    Ok(ctx.db.get_postgres_connection_pool())
}

pub(crate) fn defaults(ctx: &AppContext) -> ApiResult<BlogConfig> {
    BlogConfig::from_settings(ctx.config.settings.as_ref())
        .map_err(|_| ApiError::bad_request("博客启动配置无效"))
}

pub(crate) fn database_error(err: sqlx::Error) -> ApiError {
    if let sqlx::Error::Database(e) = &err {
        if e.is_unique_violation() {
            return ApiError::bad_request("博客端口已被其他站点使用");
        }
        if e.is_foreign_key_violation() {
            return ApiError::bad_request("站点仍有栏目或文章，请先处理内容");
        }
    }
    tracing::error!(error=%err,"blog site database operation failed");
    ApiError::internal("博客站点操作失败，请查看服务日志")
}

pub(crate) async fn load(db: &PgPool, config: &BlogConfig) -> ApiResult<Vec<SiteConfig>> {
    sqlx::query_as::<_, Row>(
        "SELECT id,name,theme,binding,port,public_url,enabled FROM blog_sites ORDER BY id",
    )
    .fetch_all(db)
    .await
    .map_err(database_error)?
    .into_iter()
    .map(|row| row.resolve(config))
    .collect()
}

struct Running {
    config: SiteConfig,
    view: watch::Sender<Option<Arc<controllers::PublicSite>>>,
    server: JoinHandle<()>,
}

#[derive(Default)]
pub(crate) struct Registry {
    active: HashMap<i32, Running>,
    failed: HashMap<i32, String>,
}

type Shared = Arc<Mutex<Registry>>;

pub(crate) fn install(ctx: &AppContext) {
    ctx.shared_store.insert(Shared::default());
}
pub(crate) async fn lock(ctx: &AppContext) -> ApiResult<OwnedMutexGuard<Registry>> {
    let shared = ctx
        .shared_store
        .get::<Shared>()
        .ok_or_else(|| ApiError::internal("博客服务未初始化"))?;
    Ok(shared.lock_owned().await)
}

impl Registry {
    pub(crate) fn status(&self, id: i32) -> (bool, Option<String>) {
        (
            self.active
                .get(&id)
                .is_some_and(|l| !l.server.is_finished()),
            self.failed.get(&id).cloned(),
        )
    }

    pub(crate) async fn reserve(&self, config: &SiteConfig) -> ApiResult<Option<TcpListener>> {
        if !config.enabled
            || self
                .active
                .get(&config.id)
                .is_some_and(|l| l.config.address == config.address && !l.server.is_finished())
        {
            return Ok(None);
        }
        let addr = config.address.to_string();
        listener::bind(&addr).await.map(Some).map_err(|err| {
            tracing::warn!(%addr,%err,"cannot bind blog listener");
            ApiError::bad_request(format!("无法监听 {addr}，请检查 IP、端口占用及权限"))
        })
    }

    pub(crate) async fn stop(&mut self, id: i32) {
        self.failed.remove(&id);
        if let Some(running) = self.active.remove(&id) {
            // Invalidate existing keep-alive requests as well as the accept loop.
            running.view.send_replace(None);
            running.server.abort();
            let _ = running.server.await;
        }
    }

    pub(crate) async fn apply(
        &mut self,
        db: &PgPool,
        config: SiteConfig,
        socket: Option<TcpListener>,
    ) {
        let id = config.id;
        if !config.enabled {
            self.stop(id).await;
            return;
        }
        self.failed.remove(&id);
        if let Some(socket) = socket {
            self.stop(id).await;
            let (view, rx) = watch::channel(Some(controllers::context(db, &config)));
            let app = controllers::configure(rx);
            let server = tokio::spawn(async move {
                if let Err(err) = axum::serve(
                    socket,
                    app.into_make_service_with_connect_info::<SocketAddr>(),
                )
                .await
                {
                    tracing::error!(id,%err,"blog listener stopped");
                }
            });
            tracing::info!(id,address=%config.address,"blog listening");
            self.active.insert(
                id,
                Running {
                    config,
                    view,
                    server,
                },
            );
        } else if let Some(old) = self.active.get_mut(&id) {
            if old.config.name != config.name || old.config.origin != config.origin {
                old.view
                    .send_replace(Some(controllers::context(db, &config)));
            }
            old.config = config;
        }
    }

    pub(crate) async fn sync(&mut self, db: &PgPool, configs: Vec<SiteConfig>) {
        let stale: Vec<_> = self
            .active
            .keys()
            .filter(|id| {
                !configs.iter().any(|c| {
                    c.id == **id && c.enabled && self.active[id].config.address == c.address
                })
            })
            .copied()
            .collect();
        for id in stale {
            self.stop(id).await;
        }
        for site in configs {
            match self.reserve(&site).await {
                Ok(socket) => self.apply(db, site, socket).await,
                Err(e) => {
                    self.failed.insert(site.id, e.message().into());
                }
            }
        }
    }
    pub(crate) async fn shutdown(&mut self) {
        let ids: Vec<_> = self.active.keys().copied().collect();
        for id in ids {
            self.stop(id).await;
        }
    }
}

pub(crate) async fn restore(ctx: &AppContext) {
    let result = async {
        let defaults = defaults(ctx)?;
        if defaults.mode == Mode::Integrated {
            let db = pool(ctx)?;
            let mut running = lock(ctx).await?;
            running.sync(db, load(db, &defaults).await?).await;
        }
        Ok::<_, ApiError>(())
    }
    .await;
    if let Err(e) = result {
        tracing::error!(reason = e.message(), "could not restore blog listeners");
    }
}

pub(crate) async fn shutdown(ctx: &AppContext) {
    if let Ok(mut running) = lock(ctx).await {
        running.shutdown().await;
    }
}
