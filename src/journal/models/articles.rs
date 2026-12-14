use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgPool};
use std::collections::BTreeMap;

/// Shared publication boundary for the feed, calendar, detail, and comment queries.
pub(super) const VISIBLE: &str = "WITH visible AS (
    SELECT a.*, c.name AS category, c.slug AS category_slug,
           coalesce(a.published_at, a.created_at) AS released,
           to_char(coalesce(a.published_at, a.created_at) AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM-DD') AS day
      FROM content_articles a JOIN content_categories c ON c.id = a.category_id AND c.site_id = a.site_id
     WHERE a.site_id=$1 AND c.enabled AND a.status = 'published' AND coalesce(a.published_at, a.created_at) <= now()
) ";
const FILTER: &str = " WHERE ($2 = '' OR strpos(lower(title || ' ' || coalesce(summary,'') || ' ' || content),lower($2)) > 0)
    AND ($3 = '' OR category_slug = $3) AND ($4 = '' OR left(day,length($4)) = $4)";
const PAGE_SIZE: i64 = 8;

#[derive(Default, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in=Query)]
#[serde(default)]
pub(crate) struct Filters {
    /// 标题、摘要及正文关键词，最多 160 字。
    #[param(required = false)]
    pub q: String,
    /// 本站栏目 slug。
    #[param(required = false)]
    pub category: String,
    /// 上海时间，YYYY、YYYY-MM 或 YYYY-MM-DD。
    #[param(required = false)]
    pub date: String,
    /// 从 1 开始，每页 8 篇。
    #[param(required = false)]
    pub page: i64,
}

#[derive(Serialize, FromRow, utoipa::ToSchema)]
pub(crate) struct Card {
    slug: String,
    title: String,
    summary: Option<String>,
    category: String,
    category_slug: String,
    day: String,
    minutes: i64,
    cover: Option<String>,
    views: i64,
    #[serde(skip)]
    excerpt: String,
}

#[derive(Serialize, FromRow, utoipa::ToSchema)]
pub(crate) struct Category {
    slug: String,
    name: String,
    count: i64,
}

#[derive(Serialize, utoipa::ToSchema)]
pub(crate) struct Journal {
    articles: Vec<Card>,
    featured: Option<Card>,
    categories: Vec<Category>,
    days: BTreeMap<String, i64>,
    total: i64,
    page: i64,
    pages: i64,
    article_count: i64,
    tag_count: usize,
}

pub(crate) async fn journal(db: &PgPool, site_id: i32, filter: Filters) -> sqlx::Result<Journal> {
    let keyword: String = filter.q.trim().chars().take(160).collect();
    let total_sql = format!("{VISIBLE}SELECT count(*) FROM visible{FILTER}");
    let categories_sql = format!("{VISIBLE}SELECT category_slug AS slug, category AS name, count(*) AS count FROM visible GROUP BY 1,2 ORDER BY count DESC, name");
    let days_sql = format!("{VISIBLE}SELECT day, count(*) FROM visible GROUP BY day");
    let (total, categories, days) = tokio::try_join!(
        sqlx::query_scalar::<_, i64>(&total_sql)
            .bind(site_id)
            .bind(&keyword)
            .bind(&filter.category)
            .bind(&filter.date)
            .fetch_one(db),
        sqlx::query_as::<_, Category>(&categories_sql)
            .bind(site_id)
            .fetch_all(db),
        sqlx::query_as::<_, (String, i64)>(&days_sql)
            .bind(site_id)
            .fetch_all(db)
    )?;
    let pages = ((total + PAGE_SIZE - 1) / PAGE_SIZE).max(1);
    let page = filter.page.clamp(1, pages);
    let cards_sql = format!(
        "{VISIBLE}SELECT slug,title,summary,category,category_slug,day,
        greatest(1,(char_length(content)::bigint+479)/480) AS minutes,
        cover_image_url AS cover, coalesce(v.views,0) AS views,
        CASE WHEN coalesce(trim(summary),'')='' THEN left(content,1200) ELSE '' END AS excerpt
        FROM visible LEFT JOIN blog_article_views v ON v.article_id=visible.id {FILTER}
        ORDER BY is_featured DESC, released DESC, id DESC LIMIT {PAGE_SIZE} OFFSET $5"
    );
    let mut articles = sqlx::query_as::<_, Card>(&cards_sql)
        .bind(site_id)
        .bind(&keyword)
        .bind(&filter.category)
        .bind(&filter.date)
        .bind((page - 1) * PAGE_SIZE)
        .fetch_all(db)
        .await?;
    for card in &mut articles {
        if !card.excerpt.is_empty() {
            card.summary = Some(crate::journal::services::markdown::excerpt(
                &card.excerpt,
                &card.title,
            ));
        }
    }
    let featured = (page == 1
        && keyword.is_empty()
        && filter.category.is_empty()
        && filter.date.is_empty()
        && !articles.is_empty())
    .then(|| articles.remove(0));
    Ok(Journal {
        articles,
        featured,
        days: days.into_iter().collect(),
        total,
        page,
        pages,
        article_count: categories.iter().map(|c| c.count).sum(),
        tag_count: categories.len(),
        categories,
    })
}

#[derive(FromRow, Serialize, utoipa::ToSchema)]
pub(crate) struct ArchiveItem {
    pub slug: String,
    pub title: String,
    pub category: String,
    pub day: String,
    pub summary: Option<String>,
    pub released: DateTime<Utc>,
    pub category_slug: String,
}

pub(crate) async fn archive(
    db: &PgPool,
    site_id: i32,
    rss: bool,
) -> sqlx::Result<Vec<ArchiveItem>> {
    let limit = if rss { "LIMIT 30" } else { "" };
    sqlx::query_as(&format!("{VISIBLE}SELECT slug,title,category,category_slug,day,summary,released FROM visible ORDER BY released DESC,id DESC {limit}"))
        .bind(site_id).fetch_all(db).await
}

#[derive(FromRow)]
pub(crate) struct Article {
    pub id: i32,
    pub slug: String,
    pub title: String,
    pub category: String,
    pub day: String,
    pub summary: Option<String>,
    pub content: String,
    pub cover_image_url: Option<String>,
}

pub(crate) async fn article(
    db: &PgPool,
    site_id: i32,
    slug: &str,
) -> sqlx::Result<Option<Article>> {
    sqlx::query_as(&format!("{VISIBLE}SELECT * FROM visible WHERE slug=$2"))
        .bind(site_id)
        .bind(slug)
        .fetch_optional(db)
        .await
}

pub(crate) async fn record_view(db: &PgPool, site_id: i32, id: i32) -> sqlx::Result<()> {
    sqlx::query(&format!("{VISIBLE}INSERT INTO blog_article_views(article_id,views) SELECT id,1 FROM visible WHERE id=$2
        ON CONFLICT(article_id) DO UPDATE SET views=blog_article_views.views+1"))
        .bind(site_id).bind(id).execute(db).await?;
    Ok(())
}

#[cfg(test)]
mod tests;
