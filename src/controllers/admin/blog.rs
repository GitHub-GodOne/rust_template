#![allow(clippy::missing_errors_doc)]

use chrono::{DateTime, FixedOffset};
use loco_rs::prelude::*;
use sea_orm::{ConnectionTrait, DbBackend, FromQueryResult, PaginatorTrait, Statement};
use serde::{Deserialize, Serialize};

use super::{authorize, blog_sites::SiteQuery};
use crate::{
    errors::{ApiError, ApiResult},
    responses::{self, ApiResponse, EmptyData, PageResponse},
};

#[derive(Serialize, utoipa::ToSchema)]
pub struct BlogTheme {
    pub id: String,
    pub name: String,
    pub description: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct BlogAppearance {
    pub theme: String,
    pub themes: Vec<BlogTheme>,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct SaveBlogAppearance {
    /// 可选。也可在 URL 查询参数指定 site_id，两处同时提供时必须一致。
    pub site_id: Option<i32>,
    pub theme: String,
}

fn appearance(theme: String) -> BlogAppearance {
    let themes = crate::journal::themes()
        .iter()
        .map(|item| BlogTheme {
            id: item.id.clone(),
            name: item.name.clone(),
            description: item.description.clone(),
        })
        .collect();
    BlogAppearance { theme, themes }
}

/// 获取指定博客当前主题和可选主题清单。
#[utoipa::path(get, params(SiteQuery),path = "/api/admin/blog-appearance", tag = "admin-content",
    security(("bearer_auth" = [])), responses((status = 200, body = ApiResponse<BlogAppearance>)))]
pub async fn get_appearance(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Query(site): Query<SiteQuery>,
) -> ApiResult<Response> {
    authorize(&ctx, &auth, "system:content_article:list").await?;
    let row = ctx
        .db
        .query_one(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT theme FROM blog_sites WHERE id = $1",
            [site.id().into()],
        ))
        .await?
        .ok_or_else(|| ApiError::not_found("博客站点不存在"))?;
    Ok(responses::ok(appearance(row.try_get("", "theme")?)))
}

/// 修改当前站点主题，刷新博客即可查看。
#[utoipa::path(put, params(SiteQuery),path = "/api/admin/blog-appearance", tag = "admin-content",
    security(("bearer_auth" = [])), request_body = SaveBlogAppearance,
    responses((status = 200, body = ApiResponse<BlogAppearance>), (status = 400, description = "Unknown theme")))]
pub async fn save_appearance(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Query(site): Query<SiteQuery>,
    Json(params): Json<SaveBlogAppearance>,
) -> ApiResult<Response> {
    authorize(&ctx, &auth, "system:content_article:update").await?;
    let site = site.with_body(params.site_id)?;
    if !crate::journal::themes()
        .iter()
        .any(|item| item.id == params.theme)
    {
        return Err(ApiError::bad_request("未知的博客主题"));
    }
    let changed = ctx
        .db
        .execute(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "UPDATE blog_sites SET theme=$1 WHERE id=$2",
            [params.theme.clone().into(), site.id().into()],
        ))
        .await?;
    if changed.rows_affected() == 0 {
        return Err(ApiError::not_found("博客站点不存在"));
    }
    Ok(responses::ok(appearance(params.theme)))
}

#[derive(Deserialize, utoipa::IntoParams, utoipa::ToSchema)]
#[into_params(parameter_in = Query)]
pub struct BlogCommentQuery {
    /// 当前博客站点 ID，默认 1。
    pub site_id: Option<i32>,
    pub page: Option<u32>,
    pub page_size: Option<u32>,
    /// pending, approved or rejected. Omit to list every state.
    pub state: Option<String>,
    pub article_id: Option<i32>,
    /// Match literal text in the article title, author or body.
    pub keyword: Option<String>,
}

#[derive(Serialize, FromQueryResult, utoipa::ToSchema)]
pub struct BlogComment {
    /// Decimal bigint, serialized as text to retain precision in browsers.
    pub id: String,
    pub article_id: i32,
    pub article_title: String,
    pub author: String,
    pub body: String,
    pub state: String,
    pub created_at: DateTime<FixedOffset>,
}

/// 仅查看本站文章的评论，可按文章、关键词和审核状态筛选。
#[utoipa::path(get, path = "/api/admin/blog-comments", tag = "admin-content",
    security(("bearer_auth" = [])), params(BlogCommentQuery),
    responses((status = 200, body = ApiResponse<PageResponse<BlogComment>>)))]
pub async fn list_comments(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Query(params): Query<BlogCommentQuery>,
) -> ApiResult<Response> {
    authorize(&ctx, &auth, "system:content_article:list").await?;
    if !matches!(
        params.state.as_deref(),
        None | Some("pending" | "approved" | "rejected")
    ) {
        return Err(ApiError::bad_request("未知的评论状态"));
    }
    let page_size = u64::from(params.page_size.unwrap_or(10).clamp(1, 100));
    let keyword = params
        .keyword
        .as_deref()
        .map(str::trim)
        .filter(|key| !key.is_empty());
    let pages = BlogComment::find_by_statement(Statement::from_sql_and_values(DbBackend::Postgres,
        "SELECT c.id::text AS id, c.article_id, a.title AS article_title, c.author, c.body, c.state, c.created_at
         FROM blog_comments c JOIN content_articles a ON a.id = c.article_id
         WHERE a.site_id=$4 AND ($1::text IS NULL OR c.state = $1)
           AND ($2::integer IS NULL OR c.article_id = $2)
           AND ($3::text IS NULL OR strpos(lower(a.title), lower($3)) > 0
                OR strpos(lower(c.author), lower($3)) > 0 OR strpos(lower(c.body), lower($3)) > 0)
         ORDER BY c.id DESC",
        [params.state.into(), params.article_id.into(), keyword.into(),params.site_id.unwrap_or(1).into()])).paginate(&ctx.db, page_size);
    let total = pages.num_items().await?;
    let page = u64::from(params.page.unwrap_or(1)).clamp(1, total.div_ceil(page_size).max(1));
    Ok(responses::ok(PageResponse {
        items: pages.fetch_page(page - 1).await?,
        page,
        page_size,
        total,
    }))
}

#[derive(Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum BlogReviewDecision {
    Approved,
    Rejected,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct ReviewBlogComment {
    /// 可选。也可在 URL 查询参数指定 site_id，两处同时提供时必须一致。
    pub site_id: Option<i32>,
    pub state: BlogReviewDecision,
}

/// 审核本站待审留言，不能通过其他站点的评论 ID 审核。
#[utoipa::path(put, path = "/api/admin/blog-comments/{id}/review", tag = "admin-content",
    security(("bearer_auth" = [])), params(SiteQuery, ("id" = i64, Path)), request_body = ReviewBlogComment,
    responses((status = 200, body = ApiResponse<EmptyData>),
              (status = 400, description = "Already reviewed with a different decision"),
              (status = 404, description = "Comment not found")))]
pub async fn review_comment(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Query(site): Query<SiteQuery>,
    Path(id): Path<i64>,
    Json(params): Json<ReviewBlogComment>,
) -> ApiResult<Response> {
    authorize(&ctx, &auth, "system:content_article:publish").await?;
    let site = site.with_body(params.site_id)?;
    let state = match params.state {
        BlogReviewDecision::Approved => "approved",
        BlogReviewDecision::Rejected => "rejected",
    };
    let result = ctx
        .db
        .execute(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "UPDATE blog_comments SET state = $2 WHERE id = $1 AND state = 'pending' AND article_id IN (SELECT id FROM content_articles WHERE site_id=$3)",
            [id.into(), state.into(), site.id().into()],
        ))
        .await?;
    if result.rows_affected() == 0 {
        let row = ctx
            .db
            .query_one(Statement::from_sql_and_values(
                DbBackend::Postgres,
                "SELECT state FROM blog_comments WHERE id = $1 AND article_id IN (SELECT id FROM content_articles WHERE site_id=$2)",
                [id.into(),site.id().into()],
            ))
            .await?
            .ok_or_else(|| ApiError::not_found("评论不存在"))?;
        if row.try_get::<String>("", "state")? != state {
            return Err(ApiError::bad_request("该评论已有其他审核结果")
                .with_code("COMMENT_ALREADY_REVIEWED"));
        }
    }
    Ok(responses::empty())
}
