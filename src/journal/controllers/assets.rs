use super::Site;
use axum::{
    body::Bytes,
    extract::Path,
    http::{header, StatusCode},
    response::{Html, IntoResponse, Response},
};
use include_dir::{include_dir, Dir};

static DIST: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/frontend/journal/dist");

fn file(path: &str) -> Response {
    let Some(asset) = DIST.get_file(path) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let mime = mime_guess::from_path(path).first_or_octet_stream();
    let cache = if path.starts_with("assets/") {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    (
        [
            (header::CONTENT_TYPE, mime.as_ref()),
            (header::CACHE_CONTROL, cache),
        ],
        Bytes::from_static(asset.contents()),
    )
        .into_response()
}

pub(super) fn page(name: &str) -> Bytes {
    let safe = name
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;");
    let template = DIST
        .get_file("index.html")
        .and_then(|f| f.contents_utf8())
        .expect("embedded UTF-8 reader HTML");
    Bytes::from(template.replace("__BLOG_NAME__", &safe))
}

pub(super) async fn index(site: Site) -> Response {
    Html(site.index.clone()).into_response()
}

pub(super) async fn asset(site: Site, Path(path): Path<String>) -> Response {
    if matches!(
        path.as_str(),
        "index.html" | "archive" | "browse" | "about" | "projects"
    ) || path
        .strip_prefix("articles/")
        .is_some_and(|slug| !slug.is_empty() && !slug.contains('/'))
    {
        return index(site).await;
    }
    file(&path)
}
