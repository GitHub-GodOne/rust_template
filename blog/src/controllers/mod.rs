mod assets;
mod feed;
mod journal;

use crate::config::BlogConfig;
use axum::{
    extract::DefaultBodyLimit,
    http::{header, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Extension, Json, Router,
};
use loco_rs::{app::AppContext, controller::Routes};
use serde_json::json;
use sqlx::PgPool;
use std::{
    collections::HashMap,
    net::IpAddr,
    sync::{Arc, Mutex},
    time::Instant,
};

pub(super) fn routes() -> Routes {
    Routes::new()
        .add("/api/site", get(journal::settings))
        .add("/api/journal", get(journal::listing))
        .add("/api/archive", get(journal::archive))
        .add("/api/articles/{slug}", get(journal::detail))
        .add("/api/articles/{slug}/comments", post(journal::submit))
        .add("/feed.xml", get(feed::rss))
        .add("/sitemap.xml", get(feed::sitemap))
        .add("/robots.txt", get(feed::robots))
        .add("/", get(assets::index))
        .add("/{*path}", get(assets::asset))
}

struct PublicSite {
    db: PgPool,
    origin: url::Url,
    recent_comments: Mutex<HashMap<IpAddr, Instant>>,
}
type Site = Extension<Arc<PublicSite>>;

pub(super) fn configure(router: Router, ctx: &AppContext) -> loco_rs::Result<Router> {
    if !matches!(
        &ctx.db,
        loco_rs::prelude::DatabaseConnection::SqlxPostgresPoolConnection(_)
    ) {
        return Err(loco_rs::Error::Message("博客需要 PostgreSQL".into()));
    }
    let origin = BlogConfig::from_settings(ctx.config.settings.as_ref())
        .and_then(|c| Ok(url::Url::parse(&c.origin()?)?))
        .map_err(|err| loco_rs::Error::Message(err.to_string()))?;
    let site = Arc::new(PublicSite {
        origin,
        db: ctx.db.get_postgres_connection_pool().clone(),
        recent_comments: Mutex::default(),
    });
    Ok(router.layer(DefaultBodyLimit::max(32 * 1024)).layer(Extension(site)).layer(
        axum::middleware::map_response(|mut response: Response| async move {
            let headers = response.headers_mut();
            headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
            headers.insert(header::REFERRER_POLICY, HeaderValue::from_static("strict-origin-when-cross-origin"));
            headers.insert(header::CONTENT_SECURITY_POLICY,HeaderValue::from_static("default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' http: https: data:; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'"));
            headers.entry(header::CACHE_CONTROL).or_insert(HeaderValue::from_static("no-cache"));
            response
        })
    ))
}

struct ApiError(StatusCode, String);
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
