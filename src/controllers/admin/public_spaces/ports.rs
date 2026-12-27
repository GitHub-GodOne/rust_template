//! A dedicated port serves only its own grant, compiled UI assets and guest API.
//! Every request rechecks the DB, including keep-alive clients after revocation.
use super::{access, db_error, files, pool, ApiError, ApiResult, AppContext, Space};
use crate::{controllers::frontend::frontend_response, services::listener};
use axum::{
    extract::{Path, State},
    response::{Redirect, Response},
    routing::get,
    Extension, Router,
};
use std::{collections::HashMap, net::SocketAddr, sync::Arc};
use tokio::{net::TcpListener, sync::Mutex, task::JoinHandle};

#[derive(Clone, Copy)]
pub struct Bound {
    pub(super) id: i32,
    pub(super) port: i32,
}

struct Server {
    port: i32,
    task: JoinHandle<()>,
}
impl Drop for Server {
    fn drop(&mut self) {
        self.task.abort();
    }
}

#[derive(Default)]
pub(super) struct Registry(HashMap<i32, Server>);

#[derive(Default)]
pub(super) struct Runtime {
    pub(super) listeners: Mutex<Registry>,
    pub(super) guests: std::sync::Mutex<access::Guests>,
}

pub(crate) fn install(ctx: &AppContext) {
    ctx.shared_store.insert(Arc::new(Runtime::default()));
}
pub(super) fn runtime(ctx: &AppContext) -> ApiResult<Arc<Runtime>> {
    ctx.shared_store
        .get::<Arc<Runtime>>()
        .ok_or_else(|| ApiError::internal("公共访问服务未初始化"))
}

pub(crate) async fn restore(ctx: &AppContext) {
    let result = async {
        let db = pool(ctx)?;
        let service = runtime(ctx)?;
        let mut registry = service.listeners.lock().await;
        let rows = sqlx::query_as::<_, Space>(
            "SELECT * FROM public_spaces WHERE enabled AND port IS NOT NULL",
        )
        .fetch_all(db)
        .await
        .map_err(db_error)?;
        for row in rows {
            match registry
                .reserve(ctx, Some(row.id), row.port.and_then(|p| p.try_into().ok()))
                .await
            {
                Ok(socket) => registry.apply(ctx, &row, socket).await,
                Err(e) => tracing::warn!(
                    space = row.id,
                    reason = e.message(),
                    "cannot restore public listener"
                ),
            }
        }
        Ok::<_, ApiError>(())
    }
    .await;
    if let Err(e) = result {
        tracing::error!(reason = e.message(), "cannot load public spaces");
    }
}

pub(crate) async fn shutdown(ctx: &AppContext) {
    if let Ok(service) = runtime(ctx) {
        service.listeners.lock().await.0.clear();
    }
}

impl Registry {
    pub(super) fn running(&self, row: &Space) -> bool {
        self.0
            .get(&row.id)
            .is_some_and(|s| Some(s.port) == row.port && !s.task.is_finished())
    }

    pub(super) async fn reserve(
        &self,
        ctx: &AppContext,
        id: Option<i32>,
        port: Option<u16>,
    ) -> ApiResult<Option<TcpListener>> {
        let Some(port) = port else { return Ok(None) };
        if id
            .and_then(|k| self.0.get(&k))
            .is_some_and(|s| s.port == i32::from(port) && !s.task.is_finished())
        {
            return Ok(None);
        }
        if i32::from(port) == ctx.config.server.port {
            return Err(ApiError::bad_request("独立端口不能与主服务相同"));
        }
        let bind = &ctx.config.server.binding;
        let address = if bind.contains(':') && !bind.starts_with('[') {
            format!("[{bind}]:{port}")
        } else {
            format!("{bind}:{port}")
        };
        listener::bind(&address).await.map(Some).map_err(|_| {
            ApiError::bad_request(format!("无法监听端口 {port}，请检查端口占用和系统权限"))
        })
    }

    pub(super) async fn stop(&mut self, id: i32) {
        if let Some(mut server) = self.0.remove(&id) {
            server.task.abort();
            let _ = (&mut server.task).await;
        }
    }

    pub(super) async fn apply(
        &mut self,
        ctx: &AppContext,
        row: &Space,
        socket: Option<TcpListener>,
    ) {
        if !row.enabled || row.port.is_none() {
            self.stop(row.id).await;
            return;
        }
        let Some(socket) = socket else { return };
        self.stop(row.id).await;
        let port = row.port.unwrap_or_default();
        let bound = Bound { id: row.id, port };
        let app = Router::new()
            .route("/", get(root))
            .route("/public/share/{slug}", get(index))
            .route("/static/{*path}", get(asset))
            .route(
                "/public/spaces/{slug}",
                get(access::info).post(access::enter),
            )
            .route(
                "/public/spaces/{slug}/messages",
                get(access::messages).post(access::send),
            )
            .route(
                "/public/content/{kind}/{target}/{*path}",
                get(super::links::content),
            )
            .route("/public/spaces/{slug}/files", get(files::browse))
            .route("/public/spaces/{slug}/download", get(files::download))
            .route(
                "/public/spaces/{slug}/attachments",
                axum::routing::post(super::attachments::attach)
                    .layer(axum::extract::DefaultBodyLimit::max(65 * 1024 * 1024)),
            )
            .route(
                "/public/spaces/{slug}/attachments/{id}",
                axum::routing::get(super::attachments::attachment),
            )
            .route(
                "/public/spaces/{slug}/change",
                axum::routing::post(files::change),
            )
            .route(
                "/public/spaces/{slug}/upload",
                axum::routing::post(files::upload)
                    .layer(axum::extract::DefaultBodyLimit::max(65 * 1024 * 1024)),
            )
            .layer(Extension(bound))
            .with_state(ctx.clone());
        let task = tokio::spawn(async move {
            if let Err(error) = axum::serve(
                socket,
                app.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .await
            {
                tracing::error!(port,%error,"public listener failed");
            }
        });
        self.0.insert(row.id, Server { port, task });
    }
}
async fn root(
    State(ctx): State<AppContext>,
    Extension(bound): Extension<Bound>,
) -> ApiResult<Redirect> {
    let slug = sqlx::query_scalar::<_, String>(
        "SELECT slug FROM public_spaces WHERE id=$1 AND port=$2 AND enabled",
    )
    .bind(bound.id)
    .bind(bound.port)
    .fetch_optional(pool(&ctx)?)
    .await
    .map_err(db_error)?
    .ok_or_else(super::missing)?;
    Ok(Redirect::temporary(&format!("/public/share/{slug}")))
}
async fn index(
    State(ctx): State<AppContext>,
    bound: Option<Extension<Bound>>,
    Path(slug): Path<String>,
) -> ApiResult<Response> {
    access::resolve(&ctx, &slug, bound).await?;
    Ok(frontend_response("index.html", false))
}
async fn asset(Path(path): Path<String>) -> Response {
    frontend_response(&format!("static/{path}"), true)
}
