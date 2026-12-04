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
        let public = timefold_blog::router(&ctx).await.unwrap();
        let remote = SocketAddr::from((Ipv4Addr::LOCALHOST, 51500));
        let blog = TestServer::new(public.layer(Extension(ConnectInfo(remote)))).unwrap();
        let appearance = "/api/admin/blog-appearance";
        assert!(!admin.put(appearance).json(&json!({"theme":"terminal"})).await.status_code().is_success());
        let login = admin.post("/api/auth/login")
            .json(&json!({"email":"admin@example.com","password":"1234"})).await;
        login.assert_status_ok();
        let token = login.json::<Value>()["data"]["token"].as_str().unwrap().to_owned();
        let (key, value) = auth_header(&token);
        for option in timefold_blog::themes() {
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
