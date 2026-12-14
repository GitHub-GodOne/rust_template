use super::articles::VISIBLE;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgPool};

#[derive(FromRow, Serialize, utoipa::ToSchema)]
pub struct Comment {
    author: String,
    body: String,
    created_at: chrono::DateTime<chrono::Utc>,
}
#[derive(Deserialize, utoipa::ToSchema)]
pub struct Submission {
    /// 昵称，1–48 字。
    pub author: String,
    /// 纯文本留言，1–2000 字。
    pub message: String,
}

pub async fn available(db: &PgPool) -> sqlx::Result<bool> {
    sqlx::query_scalar("SELECT to_regclass('blog_comments') IS NOT NULL")
        .fetch_one(db)
        .await
}
pub async fn approved(db: &PgPool, site_id: i32, id: i32) -> sqlx::Result<Vec<Comment>> {
    sqlx::query_as("SELECT author,body,created_at FROM blog_comments WHERE article_id=$1 AND article_id IN (SELECT id FROM content_articles WHERE site_id=$2) AND state='approved' ORDER BY id DESC LIMIT 100")
        .bind(id).bind(site_id).fetch_all(db).await
}
pub async fn submit(
    db: &PgPool,
    site_id: i32,
    slug: &str,
    author: &str,
    body: &str,
) -> sqlx::Result<bool> {
    Ok(sqlx::query(&format!("{VISIBLE}INSERT INTO blog_comments(article_id,author,body) SELECT id,$3,$4 FROM visible WHERE slug=$2"))
       .bind(site_id).bind(slug).bind(author).bind(body).execute(db).await?.rows_affected()==1)
}
pub async fn init(db: &PgPool) -> sqlx::Result<()> {
    let mut tx = db.begin().await?;
    sqlx::query("CREATE TABLE IF NOT EXISTS blog_comments (id bigserial PRIMARY KEY,article_id integer NOT NULL REFERENCES content_articles(id) ON DELETE CASCADE,author varchar(48) NOT NULL,body varchar(2000) NOT NULL,state text NOT NULL DEFAULT 'pending' CHECK(state IN ('pending','approved','rejected')),created_at timestamptz NOT NULL DEFAULT now())").execute(&mut *tx).await?;
    sqlx::query("CREATE INDEX IF NOT EXISTS blog_comments_article_state ON blog_comments(article_id,state,id DESC)").execute(&mut *tx).await?;
    tx.commit().await
}
pub async fn pending(db: &PgPool, site_id: i32) -> sqlx::Result<Vec<serde_json::Value>> {
    sqlx::query_scalar("SELECT to_jsonb(r) FROM (SELECT c.id,a.title,c.author,c.body FROM blog_comments c JOIN content_articles a ON a.id=c.article_id WHERE a.site_id=$1 AND state='pending' ORDER BY c.id LIMIT 100) r").bind(site_id).fetch_all(db).await
}
pub async fn moderate(db: &PgPool, site_id: i32, id: i64, approve: bool) -> sqlx::Result<u64> {
    Ok(
        sqlx::query("UPDATE blog_comments SET state=$1 WHERE id=$2 AND state='pending' AND article_id IN (SELECT id FROM content_articles WHERE site_id=$3)")
            .bind(if approve { "approved" } else { "rejected" })
            .bind(id).bind(site_id)
            .execute(db)
            .await?
            .rows_affected(),
    )
}
