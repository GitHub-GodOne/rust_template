pub mod comments;
pub mod config;
pub mod import;
mod journal;
mod journal_photos;
mod markdown;
mod store;
#[cfg(test)]
mod tests;
mod views;

use axum::{
    extract::{ConnectInfo, DefaultBodyLimit, Form, Path, Request, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
    Router,
};
use config::BlogConfig;
use sqlx::PgPool;
use std::{
    collections::HashMap,
    net::{IpAddr, SocketAddr},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use views::PageError;

type Site = Arc<Blog>;
struct Blog {
    db: PgPool,
    templates: tera::Tera,
    journal: journal::Home,
    track_views: bool,
    origin: String,
    comments: bool,
    recent_comments: Mutex<HashMap<IpAddr, Instant>>,
}

pub async fn router(db: PgPool, config: &BlogConfig) -> anyhow::Result<Router> {
    let site = Arc::new(Blog {
        origin: config.origin()?,
        templates: views::templates()?,
        journal: journal::Home::new()?,
        track_views: store::tracking_available(&db).await?,
        comments: comments::available(&db).await?,
        recent_comments: Mutex::default(),
        db,
    });
    let mut app = Router::new()
        .route("/", get(journal::home))
        .route("/browse", get(views::home))
        .route("/api/journal", get(journal::articles))
        .route("/assets/journal/{name}", get(journal_photos::image))
        .route("/articles/{slug}", get(views::detail))
        .route("/archive", get(views::archive))
        .route("/feed.xml", get(views::rss))
        .route("/sitemap.xml", get(views::sitemap))
        .route(
            "/robots.txt",
            get(|State(s): State<Site>| async move {
                format!(
                    "User-agent: *\nAllow: /\nSitemap: {}/sitemap.xml\n",
                    s.origin
                )
            }),
        )
        .route(
            "/assets/style.css",
            get(async || {
                (
                    [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
                    include_str!("../public/style.css"),
                )
            }),
        )
        .route(
            "/assets/site.js",
            get(async || {
                (
                    [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
                    include_str!("../public/site.js"),
                )
            }),
        )
        .route(
            "/assets/mark.svg",
            get(async || {
                (
                    [(header::CONTENT_TYPE, "image/svg+xml")],
                    include_str!("../public/mark.svg"),
                )
            }),
        );
    if site.comments {
        app = app.route(
            "/articles/{slug}/comments",
            post(submit_comment).layer(DefaultBodyLimit::max(32768)),
        );
    }
    Ok(app
        .fallback(views::missing)
        .layer(middleware::from_fn(headers))
        .with_state(site))
}
async fn headers(req: Request, next: Next) -> Response {
    let mut response = next.run(req).await;
    let headers = response.headers_mut();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("strict-origin-when-cross-origin"),
    );
    headers
        .entry(header::CONTENT_SECURITY_POLICY)
        .or_insert(HeaderValue::from_static(DEFAULT_CSP));
    response
}
const DEFAULT_CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' https: http: data:; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'";
async fn submit_comment(
    State(site): State<Site>,
    Path(slug): Path<String>,
    ConnectInfo(remote): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Form(data): Form<comments::Submission>,
) -> Result<Response, PageError> {
    if let Some(origin) = headers.get(header::ORIGIN) {
        let origin = origin.to_str().unwrap_or("");
        let host = headers
            .get(header::HOST)
            .and_then(|s| s.to_str().ok())
            .unwrap_or("");
        if origin != site.origin
            && origin.strip_prefix("http://") != Some(host)
            && origin.strip_prefix("https://") != Some(host)
        {
            return Ok((StatusCode::FORBIDDEN, "请求来源无效").into_response());
        }
    }
    let author = data.author.trim();
    let body = data.message.trim();
    if !(1..=48).contains(&author.chars().count()) || !(1..=2000).contains(&body.chars().count()) {
        return Ok((
            StatusCode::UNPROCESSABLE_ENTITY,
            "请输入昵称及 2000 字以内的留言",
        )
            .into_response());
    }
    {
        let mut recent = site
            .recent_comments
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        recent.retain(|_, t| t.elapsed() < Duration::from_secs(20));
        if recent.contains_key(&remote.ip()) {
            return Ok(
                (StatusCode::TOO_MANY_REQUESTS, "留言过于频繁，请稍后再试。").into_response(),
            );
        }
        recent.insert(remote.ip(), Instant::now());
    }
    if !comments::submit(&site.db, &slug, author, body).await? {
        return views::missing(State(site)).await;
    }
    Ok(Redirect::to(&format!("/articles/{slug}?submitted=1#comments")).into_response())
}
