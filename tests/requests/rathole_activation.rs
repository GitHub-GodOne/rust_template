use super::prepare_data::auth_header;
use chrono::{Duration, Utc};
use gpt_images::{
    app::App, models::_entities::rathole_profiles as profiles, services::rathole_manager,
};
use loco_rs::testing::prelude::*;
use sea_orm::{ActiveModelTrait, EntityTrait, IntoActiveModel, Set};
use serde_json::{json, Value};
use serial_test::serial;

#[tokio::test]
#[serial]
async fn rathole_preserves_active_revision_until_due() {
    request::<App, _, _>(|request, ctx| async move {
        seed::<App>(&ctx).await.unwrap();
        let response = request.post("/api/auth/login").json(&json!({"email":"admin@example.com", "password":"1234"})).await;
        let login: Value = serde_json::from_str(&response.text()).unwrap();
        let (header, token) = auth_header(login["data"]["token"].as_str().unwrap());
        let config = request.get("/api/admin/project-config").add_header(header.clone(),token.clone()).await;
        config.assert_status_ok();
        let summary: Value = serde_json::from_str(&config.text()).unwrap();
        assert!(summary["data"]["values"]["server.port"].is_number());
        assert!(summary["data"]["values"].get("database.uri").is_none());
        assert!(summary["data"]["values"].get("auth.jwt.secret").is_none());
        let base = "/api/admin/rathole/profiles";
        // Disabled profiles let us test activation without opening any network listeners.
        let config = "[server]\nbind_addr = '127.0.0.1:0'\n[server.services]\n";
        let mut form = json!({"name":"active", "mode":"server", "config_toml":config, "enabled":false});
        let response = request.post(base).add_header(header.clone(),token.clone()).json(&form).await;
        response.assert_status_ok();
        let id = serde_json::from_str::<Value>(&response.text()).unwrap()["data"]["id"].as_i64().unwrap() as i32;
        let path = format!("{base}/{id}");
        let future = Utc::now() + Duration::hours(1);
        form["name"] = json!("later");
        form["activate_at"] = json!(future);
        request.put(&path).add_header(header.clone(),token.clone()).json(&form).await.assert_status_ok();
        rathole_manager::activate_due(&ctx.db).await.unwrap();
        let current = profiles::Entity::find_by_id(id).one(&ctx.db).await.unwrap().unwrap();
        assert_eq!(current.name, "active");
        assert_eq!(current.pending_config.unwrap().name, "later");
        request.delete(&format!("{path}/activation")).add_header(header.clone(),token.clone()).await.assert_status_ok();
        form["name"] = json!("replacement");
        request.put(&path).add_header(header.clone(),token.clone()).json(&form).await.assert_status_ok();
        form["activate_at"] = json!(Utc::now() - Duration::seconds(5));
        request.put(&path).add_header(header.clone(),token.clone()).json(&form).await.assert_status_bad_request();
        let mut record = profiles::Entity::find_by_id(id).one(&ctx.db).await.unwrap().unwrap().into_active_model();
        record.activate_at = Set(Some((Utc::now() - Duration::seconds(1)).fixed_offset()));
        record.update(&ctx.db).await.unwrap();
        // Boot the real scheduler with an overdue persisted revision, as after downtime.
        rathole_manager::start_enabled(ctx.db.clone()).await;
        tokio::time::timeout(std::time::Duration::from_secs(6), async {
            loop {
                let current = profiles::Entity::find_by_id(id).one(&ctx.db).await.unwrap().unwrap();
                if current.activate_at.is_none() { break; }
                tokio::time::sleep(std::time::Duration::from_millis(80)).await;
            }
        }).await.unwrap();
        rathole_manager::activate_due(&ctx.db).await.unwrap();
        let applied = profiles::Entity::find_by_id(id).one(&ctx.db).await.unwrap().unwrap();
        assert_eq!(applied.name, "replacement");
        assert!(applied.pending_config.is_none() && applied.activate_at.is_none());
        // A later immediate save replaces a pending edit, and no old timer can reapply it.
        form["activate_at"] = json!(future);
        request.put(&path).add_header(header.clone(),token.clone()).json(&form).await.assert_status_ok();
        form["name"] = json!("now");
        form["activate_at"] = Value::Null;
        request.put(&path).add_header(header.clone(),token.clone()).json(&form).await.assert_status_ok();
        let immediate = profiles::Entity::find_by_id(id).one(&ctx.db).await.unwrap().unwrap();
        assert_eq!(immediate.name, "now");
        assert!(immediate.activate_at.is_none() && immediate.pending_config.is_none());
        form["activate_at"] = json!(future);
        let response = request.post(base).add_header(header.clone(),token.clone()).json(&form).await;
        response.assert_status_ok();
        let draft = serde_json::from_str::<Value>(&response.text()).unwrap()["data"].clone();
        assert_eq!(draft["has_active_config"], false);
        let new_id = draft["id"].as_i64().unwrap();
        request.post(&format!("{base}/{new_id}/start")).add_header(header.clone(),token.clone()).await.assert_status_bad_request();
        request.delete(&format!("{base}/{new_id}/activation")).add_header(header,token).await.assert_status_ok();
        assert!(profiles::Entity::find_by_id(new_id as i32).one(&ctx.db).await.unwrap().is_none());
    }).await;
}
