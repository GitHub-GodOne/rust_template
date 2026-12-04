use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{FromRow, PgPool};
use std::collections::HashMap;

/// Every public query, including navigation and comment submission, shares these visibility rules.
pub const VISIBLE: &str = "WITH visible AS (
 SELECT a.*, c.name AS category, c.slug AS category_slug,
 COALESCE(a.published_at,a.created_at) AS released,
 to_char(COALESCE(a.published_at,a.created_at) AT TIME ZONE 'Asia/Shanghai','YYYY-MM-DD') AS day
 FROM content_articles a JOIN content_categories c ON c.id=a.category_id
 WHERE c.enabled AND a.status='published' AND COALESCE(a.published_at,a.created_at)<=now()
) ";
pub const PAGE_SIZE: i64 = 8;
const FILTER: &str =
    " WHERE ($1='' OR strpos(lower(title||' '||coalesce(summary,'')||' '||content),lower($1))>0)
 AND ($2='' OR category_slug=$2) AND ($3='' OR left(day,length($3))=$3)";
const SUMMARY: &str = "slug,title,category,category_slug,day,released,summary,is_featured";

#[derive(FromRow, Serialize)]
pub struct Summary {
    pub slug: String,
    pub title: String,
    pub category: String,
    pub category_slug: String,
    pub day: String,
    pub released: DateTime<Utc>,
    pub summary: Option<String>,
    pub is_featured: bool,
}

#[derive(FromRow, Serialize)]
pub(crate) struct JournalArticle {
    pub slug: String,
    pub title: String,
    pub summary: Option<String>,
    pub category: String,
    pub category_slug: String,
    pub day: String,
    pub minutes: i64,
    pub cover: Option<String>,
    #[sqlx(skip)]
    pub views: Option<i64>,
}

#[derive(FromRow, Serialize)]
pub struct ListItem {
    #[serde(skip)]
    id: i32,
    #[sqlx(flatten)]
    #[serde(flatten)]
    pub article: JournalArticle,
    is_featured: bool,
}
#[derive(FromRow, Serialize)]
pub struct Article {
    pub id: i32,
    #[sqlx(flatten)]
    pub info: Summary,
    pub content: String,
    pub seo_title: Option<String>,
    pub seo_description: Option<String>,
    pub cover_image_url: Option<String>,
}
#[derive(FromRow, Serialize)]
pub struct Category {
    pub category: String,
    pub category_slug: String,
    pub n: i64,
}
#[derive(FromRow, Serialize)]
pub struct Neighbor {
    pub slug: String,
    pub title: String,
}

pub async fn categories(db: &PgPool) -> sqlx::Result<Vec<Category>> {
    sqlx::query_as(&format!("{VISIBLE}SELECT category,category_slug,count(*) AS n FROM visible GROUP BY 1,2 ORDER BY n DESC,category")).fetch_all(db).await
}
pub async fn listing(
    db: &PgPool,
    q: &str,
    category: &str,
    date: &str,
    page: i64,
) -> sqlx::Result<(Vec<ListItem>, i64, i64, i64)> {
    let count: i64 = sqlx::query_scalar(&format!("{VISIBLE}SELECT count(*) FROM visible{FILTER}"))
        .bind(q)
        .bind(category)
        .bind(date)
        .fetch_one(db)
        .await?;
    let pages = ((count + PAGE_SIZE - 1) / PAGE_SIZE).max(1);
    let page = page.clamp(1, pages);
    let rows = sqlx::query_as(&format!(
        "{VISIBLE}SELECT id, slug, title, summary, category, category_slug, day, is_featured,
             greatest(1, (char_length(content)::bigint + 479) / 480) AS minutes,
             cover_image_url AS cover
         FROM visible{FILTER}
         ORDER BY is_featured DESC,released DESC,id DESC LIMIT {PAGE_SIZE} OFFSET $4"
    ))
    .bind(q)
    .bind(category)
    .bind(date)
    .bind((page - 1) * PAGE_SIZE)
    .fetch_all(db)
    .await?;
    Ok((rows, count, page, pages))
}

pub async fn tracking_available(db: &PgPool) -> sqlx::Result<bool> {
    sqlx::query_scalar(
        "SELECT coalesce(current_setting('transaction_read_only') = 'off'
             AND has_table_privilege(tbl, 'SELECT') AND has_table_privilege(tbl, 'INSERT')
             AND has_table_privilege(tbl, 'UPDATE'), false)
         FROM (SELECT to_regclass('blog_article_views') AS tbl) t",
    )
    .fetch_one(db)
    .await
}

pub async fn load_views(db: &PgPool, rows: &mut [ListItem]) -> sqlx::Result<()> {
    let ids: Vec<_> = rows.iter().map(|r| r.id).collect();
    let counts: HashMap<i32, i64> = sqlx::query_as(
        "SELECT article_id, views FROM blog_article_views WHERE article_id = ANY($1)",
    )
    .bind(ids)
    .fetch_all(db)
    .await?
    .into_iter()
    .collect();
    for item in rows {
        item.article.views = Some(counts.get(&item.id).copied().unwrap_or(0));
    }
    Ok(())
}

pub async fn record_view(db: &PgPool, id: i32) -> sqlx::Result<()> {
    sqlx::query(&format!(
        "{VISIBLE}INSERT INTO blog_article_views(article_id, views)
         SELECT id, 1 FROM visible WHERE id = $1
         ON CONFLICT (article_id) DO UPDATE SET views = blog_article_views.views + 1"
    ))
    .bind(id)
    .execute(db)
    .await?;
    Ok(())
}
pub async fn latest_month(db: &PgPool) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar(&format!(
        "{VISIBLE}SELECT left(day,7) FROM visible ORDER BY released DESC LIMIT 1"
    ))
    .fetch_optional(db)
    .await
}
pub async fn days(db: &PgPool, month: Option<&str>) -> sqlx::Result<Vec<(String, i64)>> {
    sqlx::query_as(&format!(
        "{VISIBLE}SELECT day,count(*) FROM visible WHERE $1::text IS NULL OR left(day,7)=$1 GROUP BY day"
    ))
    .bind(month)
    .fetch_all(db)
    .await
}
pub async fn archive(db: &PgPool, feed: bool) -> sqlx::Result<Vec<Summary>> {
    let limit = if feed { " LIMIT 30" } else { "" };
    sqlx::query_as(&format!(
        "{VISIBLE}SELECT {SUMMARY} FROM visible ORDER BY released DESC,id DESC{limit}"
    ))
    .fetch_all(db)
    .await
}
pub async fn article(db: &PgPool, slug: &str) -> sqlx::Result<Option<Article>> {
    sqlx::query_as(&format!("{VISIBLE}SELECT * FROM visible WHERE slug=$1"))
        .bind(slug)
        .fetch_optional(db)
        .await
}
pub async fn neighbor(db: &PgPool, id: i32, older: bool) -> sqlx::Result<Option<Neighbor>> {
    let (op, order) = if older { ("<", "DESC") } else { (">", "ASC") };
    sqlx::query_as(&format!("{VISIBLE}SELECT title,slug FROM visible WHERE (released,id) {op} (SELECT released,id FROM visible WHERE id=$1)
     ORDER BY released {order},id {order} LIMIT 1")).bind(id).fetch_optional(db).await
}
