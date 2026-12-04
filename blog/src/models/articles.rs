use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgPool};
use std::collections::BTreeMap;

/// Shared publication boundary for the feed, calendar, detail, and comment queries.
pub(super) const VISIBLE: &str = "WITH visible AS (
    SELECT a.*, c.name AS category, c.slug AS category_slug,
           coalesce(a.published_at, a.created_at) AS released,
           to_char(coalesce(a.published_at, a.created_at) AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM-DD') AS day
      FROM content_articles a JOIN content_categories c ON c.id = a.category_id
     WHERE c.enabled AND a.status = 'published' AND coalesce(a.published_at, a.created_at) <= now()
) ";
const FILTER: &str = " WHERE ($1 = '' OR strpos(lower(title || ' ' || coalesce(summary,'') || ' ' || content),lower($1)) > 0)
    AND ($2 = '' OR category_slug = $2) AND ($3 = '' OR left(day,length($3)) = $3)";
const PAGE_SIZE: i64 = 8;

#[derive(Default, Deserialize)]
#[serde(default)]
pub(crate) struct Filters {
    pub q: String,
    pub category: String,
    pub date: String,
    pub page: i64,
}

#[derive(Serialize, FromRow)]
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

#[derive(Serialize, FromRow)]
pub(crate) struct Category {
    slug: String,
    name: String,
    count: i64,
}

#[derive(Serialize)]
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

pub(crate) async fn journal(db: &PgPool, filter: Filters) -> sqlx::Result<Journal> {
    let keyword: String = filter.q.trim().chars().take(160).collect();
    let total_sql = format!("{VISIBLE}SELECT count(*) FROM visible{FILTER}");
    let categories_sql = format!("{VISIBLE}SELECT category_slug AS slug, category AS name, count(*) AS count FROM visible GROUP BY 1,2 ORDER BY count DESC, name");
    let days_sql = format!("{VISIBLE}SELECT day, count(*) FROM visible GROUP BY day");
    let (total, categories, days) = tokio::try_join!(
        sqlx::query_scalar::<_, i64>(&total_sql)
            .bind(&keyword)
            .bind(&filter.category)
            .bind(&filter.date)
            .fetch_one(db),
        sqlx::query_as::<_, Category>(&categories_sql).fetch_all(db),
        sqlx::query_as::<_, (String, i64)>(&days_sql).fetch_all(db)
    )?;
    let pages = ((total + PAGE_SIZE - 1) / PAGE_SIZE).max(1);
    let page = filter.page.clamp(1, pages);
    let cards_sql = format!(
        "{VISIBLE}SELECT slug,title,summary,category,category_slug,day,
        greatest(1,(char_length(content)::bigint+479)/480) AS minutes,
        cover_image_url AS cover, coalesce(v.views,0) AS views,
        CASE WHEN coalesce(trim(summary),'')='' THEN left(content,1200) ELSE '' END AS excerpt
        FROM visible LEFT JOIN blog_article_views v ON v.article_id=visible.id {FILTER}
        ORDER BY is_featured DESC, released DESC, id DESC LIMIT {PAGE_SIZE} OFFSET $4"
    );
    let mut articles = sqlx::query_as::<_, Card>(&cards_sql)
        .bind(&keyword)
        .bind(&filter.category)
        .bind(&filter.date)
        .bind((page - 1) * PAGE_SIZE)
        .fetch_all(db)
        .await?;
    for card in &mut articles {
        if !card.excerpt.is_empty() {
            card.summary = Some(crate::services::markdown::excerpt(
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

#[derive(FromRow, Serialize)]
pub(crate) struct ArchiveItem {
    pub slug: String,
    pub title: String,
    pub category: String,
    pub day: String,
    pub summary: Option<String>,
    pub released: DateTime<Utc>,
    pub category_slug: String,
}

pub(crate) async fn archive(db: &PgPool, rss: bool) -> sqlx::Result<Vec<ArchiveItem>> {
    let limit = if rss { "LIMIT 30" } else { "" };
    sqlx::query_as(&format!("{VISIBLE}SELECT slug,title,category,category_slug,day,summary,released FROM visible ORDER BY released DESC,id DESC {limit}"))
        .fetch_all(db).await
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

pub(crate) async fn article(db: &PgPool, slug: &str) -> sqlx::Result<Option<Article>> {
    sqlx::query_as(&format!("{VISIBLE}SELECT * FROM visible WHERE slug=$1"))
        .bind(slug)
        .fetch_optional(db)
        .await
}

pub(crate) async fn record_view(db: &PgPool, id: i32) -> sqlx::Result<()> {
    sqlx::query(&format!("{VISIBLE}INSERT INTO blog_article_views(article_id,views) SELECT id,1 FROM visible WHERE id=$1
        ON CONFLICT(article_id) DO UPDATE SET views=blog_article_views.views+1"))
        .bind(id).execute(db).await?;
    Ok(())
}

#[cfg(test)]
mod tests;
