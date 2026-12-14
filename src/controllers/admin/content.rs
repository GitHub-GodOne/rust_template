#![allow(clippy::missing_errors_doc)]

use super::blog_sites::SiteQuery;
use chrono::offset::Local;
use loco_rs::prelude::*;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, Condition, EntityTrait, IntoActiveModel, PaginatorTrait,
    QueryFilter, QueryOrder, Set,
};
use serde::{Deserialize, Serialize};

use crate::{
    controllers::admin::authorize,
    errors::{ApiError, ApiResult},
    models::_entities::{content_articles, content_categories},
    responses::{self, ApiResponse, EmptyData, PageResponse},
};

const ARTICLE_STATUSES: &[&str] = &["draft", "published", "archived"];

#[derive(Debug, Deserialize, Serialize, utoipa::IntoParams, utoipa::ToSchema)]
#[into_params(parameter_in = Query)]
pub struct ContentCategoryQueryParams {
    /// 博客站点 ID，省略时仅查询默认站点 1。
    pub site_id: Option<i32>,
    pub page: Option<u64>,
    pub page_size: Option<u64>,
    pub keyword: Option<String>,
    pub enabled: Option<bool>,
}

#[derive(Debug, Deserialize, Serialize, utoipa::IntoParams, utoipa::ToSchema)]
#[into_params(parameter_in = Query)]
pub struct ContentArticleQueryParams {
    /// 博客站点 ID，省略时仅查询默认站点 1。
    pub site_id: Option<i32>,
    pub page: Option<u64>,
    pub page_size: Option<u64>,
    pub keyword: Option<String>,
    pub category_id: Option<i32>,
    pub status: Option<String>,
    pub is_featured: Option<bool>,
}

impl ContentCategoryQueryParams {
    #[must_use]
    pub fn page(&self) -> u64 {
        self.page.unwrap_or(1).max(1)
    }

    #[must_use]
    pub fn page_size(&self) -> u64 {
        self.page_size.unwrap_or(10).clamp(1, 100)
    }
}

impl ContentArticleQueryParams {
    #[must_use]
    pub fn page(&self) -> u64 {
        self.page.unwrap_or(1).max(1)
    }

    #[must_use]
    pub fn page_size(&self) -> u64 {
        self.page_size.unwrap_or(10).clamp(1, 100)
    }
}

#[derive(Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct ContentCategoryRecord {
    pub site_id: i32,
    pub id: i32,
    pub name: String,
    pub slug: String,
    pub description: Option<String>,
    pub sort_order: i32,
    pub enabled: bool,
    pub created_by: Option<i32>,
    pub updated_by: Option<i32>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct SaveContentCategoryParams {
    /// 可选。也可在 URL 查询参数指定 site_id，两处同时提供时必须一致。
    pub site_id: Option<i32>,
    pub name: String,
    pub slug: String,
    pub description: Option<String>,
    pub sort_order: Option<i32>,
    pub enabled: Option<bool>,
}

#[derive(Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct ContentArticleRecord {
    pub site_id: i32,
    pub id: i32,
    pub category_id: i32,
    pub title: String,
    pub slug: String,
    pub summary: Option<String>,
    pub content: String,
    pub cover_image_url: Option<String>,
    pub status: String,
    pub is_featured: bool,
    pub published_at: Option<String>,
    pub seo_title: Option<String>,
    pub seo_description: Option<String>,
    pub created_by: Option<i32>,
    pub updated_by: Option<i32>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct SaveContentArticleParams {
    /// 可选。也可在 URL 查询参数指定 site_id，两处同时提供时必须一致。
    pub site_id: Option<i32>,
    pub category_id: i32,
    pub title: String,
    pub slug: String,
    pub summary: Option<String>,
    pub content: String,
    pub cover_image_url: Option<String>,
    pub status: Option<String>,
    pub is_featured: Option<bool>,
    pub published_at: Option<String>,
    pub seo_title: Option<String>,
    pub seo_description: Option<String>,
}

/// 分页查询指定站点的栏目。使用 site_id 指定博客，缺省为 1。
#[utoipa::path(
    get,
    path = "/api/admin/content-categories",
    tag = "admin-content",
    security(("bearer_auth" = [])),
    params(ContentCategoryQueryParams),
    responses((status = 200, body = ApiResponse<PageResponse<ContentCategoryRecord>>))
)]
#[debug_handler]
pub async fn list_categories(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Query(params): Query<ContentCategoryQueryParams>,
) -> ApiResult<Response> {
    authorize(&ctx, &auth, "system:content_category:list").await?;
    let page = params.page();
    let page_size = params.page_size();
    let mut query = content_categories::Entity::find()
        .filter(content_categories::Column::SiteId.eq(params.site_id.unwrap_or(1)))
        .order_by_asc(content_categories::Column::SortOrder)
        .order_by_desc(content_categories::Column::Id);

    if let Some(keyword) = params.keyword.as_deref().filter(|value| !value.is_empty()) {
        query = query.filter(
            Condition::any()
                .add(content_categories::Column::Name.contains(keyword))
                .add(content_categories::Column::Slug.contains(keyword))
                .add(content_categories::Column::Description.contains(keyword)),
        );
    }
    if let Some(enabled) = params.enabled {
        query = query.filter(content_categories::Column::Enabled.eq(enabled));
    }

    let total = query.clone().count(&ctx.db).await?;
    let items = query
        .paginate(&ctx.db, page_size)
        .fetch_page(page - 1)
        .await?
        .into_iter()
        .map(ContentCategoryRecord::from)
        .collect();

    Ok(responses::ok(PageResponse {
        items,
        page,
        page_size,
        total,
    }))
}

/// 读取站内栏目。使用 site_id 指定博客，缺省为 1。
#[utoipa::path(
    get,
    path = "/api/admin/content-categories/{id}",
    tag = "admin-content",
    security(("bearer_auth" = [])),
    params(SiteQuery, ("id" = i32, Path)),
    responses((status = 200, body = ApiResponse<ContentCategoryRecord>))
)]
#[debug_handler]
pub async fn get_category(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Query(site): Query<SiteQuery>,
    Path(id): Path<i32>,
) -> ApiResult<Response> {
    authorize(&ctx, &auth, "system:content_category:list").await?;
    let category = find_category(&ctx, site.id(), id).await?;
    Ok(responses::ok(ContentCategoryRecord::from(category)))
}

/// 创建站内栏目，短链接仅在本站唯一。使用 site_id 指定博客，缺省为 1。
#[utoipa::path(
    post,
    path = "/api/admin/content-categories",
    tag = "admin-content",
    security(("bearer_auth" = [])),
    params(SiteQuery),
    request_body = SaveContentCategoryParams,
    responses((status = 200, body = ApiResponse<ContentCategoryRecord>),
        (status = 400, description = "字段无效、站点不一致或站内短链接重复"),
        (status = 404, description = "指定站点或站内记录不存在"))
)]
#[debug_handler]
pub async fn create_category(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Query(site): Query<SiteQuery>,
    Json(params): Json<SaveContentCategoryParams>,
) -> ApiResult<Response> {
    let actor = authorize(&ctx, &auth, "system:content_category:create").await?;
    let site = site.with_body(params.site_id)?;
    validate_category_params(&params)?;
    if site.id() != 1 {
        let pool = crate::journal::sites::pool(&ctx)?;
        let exists: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM blog_sites WHERE id=$1)")
                .bind(site.id())
                .fetch_one(pool)
                .await
                .map_err(crate::journal::sites::database_error)?;
        if !exists {
            return Err(ApiError::not_found("站点不存在"));
        }
    }
    let category = content_categories::ActiveModel {
        site_id: Set(site.id()),
        name: Set(params.name.trim().to_string()),
        slug: Set(params.slug.trim().to_string()),
        description: Set(trim_optional(params.description)),
        sort_order: Set(params.sort_order.unwrap_or_default()),
        enabled: Set(params.enabled.unwrap_or(true)),
        created_by: Set(Some(actor.id)),
        updated_by: Set(Some(actor.id)),
        ..Default::default()
    }
    .insert(&ctx.db)
    .await
    .map_err(content_write_error)?;

    Ok(responses::ok(ContentCategoryRecord::from(category)))
}

/// 更新站内栏目，不允许跨站迁移。使用 site_id 指定博客，缺省为 1。
#[utoipa::path(
    put,
    path = "/api/admin/content-categories/{id}",
    tag = "admin-content",
    security(("bearer_auth" = [])),
    params(SiteQuery, ("id" = i32, Path)),
    request_body = SaveContentCategoryParams,
    responses((status = 200, body = ApiResponse<ContentCategoryRecord>),
        (status = 400, description = "字段无效、站点不一致或站内短链接重复"),
        (status = 404, description = "指定站点或站内记录不存在"))
)]
#[debug_handler]
pub async fn update_category(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Query(site): Query<SiteQuery>,
    Path(id): Path<i32>,
    Json(params): Json<SaveContentCategoryParams>,
) -> ApiResult<Response> {
    let actor = authorize(&ctx, &auth, "system:content_category:update").await?;
    let site = site.with_body(params.site_id)?;
    validate_category_params(&params)?;
    let category = find_category(&ctx, site.id(), id).await?;
    let mut active = category.into_active_model();
    active.name = Set(params.name.trim().to_string());
    active.slug = Set(params.slug.trim().to_string());
    active.description = Set(trim_optional(params.description));
    active.sort_order = Set(params.sort_order.unwrap_or_default());
    active.enabled = Set(params.enabled.unwrap_or(true));
    active.updated_by = Set(Some(actor.id));
    let category = active.update(&ctx.db).await.map_err(content_write_error)?;

    Ok(responses::ok(ContentCategoryRecord::from(category)))
}

/// 删除没有文章的本站栏目。使用 site_id 指定博客，缺省为 1。
#[utoipa::path(
    delete,
    path = "/api/admin/content-categories/{id}",
    tag = "admin-content",
    security(("bearer_auth" = [])),
    params(SiteQuery, ("id" = i32, Path)),
    responses((status = 200, body = ApiResponse<EmptyData>))
)]
#[debug_handler]
pub async fn delete_category(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Query(site): Query<SiteQuery>,
    Path(id): Path<i32>,
) -> ApiResult<Response> {
    let actor = authorize(&ctx, &auth, "system:content_category:delete").await?;
    let category = find_category(&ctx, site.id(), id).await?;
    let article_count = content_articles::Entity::find()
        .filter(content_articles::Column::CategoryId.eq(id))
        .count(&ctx.db)
        .await?;
    if article_count > 0 {
        return Err(ApiError::bad_request("content category has articles"));
    }

    crate::services::recycle_bin::delete_row(
        &ctx.db,
        crate::services::recycle_bin::Deletion::new(
            "content_categories",
            id,
            &category.name,
            &actor,
        ),
        "content_categories",
        i64::from(id),
        &[],
    )
    .await?;
    Ok(responses::empty())
}

/// 按栏目、状态和关键词查询站内文章。使用 site_id 指定博客，缺省为 1。
#[utoipa::path(
    get,
    path = "/api/admin/content-articles",
    tag = "admin-content",
    security(("bearer_auth" = [])),
    params(ContentArticleQueryParams),
    responses((status = 200, body = ApiResponse<PageResponse<ContentArticleRecord>>))
)]
#[debug_handler]
pub async fn list_articles(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Query(params): Query<ContentArticleQueryParams>,
) -> ApiResult<Response> {
    authorize(&ctx, &auth, "system:content_article:list").await?;
    let page = params.page();
    let page_size = params.page_size();
    let mut query = content_articles::Entity::find()
        .filter(content_articles::Column::SiteId.eq(params.site_id.unwrap_or(1)))
        .order_by_desc(content_articles::Column::Id);

    if let Some(keyword) = params.keyword.as_deref().filter(|value| !value.is_empty()) {
        query = query.filter(
            Condition::any()
                .add(content_articles::Column::Title.contains(keyword))
                .add(content_articles::Column::Slug.contains(keyword))
                .add(content_articles::Column::Summary.contains(keyword)),
        );
    }
    if let Some(category_id) = params.category_id {
        query = query.filter(content_articles::Column::CategoryId.eq(category_id));
    }
    if let Some(status) = params.status.as_deref().filter(|value| !value.is_empty()) {
        validate_status(status)?;
        query = query.filter(content_articles::Column::Status.eq(status));
    }
    if let Some(is_featured) = params.is_featured {
        query = query.filter(content_articles::Column::IsFeatured.eq(is_featured));
    }

    let total = query.clone().count(&ctx.db).await?;
    let items = query
        .paginate(&ctx.db, page_size)
        .fetch_page(page - 1)
        .await?
        .into_iter()
        .map(ContentArticleRecord::from)
        .collect();

    Ok(responses::ok(PageResponse {
        items,
        page,
        page_size,
        total,
    }))
}

/// 读取本站文章，包含 Markdown 源文。使用 site_id 指定博客，缺省为 1。
#[utoipa::path(
    get,
    path = "/api/admin/content-articles/{id}",
    tag = "admin-content",
    security(("bearer_auth" = [])),
    params(SiteQuery, ("id" = i32, Path)),
    responses((status = 200, body = ApiResponse<ContentArticleRecord>))
)]
#[debug_handler]
pub async fn get_article(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Query(site): Query<SiteQuery>,
    Path(id): Path<i32>,
) -> ApiResult<Response> {
    authorize(&ctx, &auth, "system:content_article:list").await?;
    let article = find_article(&ctx, site.id(), id).await?;
    Ok(responses::ok(ContentArticleRecord::from(article)))
}

/// 新建本站文章，栏目必须属于同一站点。使用 site_id 指定博客，缺省为 1。
#[utoipa::path(
    post,
    path = "/api/admin/content-articles",
    tag = "admin-content",
    security(("bearer_auth" = [])),
    params(SiteQuery),
    request_body = SaveContentArticleParams,
    responses((status = 200, body = ApiResponse<ContentArticleRecord>),
        (status = 400, description = "字段无效、站点不一致或站内短链接重复"),
        (status = 404, description = "指定站点或站内记录不存在"))
)]
#[debug_handler]
pub async fn create_article(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Query(site): Query<SiteQuery>,
    Json(params): Json<SaveContentArticleParams>,
) -> ApiResult<Response> {
    let actor = authorize(&ctx, &auth, "system:content_article:create").await?;
    let site = site.with_body(params.site_id)?;
    validate_article_params(&ctx, site.id(), &params).await?;
    let status = params
        .status
        .as_deref()
        .unwrap_or("draft")
        .trim()
        .to_string();
    let article = content_articles::ActiveModel {
        site_id: Set(site.id()),
        category_id: Set(params.category_id),
        title: Set(params.title.trim().to_string()),
        slug: Set(params.slug.trim().to_string()),
        summary: Set(trim_optional(params.summary)),
        content: Set(params.content),
        cover_image_url: Set(trim_optional(params.cover_image_url)),
        status: Set(status),
        is_featured: Set(params.is_featured.unwrap_or(false)),
        published_at: Set(parse_optional_datetime(params.published_at)?),
        seo_title: Set(trim_optional(params.seo_title)),
        seo_description: Set(trim_optional(params.seo_description)),
        created_by: Set(Some(actor.id)),
        updated_by: Set(Some(actor.id)),
        ..Default::default()
    }
    .insert(&ctx.db)
    .await
    .map_err(content_write_error)?;

    Ok(responses::ok(ContentArticleRecord::from(article)))
}

/// 更新本站文章及其栏目。使用 site_id 指定博客，缺省为 1。
#[utoipa::path(
    put,
    path = "/api/admin/content-articles/{id}",
    tag = "admin-content",
    security(("bearer_auth" = [])),
    params(SiteQuery, ("id" = i32, Path)),
    request_body = SaveContentArticleParams,
    responses((status = 200, body = ApiResponse<ContentArticleRecord>),
        (status = 400, description = "字段无效、站点不一致或站内短链接重复"),
        (status = 404, description = "指定站点或站内记录不存在"))
)]
#[debug_handler]
pub async fn update_article(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Query(site): Query<SiteQuery>,
    Path(id): Path<i32>,
    Json(params): Json<SaveContentArticleParams>,
) -> ApiResult<Response> {
    let actor = authorize(&ctx, &auth, "system:content_article:update").await?;
    let site = site.with_body(params.site_id)?;
    validate_article_params(&ctx, site.id(), &params).await?;
    let article = find_article(&ctx, site.id(), id).await?;
    let mut active = article.into_active_model();
    active.category_id = Set(params.category_id);
    active.title = Set(params.title.trim().to_string());
    active.slug = Set(params.slug.trim().to_string());
    active.summary = Set(trim_optional(params.summary));
    active.content = Set(params.content);
    active.cover_image_url = Set(trim_optional(params.cover_image_url));
    active.status = Set(params
        .status
        .as_deref()
        .unwrap_or("draft")
        .trim()
        .to_string());
    active.is_featured = Set(params.is_featured.unwrap_or(false));
    active.published_at = Set(parse_optional_datetime(params.published_at)?);
    active.seo_title = Set(trim_optional(params.seo_title));
    active.seo_description = Set(trim_optional(params.seo_description));
    active.updated_by = Set(Some(actor.id));
    let article = active.update(&ctx.db).await.map_err(content_write_error)?;

    Ok(responses::ok(ContentArticleRecord::from(article)))
}

/// 发布本站文章。使用 site_id 指定博客，缺省为 1。
#[utoipa::path(
    post,
    path = "/api/admin/content-articles/{id}/publish",
    tag = "admin-content",
    security(("bearer_auth" = [])),
    params(SiteQuery, ("id" = i32, Path)),
    responses((status = 200, body = ApiResponse<ContentArticleRecord>))
)]
#[debug_handler]
pub async fn publish_article(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Query(site): Query<SiteQuery>,
    Path(id): Path<i32>,
) -> ApiResult<Response> {
    let actor = authorize(&ctx, &auth, "system:content_article:publish").await?;
    let article = find_article(&ctx, site.id(), id).await?;
    let mut active = article.into_active_model();
    active.status = Set("published".to_string());
    active.published_at = Set(Some(Local::now().into()));
    active.updated_by = Set(Some(actor.id));
    let article = active.update(&ctx.db).await?;

    Ok(responses::ok(ContentArticleRecord::from(article)))
}

/// 归档本站文章。使用 site_id 指定博客，缺省为 1。
#[utoipa::path(
    post,
    path = "/api/admin/content-articles/{id}/archive",
    tag = "admin-content",
    security(("bearer_auth" = [])),
    params(SiteQuery, ("id" = i32, Path)),
    responses((status = 200, body = ApiResponse<ContentArticleRecord>))
)]
#[debug_handler]
pub async fn archive_article(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Query(site): Query<SiteQuery>,
    Path(id): Path<i32>,
) -> ApiResult<Response> {
    let actor = authorize(&ctx, &auth, "system:content_article:update").await?;
    let article = find_article(&ctx, site.id(), id).await?;
    let mut active = article.into_active_model();
    active.status = Set("archived".to_string());
    active.updated_by = Set(Some(actor.id));
    let article = active.update(&ctx.db).await?;

    Ok(responses::ok(ContentArticleRecord::from(article)))
}

/// 删除本站文章并写入回收站。使用 site_id 指定博客，缺省为 1。
#[utoipa::path(
    delete,
    path = "/api/admin/content-articles/{id}",
    tag = "admin-content",
    security(("bearer_auth" = [])),
    params(SiteQuery, ("id" = i32, Path)),
    responses((status = 200, body = ApiResponse<EmptyData>))
)]
#[debug_handler]
pub async fn delete_article(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Query(site): Query<SiteQuery>,
    Path(id): Path<i32>,
) -> ApiResult<Response> {
    let actor = authorize(&ctx, &auth, "system:content_article:delete").await?;
    let article = find_article(&ctx, site.id(), id).await?;
    crate::services::recycle_bin::delete_row(
        &ctx.db,
        crate::services::recycle_bin::Deletion::new("content_articles", id, &article.title, &actor),
        "content_articles",
        i64::from(id),
        &[],
    )
    .await?;
    Ok(responses::empty())
}

async fn find_category(
    ctx: &AppContext,
    site_id: i32,
    id: i32,
) -> ApiResult<content_categories::Model> {
    content_categories::Entity::find_by_id(id)
        .filter(content_categories::Column::SiteId.eq(site_id))
        .one(&ctx.db)
        .await?
        .ok_or_else(|| ApiError::not_found("本站栏目不存在"))
}

async fn find_article(
    ctx: &AppContext,
    site_id: i32,
    id: i32,
) -> ApiResult<content_articles::Model> {
    content_articles::Entity::find_by_id(id)
        .filter(content_articles::Column::SiteId.eq(site_id))
        .one(&ctx.db)
        .await?
        .ok_or_else(|| ApiError::not_found("本站文章不存在"))
}

fn content_write_error(error: sea_orm::DbErr) -> ApiError {
    match error.sql_err() {
        Some(sea_orm::SqlErr::UniqueConstraintViolation(_)) => {
            ApiError::bad_request("当前博客已使用该短链接，请更换 Slug")
                .with_code("BLOG_SLUG_EXISTS")
        }
        Some(sea_orm::SqlErr::ForeignKeyConstraintViolation(_)) => {
            ApiError::bad_request("博客站点或栏目已变更，请刷新后重试")
        }
        _ => error.into(),
    }
}

fn validate_category_params(params: &SaveContentCategoryParams) -> ApiResult<()> {
    require_non_empty("name", &params.name)?;
    validate_slug(&params.slug)
}

async fn validate_article_params(
    ctx: &AppContext,
    site_id: i32,
    params: &SaveContentArticleParams,
) -> ApiResult<()> {
    find_category(ctx, site_id, params.category_id).await?;
    require_non_empty("title", &params.title)?;
    require_non_empty("content", &params.content)?;
    validate_slug(&params.slug)?;
    validate_status(params.status.as_deref().unwrap_or("draft"))?;
    parse_optional_datetime(params.published_at.clone()).map(|_| ())
}

fn require_non_empty(field: &str, value: &str) -> ApiResult<()> {
    if value.trim().is_empty() {
        return Err(ApiError::bad_request(format!("{field} is required")));
    }
    Ok(())
}

fn validate_slug(slug: &str) -> ApiResult<()> {
    let slug = slug.trim();
    if slug.is_empty() {
        return Err(ApiError::bad_request("slug is required"));
    }
    if !slug
        .chars()
        .all(|value| value.is_ascii_lowercase() || value.is_ascii_digit() || value == '-')
    {
        return Err(ApiError::bad_request(
            "slug only supports lowercase letters, numbers and hyphens",
        ));
    }
    Ok(())
}

fn validate_status(status: &str) -> ApiResult<()> {
    let value = status.trim();
    if ARTICLE_STATUSES.contains(&value) {
        return Ok(());
    }
    Err(ApiError::bad_request("unsupported content article status"))
}

fn trim_optional(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn parse_optional_datetime(
    value: Option<String>,
) -> ApiResult<Option<chrono::DateTime<chrono::FixedOffset>>> {
    value
        .and_then(|value| trim_optional(Some(value)))
        .as_deref()
        .map(chrono::DateTime::parse_from_rfc3339)
        .transpose()
        .map_err(|_| ApiError::bad_request("datetime must be RFC3339"))
}

impl From<content_categories::Model> for ContentCategoryRecord {
    fn from(category: content_categories::Model) -> Self {
        Self {
            id: category.id,
            site_id: category.site_id,
            name: category.name,
            slug: category.slug,
            description: category.description,
            sort_order: category.sort_order,
            enabled: category.enabled,
            created_by: category.created_by,
            updated_by: category.updated_by,
            created_at: category.created_at.to_rfc3339(),
            updated_at: category.updated_at.to_rfc3339(),
        }
    }
}

impl From<content_articles::Model> for ContentArticleRecord {
    fn from(article: content_articles::Model) -> Self {
        Self {
            id: article.id,
            site_id: article.site_id,
            category_id: article.category_id,
            title: article.title,
            slug: article.slug,
            summary: article.summary,
            content: article.content,
            cover_image_url: article.cover_image_url,
            status: article.status,
            is_featured: article.is_featured,
            published_at: article.published_at.map(|value| value.to_rfc3339()),
            seo_title: article.seo_title,
            seo_description: article.seo_description,
            created_by: article.created_by,
            updated_by: article.updated_by,
            created_at: article.created_at.to_rfc3339(),
            updated_at: article.updated_at.to_rfc3339(),
        }
    }
}
