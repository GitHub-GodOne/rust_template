use super::*;
use crate::journal::models::comments;
use anyhow::Result;
use loco_rs::environment::Environment;
use sqlx::postgres::PgPoolOptions;

async fn fixture_db() -> Result<PgPool> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("config");
    let conf = Environment::Test.load_from_folder(&dir)?;
    let db = PgPoolOptions::new()
        .max_connections(1)
        .max_lifetime(None)
        .idle_timeout(None)
        .after_connect(|conn, _| {
            Box::pin(async move {
                sqlx::query("SET search_path TO pg_temp, pg_catalog")
                    .execute(conn)
                    .await?;
                Ok(())
            })
        })
        .connect(&conf.database.uri)
        .await?;
    sqlx::raw_sql("CREATE TEMP TABLE content_categories(id int,name text,slug text,enabled bool,site_id int default 1);
      CREATE TEMP TABLE content_articles(id int PRIMARY KEY,category_id int,site_id int default 1,slug text,title text,content text,summary text,seo_title text,seo_description text,cover_image_url text,is_featured bool DEFAULT false,created_at timestamptz,published_at timestamptz,status text);
      CREATE TEMP TABLE blog_article_views(article_id int PRIMARY KEY,views bigint NOT NULL);
      CREATE TEMP TABLE blog_comments(id bigserial,article_id int,author text,body text,state text DEFAULT 'pending',created_at timestamptz DEFAULT now());
      INSERT INTO content_categories(id,name,slug,enabled) VALUES(1,'可见','on',true),(2,'停用','off',false);
      INSERT INTO content_articles(id,slug,title,content,category_id,status,created_at,published_at)
      SELECT i,'post-'||i,'title','needle',CASE WHEN i=4 THEN 2 ELSE 1 END,
      CASE i WHEN 2 THEN 'draft' WHEN 3 THEN 'archived' ELSE 'published' END,'2025-05-03 00:00:00+00'::timestamptz,
      CASE WHEN i=5 THEN now()+interval '1 day' END FROM generate_series(1,15)i").execute(&db).await?;
    Ok(db)
}

#[tokio::test]
#[ignore = "uses connection-local PostgreSQL temporary tables"]
async fn publication_filters_and_moderation() -> Result<()> {
    let db = fixture_db().await?;
    let home = journal(&db, 1, Filters::default()).await?;
    assert_eq!((home.total, home.page, home.pages), (11, 1, 2));
    assert_eq!(home.days["2025-05-03"], 11);
    assert!(home.featured.is_some());
    assert_eq!(home.articles.len(), 7);
    let filtered = journal(
        &db,
        1,
        Filters {
            q: "NEEDLE".into(),
            category: "on".into(),
            date: "2025-05".into(),
            page: 99,
        },
    )
    .await?;
    assert_eq!(filtered.page, 2);
    assert!(filtered.featured.is_none());
    assert_eq!(filtered.articles.len(), 3);
    for id in 2..=5 {
        assert!(article(&db, 1, &format!("post-{id}")).await?.is_none());
        assert!(!comments::submit(&db, 1, &format!("post-{id}"), "访客", "留言").await?);
    }
    for feed in [true, false] {
        assert_eq!(archive(&db, 1, feed).await?.len(), 11);
    }
    record_view(&db, 1, 1).await?;
    let count: i64 = sqlx::query_scalar("SELECT views FROM blog_article_views WHERE article_id=1")
        .fetch_one(&db)
        .await?;
    assert_eq!(count, 1);
    assert!(comments::submit(&db, 1, "post-1", "访客", "留言").await?);
    assert!(comments::approved(&db, 1, 1).await?.is_empty());
    assert_eq!(comments::pending(&db, 1).await?.len(), 1);
    assert_eq!(comments::moderate(&db, 1, 1, true).await?, 1);
    assert_eq!(comments::approved(&db, 1, 1).await?.len(), 1);
    db.close().await;
    Ok(())
}
