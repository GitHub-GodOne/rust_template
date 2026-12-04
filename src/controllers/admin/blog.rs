#![allow(clippy::missing_errors_doc)]

use chrono::{DateTime, FixedOffset};
use loco_rs::prelude::*;
use sea_orm::{ConnectionTrait, DbBackend, FromQueryResult, PaginatorTrait, Statement};
use serde::{Deserialize, Serialize};

use super::authorize;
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
    pub theme: String,
}

fn appearance(theme: String) -> BlogAppearance {
    let themes = timefold_blog::themes()
        .iter()
        .map(|item| BlogTheme {
            id: item.id.clone(),
            name: item.name.clone(),
            description: item.description.clone(),
        })
        .collect();
    BlogAppearance { theme, themes }
}

#[utoipa::path(get, path = "/api/admin/blog-appearance", tag = "admin-content",
    security(("bearer_auth" = [])), responses((status = 200, body = ApiResponse<BlogAppearance>)))]
pub async fn get_appearance(auth: auth::JWT, State(ctx): State<AppContext>) -> ApiResult<Response> {
    authorize(&ctx, &auth, "system:content_article:list").await?;
    let row = ctx
        .db
        .query_one(Statement::from_string(
            DbBackend::Postgres,
            "SELECT theme FROM blog_preferences WHERE id = 1",
        ))
        .await?
        .ok_or_else(|| ApiError::internal("博客外观设置缺失"))?;
    Ok(responses::ok(appearance(row.try_get("", "theme")?)))
}

#[utoipa::path(put, path = "/api/admin/blog-appearance", tag = "admin-content",
    security(("bearer_auth" = [])), request_body = SaveBlogAppearance,
    responses((status = 200, body = ApiResponse<BlogAppearance>), (status = 400, description = "Unknown theme")))]
pub async fn save_appearance(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Json(params): Json<SaveBlogAppearance>,
) -> ApiResult<Response> {
    authorize(&ctx, &auth, "system:content_article:update").await?;
    if !timefold_blog::themes()
        .iter()
        .any(|item| item.id == params.theme)
    {
        return Err(ApiError::bad_request("未知的博客主题"));
    }
    ctx.db
        .execute(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "INSERT INTO blog_preferences (id, theme) VALUES (1, $1)
         ON CONFLICT (id) DO UPDATE SET theme = EXCLUDED.theme",
            [params.theme.clone().into()],
        ))
        .await?;
    Ok(responses::ok(appearance(params.theme)))
}

#[derive(Deserialize, utoipa::IntoParams, utoipa::ToSchema)]
#[into_params(parameter_in = Query)]
pub struct BlogCommentQuery {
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
         WHERE ($1::text IS NULL OR c.state = $1)
           AND ($2::integer IS NULL OR c.article_id = $2)
           AND ($3::text IS NULL OR strpos(lower(a.title), lower($3)) > 0
                OR strpos(lower(c.author), lower($3)) > 0 OR strpos(lower(c.body), lower($3)) > 0)
         ORDER BY c.id DESC",
        [params.state.into(), params.article_id.into(), keyword.into()])).paginate(&ctx.db, page_size);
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
    pub state: BlogReviewDecision,
}

#[utoipa::path(put, path = "/api/admin/blog-comments/{id}/review", tag = "admin-content",
    security(("bearer_auth" = [])), params(("id" = i64, Path)), request_body = ReviewBlogComment,
    responses((status = 200, body = ApiResponse<EmptyData>),
              (status = 400, description = "Already reviewed with a different decision"),
              (status = 404, description = "Comment not found")))]
pub async fn review_comment(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Path(id): Path<i64>,
    Json(params): Json<ReviewBlogComment>,
) -> ApiResult<Response> {
    authorize(&ctx, &auth, "system:content_article:publish").await?;
    let state = match params.state {
        BlogReviewDecision::Approved => "approved",
        BlogReviewDecision::Rejected => "rejected",
    };
    let result = ctx
        .db
        .execute(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "UPDATE blog_comments SET state = $2 WHERE id = $1 AND state = 'pending'",
            [id.into(), state.into()],
        ))
        .await?;
    if result.rows_affected() == 0 {
        let row = ctx
            .db
            .query_one(Statement::from_sql_and_values(
                DbBackend::Postgres,
                "SELECT state FROM blog_comments WHERE id = $1",
                [id.into()],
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
