use super::*;
use anyhow::Result;
use axum::{
    body::{to_bytes, Body},
    http::Method,
};
use loco_rs::environment::Environment;
use serde_json::{json, Value};
use sqlx::postgres::PgPoolOptions;
use tower::ServiceExt;

#[test]
fn templates_and_config_work_without_a_source_directory() -> Result<()> {
    views::templates()?;
    assert!(!BlogConfig::from_settings(None)?.enabled);
    assert!(!BlogConfig::from_settings(Some(&serde_json::json!({"elsewhere":1})))?.enabled);
    let config = BlogConfig::from_settings(Some(
        &serde_json::json!({"blog":{"enabled":true,"mode":"standalone","port":5180}}),
    ))?;
    assert_eq!(config.mode, config::Mode::Standalone);
    assert_eq!(config.origin()?, "http://localhost:5180");
    Ok(())
}

async fn fixture_db() -> Result<PgPool> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../config");
    let conf = Environment::Development.load_from_folder(&dir)?;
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
    sqlx::raw_sql("CREATE TEMP TABLE content_categories(id int,name text,slug text,enabled bool);
      CREATE TEMP TABLE content_articles(id int PRIMARY KEY,category_id int,slug text,title text,content text,summary text,seo_title text,seo_description text,cover_image_url text,is_featured bool DEFAULT false,created_at timestamptz,published_at timestamptz,status text);
      CREATE TEMP TABLE blog_comments(id bigserial,article_id int,author text,body text,state text DEFAULT 'pending',created_at timestamptz DEFAULT now());
      INSERT INTO content_categories VALUES(1,'可见','on',true),(2,'停用','off',false);
      INSERT INTO content_articles(id,slug,title,content,category_id,status,created_at,published_at)
      SELECT i,'post-'||i,'title','needle',CASE WHEN i=4 THEN 2 ELSE 1 END,
      CASE i WHEN 2 THEN 'draft' WHEN 3 THEN 'archived' ELSE 'published' END,'2025-05-03 00:00:00+00'::timestamptz,
      CASE WHEN i=5 THEN now()+interval '1 day' END FROM generate_series(1,15)i").execute(&db).await?;
    Ok(db)
}

#[tokio::test]
#[ignore = "uses isolated PostgreSQL temporary tables on the configured development database"]
async fn publication_filters_and_moderation() -> Result<()> {
    let db = fixture_db().await?;
    let (rows, total, page, pages) = store::listing(&db, "needle", "on", "2025-05", 2).await?;
    assert_eq!((rows.len(), total, page, pages), (3, 11, 2, 2));
    for id in 2..=5 {
        assert!(store::article(&db, &format!("post-{id}")).await?.is_none());
    }
    for feed in [true, false] {
        assert_eq!(store::archive(&db, feed).await?.len(), 11);
    }
    assert_eq!(store::days(&db, Some("2025-05")).await?[0].1, 11);
    assert_eq!(store::neighbor(&db, 6, true).await?.unwrap().slug, "post-1");
    assert!(!comments::submit(&db, "post-2", "访客", "留言").await?);
    assert!(comments::submit(&db, "post-1", "访客", "留言").await?);
    assert!(comments::approved(&db, 1).await?.is_empty());
    assert_eq!(comments::moderate(&db, 1, true).await?, 1);
    assert_eq!(comments::approved(&db, 1).await?.len(), 1);
    db.close().await;
    Ok(())
}

async fn request(app: &Router, method: Method, uri: &str) -> Result<Response> {
    let req = Request::builder()
        .method(method)
        .uri(uri)
        .body(Body::empty())?;
    Ok(app.clone().oneshot(req).await?)
}

async fn journal(app: &Router, query: &str) -> Result<Value> {
    let response = request(app, Method::GET, &format!("/api/journal{query}")).await?;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CONTENT_TYPE], "application/json");
    Ok(serde_json::from_slice(
        &to_bytes(response.into_body(), 1 << 20).await?,
    )?)
}

#[tokio::test]
#[ignore = "uses isolated PostgreSQL temporary tables on the configured development database"]
async fn journal_routes_filters_calendar_and_views() -> Result<()> {
    let db = fixture_db().await?;
    let config = BlogConfig::default();
    let before_migration = router(db.clone(), &config).await?;
    assert!(journal(&before_migration, "").await?["featured"]["views"].is_null());

    sqlx::raw_sql("CREATE TEMP TABLE blog_article_views(article_id integer PRIMARY KEY REFERENCES content_articles(id), views bigint NOT NULL);
        INSERT INTO content_categories VALUES(3,'第二栏','second',true);
        UPDATE content_articles SET is_featured=true, content=repeat('文',481), summary='置顶文',
          cover_image_url='/assets/journal/hero.jpg', published_at='2024-12-31 16:01:00+00' WHERE id=1;
        UPDATE content_articles SET category_id=3, published_at=now() WHERE id=15")
        .execute(&db).await?;
    let today: String =
        sqlx::query_scalar("SELECT to_char(now() AT TIME ZONE 'Asia/Shanghai','YYYY-MM-DD')")
            .fetch_one(&db)
            .await?;
    let app = router(db.clone(), &config).await?;
    let home = request(&app, Method::GET, "/").await?;
    assert_eq!(home.status(), StatusCode::OK);
    assert!(home.headers()[header::CONTENT_SECURITY_POLICY]
        .to_str()?
        .contains("sha256-"));
    let home_policy = home.headers()[header::CONTENT_SECURITY_POLICY].clone();
    let shell = to_bytes(home.into_body(), 16 << 20).await?;
    for query in [
        "q=%E6%96%87",
        "category=on",
        "date=2025-05",
        "calendar=2025-01",
        "page=2",
    ] {
        let response = request(&app, Method::GET, &format!("/?{query}")).await?;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response.headers()[header::CONTENT_SECURITY_POLICY],
            home_policy
        );
        assert_eq!(to_bytes(response.into_body(), 16 << 20).await?, shell);
    }
    let cover = request(&app, Method::GET, "/assets/journal/hero.jpg").await?;
    assert_eq!(cover.status(), StatusCode::OK);
    assert_eq!(cover.headers()[header::CONTENT_TYPE], "image/jpeg");
    assert_eq!(
        request(&app, Method::GET, "/assets/journal/missing")
            .await?
            .status(),
        StatusCode::NOT_FOUND
    );
    for path in [
        "/browse",
        "/browse?date=2025-05",
        "/archive",
        "/feed.xml",
        "/sitemap.xml",
    ] {
        let response = request(&app, Method::GET, path).await?;
        assert_eq!(response.status(), StatusCode::OK, "{path}");
        assert_eq!(
            response.headers()[header::CONTENT_SECURITY_POLICY],
            DEFAULT_CSP,
            "{path}"
        );
        if path.starts_with("/browse") {
            let body = to_bytes(response.into_body(), 1 << 20).await?;
            let html = std::str::from_utf8(&body)?;
            assert!(html.contains(r#"action="/browse""#));
            assert!(html.contains(r#"href="/browse?category=on""#));
        }
    }

    let first = journal(&app, "").await?;
    assert_eq!(journal(&app, "?calendar=2025-01").await?, first);
    assert_eq!(first.as_object().unwrap().len(), 9);
    assert_eq!(first["total"], 11);
    assert_eq!(first["page"], 1);
    assert_eq!(first["pages"], 2);
    assert_eq!(first["article_count"], 11);
    assert_eq!(first["tag_count"], 2);
    assert_eq!(first["articles"].as_array().unwrap().len(), 7);
    assert_eq!(first["articles"][0]["slug"], "post-15");
    assert_eq!(
        first["featured"],
        json!({
            "slug":"post-1", "title":"title", "summary":"置顶文", "category":"可见",
            "category_slug":"on", "day":"2025-01-01", "minutes":2,
            "cover":"/assets/journal/hero.jpg", "views":0
        })
    );
    assert_eq!(
        first["categories"],
        json!([
            {"slug":"on","name":"可见","count":10},
            {"slug":"second","name":"第二栏","count":1}
        ])
    );
    assert_eq!(first["days"]["2025-05-03"], 9);
    assert_eq!(first["days"]["2025-01-01"], 1);
    assert_eq!(first["days"][&today], 1);

    let last = journal(&app, "?page=999").await?;
    assert_eq!(last["page"], 2);
    assert_eq!(last["articles"].as_array().unwrap().len(), 3);
    assert!(last["featured"].is_null());
    let filtered = journal(&app, "?q=NEEDLE&category=on&date=2025-05-03&page=2").await?;
    assert_eq!(filtered["total"], 9);
    assert_eq!(filtered["articles"].as_array().unwrap().len(), 1);
    assert!(filtered["featured"].is_null());
    assert_eq!(filtered["days"], first["days"]);
    assert_eq!(filtered["categories"], first["categories"]);
    assert_eq!(filtered["article_count"], 11);
    let selected = journal(&app, "?date=2025-01").await?;
    assert_eq!(selected["total"], 1);
    assert!(selected["featured"].is_null());
    assert_eq!(selected["articles"][0], first["featured"]);
    let empty = journal(&app, "?category=off").await?;
    assert_eq!(empty["articles"], json!([]));
    assert_eq!(empty["pages"], 1);

    assert_eq!(
        request(&app, Method::HEAD, "/articles/post-1")
            .await?
            .status(),
        StatusCode::OK
    );
    for id in 2..=5 {
        assert_eq!(
            request(&app, Method::GET, &format!("/articles/post-{id}"))
                .await?
                .status(),
            StatusCode::NOT_FOUND
        );
    }
    let counted: i64 = sqlx::query_scalar("SELECT count(*) FROM blog_article_views")
        .fetch_one(&db)
        .await?;
    assert_eq!(counted, 0);
    let (a, b) = tokio::try_join!(
        request(&app, Method::GET, "/articles/post-1"),
        request(&app, Method::GET, "/articles/post-1"),
    )?;
    assert_eq!((a.status(), b.status()), (StatusCode::OK, StatusCode::OK));
    assert_eq!(journal(&app, "").await?["featured"]["views"], 2);
    sqlx::query("SET default_transaction_read_only = on")
        .execute(&db)
        .await?;
    let readonly = router(db.clone(), &config).await?;
    assert_eq!(
        request(&readonly, Method::GET, "/articles/post-1")
            .await?
            .status(),
        StatusCode::OK
    );
    assert!(journal(&readonly, "").await?["featured"]["views"].is_null());
    db.close().await;
    Ok(())
}
