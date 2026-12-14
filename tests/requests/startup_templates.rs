use super::prepare_data::{auth_header, confirm_password};
use gpt_images::{
    app::App,
    controllers::admin::scheduled_tasks::run_startup_tasks,
    models::_entities::{command_runs, command_templates, users},
};
use loco_rs::testing::prelude::*;
use sea_orm::{ActiveModelTrait, ColumnTrait, EntityTrait, IntoActiveModel, QueryFilter, Set};
use serde_json::{json, Value};
use serial_test::serial;

#[tokio::test]
#[serial]
async fn startup_template_runs_only_when_enabled() {
    request::<App, _, _>(|request, ctx| async move {
        seed::<App>(&ctx).await.unwrap();
        let login = request.post("/api/auth/login").json(&json!({"email":"admin@example.com", "password":"1234"})).await;
        let response: Value = serde_json::from_str(&login.text()).unwrap();
        let token = response["data"]["token"].as_str().unwrap();
        confirm_password(&request, token, "1234").await;
        let (header, token) = auth_header(token);
        let base = "/api/admin/commands";
        let mut form = json!({"name":"Startup test","code":"startup_smoke_default","working_directory": std::env::temp_dir(), "command":"echo startup-test", "enabled":true});
        let mut ids = vec![];
        for (code, enabled, startup) in [("plain",true,None),("disabled",false,Some(true)),("armed",true,Some(true))] {
            form["code"] = json!(format!("startup_test_{code}"));
            form["enabled"] = json!(enabled);
            if let Some(flag) = startup {form["run_on_startup"] = json!(flag);}
            let response = request.post(base).add_header(header.clone(),token.clone()).json(&form).await;
            response.assert_status_ok();
            let body: Value = serde_json::from_str(&response.text()).unwrap();
            assert_eq!(body["data"]["run_on_startup"],startup.unwrap_or(false));
            ids.push(i32::try_from(body["data"]["id"].as_i64().unwrap()).unwrap());
        }
        // Clients that predate the flag leave the saved preference intact.
        let path = format!("{base}/{}",ids[2]);
        form.as_object_mut().unwrap().remove("run_on_startup");
        request.put(&path).add_header(header.clone(),token.clone()).json(&form).await.assert_status_ok();
        let owned = command_templates::Entity::find_by_id(ids[2]).one(&ctx.db).await.unwrap().unwrap();
        assert!(owned.run_on_startup);
        run_startup_tasks(&ctx).await;
        let test_runs = || command_runs::Entity::find().filter(command_runs::Column::TemplateId.is_in(ids.clone()));
        tokio::time::timeout(std::time::Duration::from_secs(20),async {
            loop {
                let runs = test_runs().all(&ctx.db).await.unwrap();
                assert_eq!(runs.len(),1);
                let run = &runs[0];
                assert_eq!(run.template_id,Some(owned.id));
                assert_eq!(run.created_by,owned.created_by);
                assert_eq!(run.triggered_by,"startup");
                if run.finished_at.is_some() {assert_eq!(run.exit_code,Some(0)); break;}
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            }
        }).await.unwrap();
        // An owner may have been disabled after opting in.
        let mut owner = users::Entity::find_by_id(owned.created_by.unwrap())
            .one(&ctx.db).await.unwrap().unwrap().into_active_model();
        owner.status = Set("disabled".into());
        let mut owner = owner.update(&ctx.db).await.unwrap().into_active_model();
        run_startup_tasks(&ctx).await;
        assert_eq!(test_runs().all(&ctx.db).await.unwrap().len(), 1);
        owner.status = Set("active".into());
        owner.update(&ctx.db).await.unwrap();
        form["run_on_startup"] = json!(false);
        request.put(&path).add_header(header,token).json(&form).await.assert_status_ok();
        run_startup_tasks(&ctx).await;
        assert_eq!(test_runs().all(&ctx.db).await.unwrap().len(),1);
    }).await;
}
