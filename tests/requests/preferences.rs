use std::sync::atomic::{AtomicUsize, Ordering};

use gpt_images::{app::App, responses::ApiResponse, views::auth::LoginResponse};
use loco_rs::{testing::prelude::*, TestServer};
use serial_test::serial;

use super::prepare_data;

static LOGIN_IP_COUNTER: AtomicUsize = AtomicUsize::new(10);
const PATH: &str = "/api/user/preferences/dock";

#[tokio::test]
#[serial]
async fn settings_workspace_backup_source_and_cloudflare_credentials() {
    use gpt_images::services::{certificates, cloudflare_ddns};
    use sea_orm::{ConnectionTrait, DbBackend, Statement};
    use serde_json::{json, Value};
    request::<App, _, _>(|request, ctx| async move {
        seed::<App>(&ctx).await.unwrap();
        let token = admin_token(&request).await;
        let (key, value) = prepare_data::auth_header(&token);
        let id = ctx.db.query_one(Statement::from_string(DbBackend::Postgres,
            "INSERT INTO db_connections(name,db_type,read_only,sort_order,user_id,database_name)
             SELECT 'Named backup source','postgres',false,0,id,'business' FROM users WHERE email='admin@example.com' RETURNING id"))
            .await.unwrap().unwrap().try_get::<i32>("","id").unwrap();
        let source = "/api/user/preferences/backup_source";
        let body = json!({"value":{"connection_id":id}});
        request.put(source).add_header(key.clone(),value.clone()).json(&body).await.assert_status_ok();
        let saved=request.get(source).add_header(key.clone(),value.clone()).await.json::<Value>();
        assert_eq!(saved["data"]["value"],body["value"]);
        let other = prepare_data::init_user_login(&request,&ctx).await;
        let (other_key,other_value)=prepare_data::auth_header(&other.token);
        request.put(source).add_header(other_key,other_value).json(&body).await.assert_status_bad_request();
        request.delete(source).add_header(key,value).await.assert_status_ok();

        let mut config=serde_json::to_value(cloudflare_ddns::load_config(&ctx.db).await.unwrap()).unwrap();
        config["enabled"]=json!(false);
        config["api_token"]=json!("local-fixture-token");
        config["api_base"]=json!("https://shared.example.invalid/v4");
        let params=serde_json::from_value(config).unwrap();
        cloudflare_ddns::save_config(&ctx.db,3,params).await.unwrap();
        let mut certificate=certificates::CertificateSettings {
            cloudflare_api_token:"dedicated-fixture".into(),
            cloudflare_api_base:"https://dedicated.example.invalid/v4".into(),
            ..Default::default()
        };
        let dedicated=certificates::cloudflare_credentials(&ctx.db,&certificate).await.unwrap();
        assert_eq!(dedicated.api_token,"dedicated-fixture");
        certificate.cloudflare_api_token.clear();
        let shared=certificates::cloudflare_credentials(&ctx.db,&certificate).await.unwrap();
        assert_eq!(shared.api_token,"local-fixture-token");
        assert_eq!(shared.api_base,"https://shared.example.invalid/v4");
    }).await;
}

async fn admin_token(request: &TestServer) -> String {
    let ip_suffix = LOGIN_IP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let response = request
        .post("/api/auth/login")
        .add_header("x-forwarded-for", format!("127.0.6.{ip_suffix}"))
        .json(&serde_json::json!({ "email": "admin@example.com", "password": "1234" }))
        .await;
    let login: ApiResponse<LoginResponse> = serde_json::from_str(&response.text()).unwrap();
    login.data.unwrap().token
}

async fn get_dock(request: &TestServer, token: &str) -> serde_json::Value {
    let (key, value) = prepare_data::auth_header(token);
    let response = request.get(PATH).add_header(key, value).await;
    assert_eq!(response.status_code(), 200, "{}", response.text());
    serde_json::from_str::<serde_json::Value>(&response.text()).unwrap()["data"].clone()
}

#[tokio::test]
#[serial]
async fn preferences_require_auth() {
    request::<App, _, _>(|request, _ctx| async move {
        assert_eq!(request.get(PATH).await.status_code(), 401);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn each_user_keeps_their_own_dock_preference() {
    request::<App, _, _>(|request, ctx| async move {
        seed::<App>(&ctx).await.unwrap();
        let admin = admin_token(&request).await;
        let (admin_key, admin_value) = prepare_data::auth_header(&admin);

        assert!(get_dock(&request, &admin).await["value"].is_null());

        let unknown = request
            .put("/api/user/preferences/theme-hack")
            .add_header(admin_key.clone(), admin_value.clone())
            .json(&serde_json::json!({ "value": {} }))
            .await;
        assert_eq!(unknown.status_code(), 400, "only known keys are stored");

        let not_object = request
            .put(PATH)
            .add_header(admin_key.clone(), admin_value.clone())
            .json(&serde_json::json!({ "value": [1, 2] }))
            .await;
        assert_eq!(not_object.status_code(), 400);

        let too_large = request
            .put(PATH)
            .add_header(admin_key.clone(), admin_value.clone())
            .json(&serde_json::json!({ "value": { "blob": "x".repeat(20_000) } }))
            .await;
        assert_eq!(too_large.status_code(), 400);

        let dock = serde_json::json!({
            "version": 1,
            "position": "left",
            "items": [{ "path": "/admin/system/users" }]
        });
        for _ in 0..2 {
            // Saving twice updates the same row instead of failing.
            let saved = request
                .put(PATH)
                .add_header(admin_key.clone(), admin_value.clone())
                .json(&serde_json::json!({ "value": dock }))
                .await;
            assert_eq!(saved.status_code(), 200, "{}", saved.text());
        }
        assert_eq!(get_dock(&request, &admin).await["value"], dock);

        let other = prepare_data::init_user_login(&request, &ctx).await;
        assert!(
            get_dock(&request, &other.token).await["value"].is_null(),
            "another user does not see the admin's dock"
        );

        let reset = request
            .delete(PATH)
            .add_header(admin_key, admin_value)
            .await;
        assert_eq!(reset.status_code(), 200);
        assert!(get_dock(&request, &admin).await["value"].is_null());
    })
    .await;
}

#[tokio::test]
#[serial]
async fn keyboard_shortcuts_are_validated_and_isolated() {
    use serde_json::{json, Value};
    let path = "/api/user/preferences/keyboard_shortcuts";
    request::<App, _, _>(|request, ctx| async move {
        seed::<App>(&ctx).await.unwrap();
        let token = admin_token(&request).await;
        let (key, auth) = prepare_data::auth_header(&token);
        let config = json!({"enabled": false, "bindings": {"chatList": "F8", "search": null}});
        request
            .put(path)
            .add_header(key.clone(), auth.clone())
            .json(&json!({"value":config}))
            .await
            .assert_status_ok();
        request
            .put(path)
            .add_header(key.clone(), auth.clone())
            .json(&json!({"value":{"enabled":"no","bindings":[]}}))
            .await
            .assert_status_bad_request();
        let own: Value = request.get(path).add_header(key, auth).await.json();
        assert_eq!(own["data"]["value"], config);
        let other = prepare_data::init_user_login(&request, &ctx).await;
        let (key, auth) = prepare_data::auth_header(&other.token);
        let independent: Value = request.get(path).add_header(key, auth).await.json();
        assert!(independent["data"]["value"].is_null());
    })
    .await;
}

#[tokio::test]
#[serial]
async fn ssh_quick_commands_are_saved_per_user() {
    request::<App, _, _>(|request, ctx| async move {
        seed::<App>(&ctx).await.unwrap();
        let admin = admin_token(&request).await;
        let (admin_key, admin_value) = prepare_data::auth_header(&admin);
        let path = "/api/user/preferences/ssh_commands";
        let commands = serde_json::json!({
            "version": 1,
            "commands": [{ "id": "c1", "name": "磁盘", "command": "df -h", "auto_enter": true }]
        });

        let saved = request
            .put(path)
            .add_header(admin_key.clone(), admin_value.clone())
            .json(&serde_json::json!({ "value": commands }))
            .await;
        assert_eq!(saved.status_code(), 200, "{}", saved.text());

        let loaded = request.get(path).add_header(admin_key, admin_value).await;
        let body: serde_json::Value = serde_json::from_str(&loaded.text()).unwrap();
        assert_eq!(body["data"]["value"], commands);

        let other = prepare_data::init_user_login(&request, &ctx).await;
        let (other_key, other_value) = prepare_data::auth_header(&other.token);
        let other_loaded = request.get(path).add_header(other_key, other_value).await;
        let body: serde_json::Value = serde_json::from_str(&other_loaded.text()).unwrap();
        assert!(body["data"]["value"].is_null());
    })
    .await;
}

#[tokio::test]
#[serial]
async fn home_transactions_are_isolated_and_lookup_respects_department_access() {
    use serde_json::{json, Value};
    const HOME: &str = "/api/user/preferences/home_transactions";
    const LOOKUP: &str = "/api/admin/departments/lookup";
    request::<App, _, _>(|request, ctx| async move {
        seed::<App>(&ctx).await.unwrap();
        assert_eq!(request.get(HOME).await.status_code(), 401);
        assert_eq!(request.get(LOOKUP).await.status_code(), 401);
        let admin = admin_token(&request).await;
        let other = prepare_data::init_user_login(&request, &ctx).await;
        for (token, menus) in [(&admin, json!(["users", "roles"])), (&other.token, json!(["files"]))] {
            let (k, v) = prepare_data::auth_header(token);
            let before = request.get(HOME).add_header(k.clone(), v.clone()).await;
            assert!(before.json::<Value>()["data"]["value"].is_null());
            let save = request.put(HOME).add_header(k.clone(), v.clone()).json(&json!({"value":{"menus":menus}})).await;
            assert_eq!(save.status_code(), 200, "{}", save.text());
            let loaded = request.get(HOME).add_header(k, v).await;
            assert_eq!(loaded.json::<Value>()["data"]["value"]["menus"], menus);
        }
        let (k,v) = prepare_data::auth_header(&other.token);
        assert_eq!(request.delete(HOME).add_header(k.clone(),v.clone()).await.status_code(), 200);
        let other_list = request.get("/api/admin/departments").add_header(k.clone(),v.clone()).await;
        let other_lookup = request.get(LOOKUP).add_header(k,v).await;
        assert_eq!(other_lookup.status_code(), other_list.status_code());
        if other_list.status_code().is_success() {
            assert_eq!(other_lookup.json::<Value>()["data"]["items"], other_list.json::<Value>()["data"]["items"]);
        }
        let (k,v) = prepare_data::auth_header(&admin);
        let invalid = request.put(HOME).add_header(k.clone(),v.clone()).json(&json!({"value":{"menus":["users","users"]}})).await;
        assert_eq!(invalid.status_code(),400);
        let saved = request.get(HOME).add_header(k.clone(),v.clone()).await;
        assert_eq!(saved.json::<Value>()["data"]["value"]["menus"],json!(["users","roles"]));
        let list = request.get("/api/admin/departments").add_header(k.clone(),v.clone()).await;
        let lookup = request.get(LOOKUP).add_header(k,v).await;
        assert_eq!(lookup.status_code(), 200, "{}", lookup.text());
        let lookup = lookup.json::<Value>();
        assert_eq!(lookup["data"]["items"], list.json::<Value>()["data"]["items"]);
        assert_eq!(lookup["data"]["writeback"], json!([{"source":"id","target":"department_id"},{"source":"name","target":"department_name"}]));
    }).await;
}

#[tokio::test]
#[serial]
async fn language_follows_the_account_across_sessions() {
    use serde_json::{json, Value};
    request::<App, _, _>(|request, ctx| async move {
        seed::<App>(&ctx).await.unwrap();
        let (key, token) = prepare_data::auth_header(&admin_token(&request).await);
        let path = "/api/user/preferences/language";
        let current = "/api/auth/current";
        let initial: Value = request
            .get(current)
            .add_header(key.clone(), token.clone())
            .await
            .json();
        assert!(initial["data"]["locale"].is_null());
        request
            .put(path)
            .add_header(key.clone(), token.clone())
            .json(&json!({"value":{"locale":"fr-FR"}}))
            .await
            .assert_status_bad_request();
        request
            .put(path)
            .add_header(key.clone(), token.clone())
            .json(&json!({"value":{"locale":"zh-CN"}}))
            .await
            .assert_status_ok();
        // A fresh login with no explicit language must leave the account setting unchanged.
        let (other_key, other_token) = prepare_data::auth_header(&admin_token(&request).await);
        let next: Value = request
            .get(current)
            .add_header(other_key, other_token)
            .await
            .json();
        assert_eq!(next["data"]["locale"], "zh-CN");
        let other = prepare_data::init_user_login(&request, &ctx).await;
        let (other_key, other_token) = prepare_data::auth_header(&other.token);
        let separate: Value = request
            .get(current)
            .add_header(other_key, other_token)
            .await
            .json();
        assert!(separate["data"]["locale"].is_null());
        let login = request
            .post("/api/auth/login")
            .json(&json!({"email":"admin@example.com","password":"1234","locale":"en-US"}))
            .await;
        login.assert_status_ok();
        let saved: Value = request.get(path).add_header(key, token).await.json();
        assert_eq!(saved["data"]["value"], json!({"locale":"en-US"}));
    })
    .await;
}
