use axum::{
    extract::Path,
    http::{header, StatusCode},
    response::{IntoResponse, Response},
};

pub(crate) async fn image(Path(name): Path<String>) -> Response {
    let bytes: &'static [u8] = match name.as_str() {
        "hero.jpg" => include_bytes!("../public/journal/hero.jpg"),
        "architecture.jpg" => include_bytes!("../public/journal/architecture.jpg"),
        "desk.jpg" => include_bytes!("../public/journal/desk.jpg"),
        "forest.jpg" => include_bytes!("../public/journal/forest.jpg"),
        "coast.jpg" => include_bytes!("../public/journal/coast.jpg"),
        _ => return StatusCode::NOT_FOUND.into_response(),
    };

    ([(header::CONTENT_TYPE, "image/jpeg")], bytes).into_response()
}
