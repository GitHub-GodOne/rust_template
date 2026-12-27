//! Guest attachments are private message data, never public library URLs.
use super::super::{file_manager as fm, uploads};
use super::*;
use axum::{
    extract::Multipart,
    http::{header, HeaderMap, HeaderValue},
    response::IntoResponse,
    Extension,
};

// Reserve until the upload has been stored, including slow object storage writes.
static IN_FLIGHT: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(4);
pub(super) fn upload_slot() -> ApiResult<tokio::sync::SemaphorePermit<'static>> {
    IN_FLIGHT
        .try_acquire()
        .map_err(|_| ApiError::bad_request("上传繁忙，请稍后重试"))
}

pub(super) async fn receive(
    ctx: &AppContext,
    headers: &HeaderMap,
    mut form: Multipart,
    limit: i64,
) -> ApiResult<(String, Vec<u8>)> {
    require(headers.get("x-public-space").is_some_and(|v| v == "1"))?;
    let max = crate::models::system_settings::upload_limit_bytes(&ctx.db)
        .await?
        .min(limit);
    let field = form
        .next_field()
        .await
        .map_err(|_| ApiError::bad_request("无法读取上传内容"))?
        .filter(|part| part.name() == Some("file"))
        .ok_or_else(|| ApiError::bad_request("请选择文件"))?;
    let name = uploads::validate_local_filename(field.file_name().unwrap_or_default())?.to_owned();
    if name.starts_with('.') {
        return Err(ApiError::bad_request("不支持隐藏文件"));
    }
    uploads::ensure_allowed_extension(&ctx.db, uploads::file_extension(&name).as_deref()).await?;
    let bytes = uploads::read_upload_field(field, max).await?;
    Ok((name, bytes))
}

fn media_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some("image/webp")
    } else if bytes.starts_with(b"BM") && bytes.len() >= 54 {
        Some("image/bmp")
    } else {
        None
    }
}

fn classify(p: Permissions, name: &str, bytes: &[u8]) -> ApiResult<&'static str> {
    let expected = mime_guess::from_path(name).first_or_octet_stream();
    if let Some(mime) = media_type(bytes) {
        require(p.chat_images)?;
        if expected.essence_str() != mime {
            return Err(ApiError::bad_request("图片内容与格式不符"));
        }
        Ok(mime)
    } else {
        require(p.chat_files)?;
        if expected.type_().as_str() == "image" {
            return Err(ApiError::bad_request(
                "请上传 PNG、JPEG、GIF、WebP 或 BMP 图片",
            ));
        }
        Ok("application/octet-stream")
    }
}

#[utoipa::path(post,path="/public/spaces/{slug}/attachments",tag="public-spaces",
    params(("slug"=String,Path),("X-Public-Space"=String,Header,description="1")),
    request_body(content=String,content_type="multipart/form-data",description="file，单个附件不超过系统限制或 16 MiB"),
    responses((status=200,description="按图片、文件两项授权检查后发布新消息")))]
pub async fn attach(
    State(ctx): State<AppContext>,
    bound: Option<Extension<ports::Bound>>,
    Path(slug): Path<String>,
    headers: HeaderMap,
    form: Multipart,
) -> ApiResult<Response> {
    let row = access::resolve(&ctx, &slug, bound).await?;
    if row.kind != "chat" {
        return Err(missing());
    }
    let guest = access::current(&ctx, &row, &headers, true)?;
    require(row.permissions.chat_images || row.permissions.chat_files)?;
    let _slot = upload_slot()?;
    let (name, bytes) = receive(&ctx, &headers, form, 16 * 1024 * 1024).await?;
    let mime = classify(row.permissions, &name, &bytes)?;
    access::publish(&ctx, &row, guest, &name, Some((mime, bytes))).await
}

#[utoipa::path(get,path="/public/spaces/{slug}/attachments/{id}",tag="public-spaces",
    params(("slug"=String,Path),("id"=i32,Path)),responses((status=200,description="仅本群访客可读取的消息附件")))]
pub async fn attachment(
    State(ctx): State<AppContext>,
    bound: Option<Extension<ports::Bound>>,
    Path((slug, id)): Path<(String, i32)>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let row = access::resolve(&ctx, &slug, bound).await?;
    if row.kind != "chat" {
        return Err(missing());
    }
    access::current(&ctx, &row, &headers, false)?;
    let (name,mime,body)=sqlx::query_as::<_,(String,String,Vec<u8>)>("SELECT m.file_name,a.media_type,a.body FROM public_space_messages m JOIN public_space_attachments a ON m.id=a.message_id WHERE m.space_id=$1 AND m.id=$2")
        .bind(row.id).bind(id).fetch_optional(pool(&ctx)?).await.map_err(db_error)?.ok_or_else(missing)?;
    let mode = if mime.starts_with("image/") {
        fm::FileDisposition::Inline
    } else {
        fm::FileDisposition::Attachment
    };
    let mut response = body.into_response();
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(&mime).map_err(|_| missing())?,
    );
    headers.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&fm::content_disposition(mode, &name)).map_err(|_| missing())?,
    );
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("default-src 'none'; sandbox"),
    );
    Ok(access::private(response))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn independent_guests_permissions_and_type_checks() {
        let images = Permissions {
            chat_images: true,
            ..Default::default()
        };
        let files = Permissions {
            chat_files: true,
            ..Default::default()
        };
        let png = b"\x89PNG\r\n\x1a\n";
        assert!(classify(Permissions::default(), "a.txt", b"text").is_err());
        assert!(classify(images, "a.png", png).is_ok());
        assert!(classify(images, "a.png", b"text").is_err());
        assert!(classify(images, "a.txt", b"text").is_err());
        assert!(classify(files, "a.txt", png).is_err());
        assert!(classify(files, "a.png", png).is_err());
        assert!(classify(files, "a.txt", b"text").is_ok());
    }
}
