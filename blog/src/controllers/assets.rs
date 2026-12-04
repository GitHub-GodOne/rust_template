use axum::{
    body::Bytes,
    extract::Path,
    http::{header, StatusCode},
    response::{IntoResponse, Response},
};
use include_dir::{include_dir, Dir};

static DIST: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/front/dist");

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

pub(super) async fn index() -> Response {
    file("index.html")
}

pub(super) async fn asset(Path(path): Path<String>) -> Response {
    if matches!(path.as_str(), "archive" | "browse" | "about" | "projects")
        || path
            .strip_prefix("articles/")
            .is_some_and(|slug| !slug.is_empty() && !slug.contains('/'))
    {
        return file("index.html");
    }
    file(&path)
}
