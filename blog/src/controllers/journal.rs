use super::{ApiError, Result, Site};
use crate::{
    models::{articles, comments},
    services::markdown,
};
use axum::{
    extract::{ConnectInfo, Path, Query},
    http::{header, HeaderMap, Method, StatusCode},
    Json,
};
use serde_json::{json, Value};
use std::{
    net::SocketAddr,
    time::{Duration, Instant},
};

pub(super) async fn settings(site: Site) -> Result<Json<Value>> {
    let selected: String = sqlx::query_scalar("SELECT theme FROM blog_preferences WHERE id=1")
        .fetch_one(&site.db)
        .await?;
    Ok(Json(json!({"theme":selected})))
}

pub(super) async fn listing(
    site: Site,
    Query(filter): Query<articles::Filters>,
) -> Result<Json<articles::Journal>> {
    Ok(Json(articles::journal(&site.db, filter).await?))
}

pub(super) async fn archive(site: Site) -> Result<Json<Vec<articles::ArchiveItem>>> {
    Ok(Json(articles::archive(&site.db, false).await?))
}

pub(super) async fn detail(
    site: Site,
    Path(slug): Path<String>,
    method: Method,
) -> Result<Json<Value>> {
    let a = articles::article(&site.db, &slug)
        .await?
        .ok_or_else(not_found)?;
    let comments = comments::approved(&site.db, a.id).await?;
    let (body, toc) = markdown::render(&a.content);
    if method == Method::GET {
        if let Err(error) = articles::record_view(&site.db, a.id).await {
            tracing::warn!(%error, article_id=a.id, "could not record blog view");
        }
    }
    Ok(Json(
        json!({"slug":a.slug,"title":a.title,"category":a.category,"day":a.day,
        "summary":a.summary,"minutes":a.content.chars().count().div_ceil(480).max(1),
        "cover":a.cover_image_url,"body":body,"toc":toc,"comments":comments}),
    ))
}

pub(super) async fn submit(
    site: Site,
    Path(slug): Path<String>,
    ConnectInfo(remote): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(input): Json<comments::Submission>,
) -> Result<(StatusCode, Json<Value>)> {
    if let Some(origin) = headers.get(header::ORIGIN) {
        let host = headers.get(header::HOST).and_then(|v| v.to_str().ok());
        let origin = origin.to_str().unwrap_or("");
        let same_host = origin
            .strip_prefix("https://")
            .or_else(|| origin.strip_prefix("http://"))
            .is_some_and(|incoming| Some(incoming) == host);
        if origin != site.origin.origin().ascii_serialization() && !same_host {
            return Err(ApiError(StatusCode::FORBIDDEN, "请求来源无效".into()));
        }
    }
    let author = input.author.trim();
    let message = input.message.trim();
    if !(1..=48).contains(&author.chars().count()) || !(1..=2000).contains(&message.chars().count())
    {
        return Err(ApiError(
            StatusCode::UNPROCESSABLE_ENTITY,
            "请输入昵称（最多 48 字）和留言（最多 2000 字）".into(),
        ));
    }
    {
        let mut recent = site
            .recent_comments
            .lock()
            .unwrap_or_else(|err| err.into_inner());
        recent.retain(|_, t| t.elapsed() < Duration::from_secs(20));
        if recent.contains_key(&remote.ip()) {
            return Err(ApiError(
                StatusCode::TOO_MANY_REQUESTS,
                "请稍后再提交留言".into(),
            ));
        }
        recent.insert(remote.ip(), Instant::now());
    }
    if !comments::submit(&site.db, &slug, author, message).await? {
        return Err(not_found());
    }
    Ok((StatusCode::CREATED, Json(json!({"state":"pending"}))))
}

fn not_found() -> ApiError {
    ApiError(StatusCode::NOT_FOUND, "文章不存在或尚未发布".into())
}
