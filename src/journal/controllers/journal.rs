use super::{ApiError, Result, Site};
use crate::journal::{
    models::{articles, comments},
    services::markdown,
};
use axum::{
    extract::{ConnectInfo, Path, Query},
    http::{header, HeaderMap, Method, StatusCode},
    Json,
};
use serde::Serialize;
use std::{
    net::SocketAddr,
    time::{Duration, Instant},
};

#[derive(Serialize, utoipa::ToSchema)]
pub(crate) struct SiteInfo {
    name: String,
    theme: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub(crate) struct ArticleDetail {
    slug: String,
    title: String,
    category: String,
    day: String,
    summary: Option<String>,
    minutes: usize,
    cover: Option<String>,
    /// 已过滤危险标签的正文 HTML。
    body: String,
    toc: Vec<String>,
    comments: Vec<comments::Comment>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub(crate) struct PendingComment {
    state: String,
}

/// 返回请求端口所属站点的名称和主题。公开接口使用博客地址，无需后台令牌。
#[utoipa::path(get,path="/api/site",tag="blog-public",responses((status=200,body=SiteInfo)))]
pub(crate) async fn settings(site: Site) -> Result<Json<SiteInfo>> {
    let (name, theme) = sqlx::query_as("SELECT name,theme FROM blog_sites WHERE id=$1")
        .bind(site.id)
        .fetch_one(&site.db)
        .await?;
    Ok(Json(SiteInfo { name, theme }))
}

/// 本站已发布的文章、精选文章、栏目和日历统计。公开站点由监听端口决定。
#[utoipa::path(get,path="/api/journal",tag="blog-public",params(articles::Filters),responses((status=200,body=articles::Journal)))]
pub(crate) async fn listing(
    site: Site,
    Query(filter): Query<articles::Filters>,
) -> Result<Json<articles::Journal>> {
    Ok(Json(articles::journal(&site.db, site.id, filter).await?))
}

/// 按发布时间倒序返回本站可见文章。
#[utoipa::path(get,path="/api/archive",tag="blog-public",responses((status=200,body=Vec<articles::ArchiveItem>)))]
pub(crate) async fn archive(site: Site) -> Result<Json<Vec<articles::ArchiveItem>>> {
    Ok(Json(articles::archive(&site.db, site.id, false).await?))
}

/// 获取本站文章正文、目录和已审核评论。GET 增加阅读量。
#[utoipa::path(get,path="/api/articles/{slug}",tag="blog-public",params(("slug"=String,Path,description="当前站点的文章短链接")),responses((status=200,body=ArticleDetail),(status=404,description="本站没有此文章或尚未发布")))]
pub(crate) async fn detail(
    site: Site,
    Path(slug): Path<String>,
    method: Method,
) -> Result<Json<ArticleDetail>> {
    let a = articles::article(&site.db, site.id, &slug)
        .await?
        .ok_or_else(not_found)?;
    let comments = comments::approved(&site.db, site.id, a.id).await?;
    let (body, toc) = markdown::render(&a.content);
    if method == Method::GET {
        if let Err(error) = articles::record_view(&site.db, site.id, a.id).await {
            tracing::warn!(%error, article_id=a.id, "could not record blog view");
        }
    }
    Ok(Json(ArticleDetail {
        slug: a.slug,
        title: a.title,
        category: a.category,
        day: a.day,
        summary: a.summary,
        minutes: a.content.chars().count().div_ceil(480).max(1),
        cover: a.cover_image_url,
        body,
        toc,
        comments,
    }))
}

/// 提交本站文章留言，审核通过后公开。每站每 IP 间隔 20 秒。
#[utoipa::path(post,path="/api/articles/{slug}/comments",tag="blog-public",params(("slug"=String,Path)), request_body=comments::Submission,
    responses((status=201,body=PendingComment),(status=403,description="来源无效"),(status=404,description="本站文章不可见"),(status=422,description="昵称 1–48 字，留言 1–2000 字"),(status=429,description="请稍后重试")))]
pub(crate) async fn submit(
    site: Site,
    Path(slug): Path<String>,
    ConnectInfo(remote): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(input): Json<comments::Submission>,
) -> Result<(StatusCode, Json<PendingComment>)> {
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
    if !comments::submit(&site.db, site.id, &slug, author, message).await? {
        return Err(not_found());
    }
    Ok((
        StatusCode::CREATED,
        Json(PendingComment {
            state: "pending".into(),
        }),
    ))
}

fn not_found() -> ApiError {
    ApiError(StatusCode::NOT_FOUND, "文章不存在或尚未发布".into())
}
