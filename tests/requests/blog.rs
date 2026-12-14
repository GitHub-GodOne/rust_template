use axum::{extract::ConnectInfo, Extension};
use gpt_images::app::App;
use loco_rs::{testing::prelude::*, TestServer};
use serde_json::{json, Value};
use serial_test::serial;
use std::net::{Ipv4Addr, SocketAddr};

use super::prepare_data::auth_header;

#[tokio::test]
#[serial]
async fn published_content_theme_and_review_reach_the_blog() {
    request::<App, _, _>(|admin, ctx| async move {
        seed::<App>(&ctx).await.unwrap();
        let public = gpt_images::journal::router(&ctx).await.unwrap();
        let remote = SocketAddr::from((Ipv4Addr::LOCALHOST, 51500));
        let blog = TestServer::new(public.layer(Extension(ConnectInfo(remote)))).unwrap();
        let appearance = "/api/admin/blog-appearance";
        assert!(!admin.put(appearance).json(&json!({"theme":"terminal"})).await.status_code().is_success());
        let login = admin.post("/api/auth/login")
            .json(&json!({"email":"admin@example.com","password":"1234"})).await;
        login.assert_status_ok();
        let token = login.json::<Value>()["data"]["token"].as_str().unwrap().to_owned();
        let (key, value) = auth_header(&token);
        for option in gpt_images::journal::themes() {
            let theme = option.id.as_str();
            admin.put(appearance).add_header(key.clone(), value.clone())
                .json(&json!({"theme":theme})).await.assert_status_ok();
            assert_eq!(blog.get("/api/site").await.json::<Value>()["theme"], theme);
        }
        admin.put(appearance).add_header(key.clone(), value.clone())
            .json(&json!({"theme":"unknown"})).await.assert_status_bad_request();
        let category = admin.post("/api/admin/content-categories").add_header(key.clone(), value.clone())
            .json(&json!({"name":"项目","slug":"blog-test-projects","enabled":true})).await;
        assert!(category.status_code().is_success(), "{}", category.text());
        let article = admin.post("/api/admin/content-articles").add_header(key.clone(), value.clone())
            .json(&json!({"title":"第一篇","slug":"blog-review-test","content":"## 正文","category_id":category.json::<Value>()["data"]["id"],"status":"draft"})).await;
        assert!(article.status_code().is_success(), "{}", article.text());
        let id = article.json::<Value>()["data"]["id"].as_i64().unwrap();
        let detail = "/api/articles/blog-review-test";
        blog.get(detail).await.assert_status_not_found();
        admin.post(&format!("/api/admin/content-articles/{id}/publish")).add_header(key.clone(), value.clone()).await.assert_status_ok();
        let content = blog.get(detail).await.json::<Value>();
        assert_eq!(content["title"], "第一篇");
        assert!(content["body"].as_str().unwrap().contains("<h2"));
        let submission = blog.post(&format!("{detail}/comments"))
            .json(&json!({"author":"访客","message":"待审留言"})).await;
        assert_eq!(submission.status_code(), 201);
        assert_eq!(blog.get(detail).await.json::<Value>()["comments"], json!([]));
        let queue = admin.get("/api/admin/blog-comments").add_header(key.clone(), value.clone()).add_query_param("article_id", id).add_query_param("state", "pending").await.json::<Value>();
        let comment = &queue["data"]["items"][0];
        assert_eq!(comment["body"], "待审留言");
        let review = format!("/api/admin/blog-comments/{}/review", comment["id"].as_str().unwrap());
        admin.put(&review).add_header(key.clone(), value.clone()).json(&json!({"state":"approved"})).await.assert_status_ok();
        assert_eq!(blog.get(detail).await.json::<Value>()["comments"][0]["body"], "待审留言");
        admin.put(&review).add_header(key, value).json(&json!({"state":"rejected"})).await.assert_status_bad_request();
    }).await;
}

#[tokio::test]
#[serial]
async fn blog_sites_scope_content_and_allow_reusing_slugs() {
    request::<App, _, _>(|admin, ctx| async move {
        seed::<App>(&ctx).await.unwrap();
        let login = admin.post("/api/auth/login")
            .json(&json!({"email":"admin@example.com","password":"1234"})).await;
        login.assert_status_ok();
        let token = login.json::<Value>()["data"]["token"].as_str().unwrap().to_owned();
        super::prepare_data::confirm_password(&admin,&token,"1234").await;
        let (key, value) = auth_header(&token);
        let sites="/api/admin/blog-sites";
        let settings=json!({"name":"Second","port":29123,"enabled":false});
        let result=admin.post(sites).add_header(key.clone(),value.clone()).json(&settings).await;
        assert_eq!(result.status_code(),200,"{}",result.text());
        let other=result.json::<Value>()["data"]["id"].as_i64().unwrap() as i32;
        assert_ne!(other,1);
        admin.post(sites).add_header(key.clone(),value.clone()).json(&settings).await.assert_status_bad_request();
        let mut ids=Vec::new();
        for site in [1,other] {
            let category=admin.post("/api/admin/content-categories")
                .add_query_param("site_id",site).add_header(key.clone(),value.clone())
                .json(&json!({"name":"Shared","slug":"same-category","enabled":true})).await;
            assert_eq!(category.status_code(),200,"{}",category.text());
            let category_id=category.json::<Value>()["data"]["id"].as_i64().unwrap();
            let article=admin.post("/api/admin/content-articles")
                .add_query_param("site_id",site).add_header(key.clone(),value.clone())
                .json(&json!({"category_id":category_id,"title":format!("Blog {site}"),"slug":"same-post","content":"Body","status":"published"})).await;
            assert_eq!(article.status_code(),200,"{}",article.text());
            ids.push((category_id,article.json::<Value>()["data"]["id"].as_i64().unwrap()));
        }
        // Client-supplied site ids must agree, and duplicate slugs are only
        // legal when they belong to different sites.
        let duplicate=admin.post("/api/admin/content-categories")
            .add_header(key.clone(),value.clone())
            .json(&json!({"name":"Duplicate","slug":"same-category","site_id":other})).await;
        duplicate.assert_status_bad_request();
        assert!(duplicate.text().contains("BLOG_SLUG_EXISTS"));
        admin.put("/api/admin/blog-appearance")
            .add_header(key.clone(),value.clone()).add_query_param("site_id",other)
            .json(&json!({"theme":"terminal","site_id":1})).await.assert_status_bad_request();
        let (foreign_category,foreign_article)=ids[0];
        admin.post("/api/admin/content-articles").add_query_param("site_id",other)
            .add_header(key.clone(),value.clone())
            .json(&json!({"category_id":foreign_category,"slug":"foreign","title":"Invalid","content":"Body","status":"draft"}))
            .await.assert_status_not_found();
        let foreign_path=format!("/api/admin/content-articles/{foreign_article}");
        admin.get(&foreign_path).add_query_param("site_id",other).add_header(key.clone(),value.clone()).await.assert_status_not_found();
        admin.post(&format!("{foreign_path}/archive")).add_query_param("site_id",other).add_header(key.clone(),value.clone()).await.assert_status_not_found();
        admin.delete(&format!("{sites}/{other}")).add_header(key.clone(),value.clone()).await.assert_status_bad_request();
        for site in [1,other] {
            let public=gpt_images::journal::app::router_for(&ctx,site).await.unwrap();
            let remote=SocketAddr::from((Ipv4Addr::LOCALHOST,51500));
            let blog=TestServer::new(public.layer(Extension(ConnectInfo(remote)))).unwrap();
            let article=blog.get("/api/articles/same-post").add_query_param("site_id",1).await;
            assert_eq!(article.status_code(),200,"{}",article.text());
            assert_eq!(article.json::<Value>()["title"],format!("Blog {site}"));
            let feed=blog.get("/feed.xml").await.text();
            assert!(feed.contains(&format!("Blog {site}")));
            let submission=blog.post("/api/articles/same-post/comments")
                .json(&json!({"author":"Tester","message":format!("Comment {site}")})).await;
            assert_eq!(submission.status_code(),201);
            let queue=admin.get("/api/admin/blog-comments")
                .add_header(key.clone(),value.clone()).add_query_param("site_id",site)
                .await.json::<Value>();
            let item=&queue["data"]["items"][0];
            assert_eq!(queue["data"]["total"],1);
            assert_eq!(item["body"],format!("Comment {site}"));
            let review=format!("/api/admin/blog-comments/{}/review",item["id"].as_str().unwrap());
            admin.put(&review).add_header(key.clone(),value.clone())
                .add_query_param("site_id",if site==1 {other} else {1})
                .json(&json!({"state":"approved"})).await.assert_status_not_found();
            assert!(!feed.contains(&format!("Blog {}",if site==1 {other} else {1})));
        }
    }).await;
}
