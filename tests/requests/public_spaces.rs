use super::prepare_data;
use axum::http::header;
use gpt_images::{app::App, responses::ApiResponse, views::auth::LoginResponse};
use loco_rs::{testing::prelude::*, TestServer};
use serde_json::{json, Value};
use serial_test::serial;

async fn operator(server: &TestServer) -> String {
    let response = server
        .post("/api/auth/login")
        .add_header("x-forwarded-for", "127.0.6.38")
        .json(&json!({"email":"admin@example.com","password":"1234"}))
        .await;
    let login: ApiResponse<LoginResponse> = serde_json::from_str(&response.text()).unwrap();
    let token = login.data.unwrap().token;
    prepare_data::confirm_password(server, &token, "1234").await;
    token
}

async fn create(server: &TestServer, token: &str, body: &Value) -> Value {
    let (k, v) = prepare_data::auth_header(token);
    let res = server
        .post("/api/admin/public-spaces")
        .add_header(k, v)
        .json(body)
        .await;
    assert_eq!(res.status_code(), 200, "{}", res.text());
    serde_json::from_str::<Value>(&res.text()).unwrap()["data"].clone()
}

async fn enter(server: &TestServer, url: &str) -> String {
    let res = server.post(url).json(&json!({})).await;
    assert_eq!(res.status_code(), 200, "{}", res.text());
    res.headers()
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned()
}

async fn send_file(server: &TestServer, path: &str, cookie: &str, status: u16) -> Value {
    // A client-supplied MIME type must not allow text through an images-only grant.
    let body = concat!(
        "--guest\r\nContent-Disposition: form-data; name=\"file\"; filename=\"guest.txt\"\r\n",
        "Content-Type: image/png\r\n\r\nsample\r\n--guest--\r\n",
    );
    let res = server
        .post(path)
        .add_header(header::COOKIE, cookie)
        .add_header("x-public-space", "1")
        .content_type("multipart/form-data; boundary=guest")
        .bytes(axum::body::Bytes::from_static(body.as_bytes()))
        .await;
    assert_eq!(res.status_code(), status, "{}", res.text());
    serde_json::from_str::<Value>(&res.text()).unwrap()["data"].clone()
}

#[tokio::test]
#[serial]
async fn attachment_type_and_read_access_are_scoped_to_the_public_room() {
    request::<App, _, _>(|server, ctx| async move {
        seed::<App>(&ctx).await.unwrap();
        let token = operator(&server).await;
        for (slug, permission) in [("photos", "chat_images"), ("docs", "chat_files")] {
            let config = json!({
                "name":slug, "slug":slug, "kind":"chat", "enabled":true,
                "on_main":true, "permissions":{(permission):true},
            });
            create(&server, &token, &config).await;
        }
        let photos = enter(&server, "/public/spaces/photos").await;
        let docs = enter(&server, "/public/spaces/docs").await;
        send_file(&server, "/public/spaces/photos/attachments", &photos, 403).await;
        let msg = send_file(&server, "/public/spaces/docs/attachments", &docs, 200).await;
        assert_eq!(msg["kind"], "file");
        assert_eq!(msg["file_name"], "guest.txt");
        let id = msg["id"].as_i64().unwrap();
        for (room, cookie, status) in [
            ("photos", &photos, 404),
            ("docs", &photos, 401),
            ("docs", &docs, 200),
        ] {
            let res = server
                .get(&format!("/public/spaces/{room}/attachments/{id}"))
                .add_header(header::COOKIE, cookie.as_str())
                .await;
            assert_eq!(res.status_code(), status);
            if status == 200 {
                assert_eq!(res.text(), "sample");
            }
        }
    })
    .await;
}

#[tokio::test]
#[serial]
async fn old_grants_remain_read_only_and_upload_permission_does_not_grant_delete() {
    request::<App, _, _>(|server, ctx| async move {
        seed::<App>(&ctx).await.unwrap();
        let token = operator(&server).await;
        let mut config = json!({
            "name":"uploads", "slug":"uploads", "kind":"library",
            "target":"1", "enabled":true, "on_main":true,
        });
        let record = create(&server, &token, &config).await;
        let url = "/public/spaces/uploads";
        let old = enter(&server, url).await;
        send_file(&server, &format!("{url}/upload"), &old, 403).await;
        let (k, v) = prepare_data::auth_header(&token);
        config["permissions"] = json!({"upload":true});
        let res = server
            .put(&format!("/api/admin/public-spaces/{}", record["id"]))
            .add_header(k, v)
            .json(&config)
            .await;
        assert_eq!(res.status_code(), 200, "{}", res.text());
        send_file(&server, &format!("{url}/upload"), &old, 401).await;
        let guest = enter(&server, url).await;
        send_file(&server, &format!("{url}/upload"), &guest, 200).await;
        let list = server
            .get(&format!("{url}/files?keyword=guest.txt"))
            .add_header(header::COOKIE, guest.as_str())
            .await;
        let data: Value = serde_json::from_str(&list.text()).unwrap();
        let path = data["data"]["items"][0]["path"].as_str().unwrap();
        for (action, status) in [
            ("read", 200),
            ("edit", 403),
            ("rename", 403),
            ("delete", 403),
        ] {
            let res = server
                .post(&format!("{url}/change"))
                .add_header(header::COOKIE, guest.as_str())
                .json(
                    &json!({"action":action,"path":path,"content":"modified","name":"changed.txt"}),
                )
                .await;
            assert_eq!(res.status_code(), status, "{}", res.text());
        }
    })
    .await;
}
