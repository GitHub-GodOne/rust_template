mod assets;
pub(crate) mod feed;
pub(crate) mod journal;

use super::sites::SiteConfig;
use axum::{
    extract::DefaultBodyLimit,
    http::{header, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Extension, Json, Router,
};
use serde_json::json;
use sqlx::PgPool;
use std::{
    collections::HashMap,
    net::IpAddr,
    sync::{Arc, Mutex},
    time::Instant,
};
use tokio::sync::watch;

pub(super) fn routes() -> Router {
    Router::new()
        .route("/api/site", get(journal::settings))
        .route("/api/journal", get(journal::listing))
        .route("/api/archive", get(journal::archive))
        .route("/api/articles/{slug}", get(journal::detail))
        .route("/api/articles/{slug}/comments", post(journal::submit))
        .route("/feed.xml", get(feed::rss))
        .route("/sitemap.xml", get(feed::sitemap))
        .route("/robots.txt", get(feed::robots))
        .route("/", get(assets::index))
        .route("/{*path}", get(assets::asset))
}

pub(crate) struct PublicSite {
    id: i32,
    name: String,
    index: axum::body::Bytes,
    db: PgPool,
    origin: url::Url,
    recent_comments: Mutex<HashMap<IpAddr, Instant>>,
}
type Site = Extension<Arc<PublicSite>>;

pub(super) fn context(db: &PgPool, config: &SiteConfig) -> Arc<PublicSite> {
    Arc::new(PublicSite {
        id: config.id,
        name: config.name.clone(),
        index: assets::page(&config.name),
        origin: config.origin.clone(),
        db: db.clone(),
        recent_comments: Mutex::default(),
    })
}

pub(super) fn configure(view: watch::Receiver<Option<Arc<PublicSite>>>) -> Router {
    let select_site = move |mut request: axum::extract::Request, next: axum::middleware::Next| {
        let current = view.borrow().clone();
        async move {
            let Some(site) = current else {
                return StatusCode::NOT_FOUND.into_response();
            };
            request.extensions_mut().insert(site);
            next.run(request).await
        }
    };
    routes()
        .layer(axum::middleware::from_fn(select_site))
        .layer(DefaultBodyLimit::max(32 * 1024))
        .layer(axum::middleware::map_response(response_headers))
}

async fn response_headers(mut response: Response) -> Response {
    let headers = response.headers_mut();
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("strict-origin-when-cross-origin"),
    );
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(concat!(
            "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; ",
            "img-src 'self' http: https: data:; object-src 'none'; base-uri 'none'; ",
            "frame-ancestors 'none'; form-action 'self'"
        )),
    );
    headers
        .entry(header::CACHE_CONTROL)
        .or_insert(HeaderValue::from_static("no-cache"));
    response
}

pub(crate) struct ApiError(StatusCode, String);
impl From<sqlx::Error> for ApiError {
    fn from(error: sqlx::Error) -> Self {
        let reference = uuid::Uuid::new_v4();
        tracing::error!(%reference, %error, "blog database request failed");
        Self(
            StatusCode::SERVICE_UNAVAILABLE,
            format!("博客暂时不可用，查询编号 {reference}"),
        )
    }
}
impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({"message": self.1}))).into_response()
    }
}
type Result<T> = std::result::Result<T, ApiError>;
