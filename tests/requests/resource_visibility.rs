use super::prepare_data::auth_header;
use gpt_images::{
    app::App,
    models::_entities::{command_api_keys, command_templates, user_roles, users},
    responses::ApiResponse,
    views::auth::LoginResponse,
};
use loco_rs::{testing::prelude::*, TestServer};
use sea_orm::{ActiveModelTrait, ColumnTrait, EntityTrait, QueryFilter, Set};
use serde_json::{json, Value};
use serial_test::serial;

async fn items(request: &TestServer, token: &str) -> Vec<i64> {
    let (k, v) = auth_header(token);
    let response = request
        .get("/api/admin/commands?keyword=visibility-fixture")
        .add_header(k, v)
        .await;
    assert_eq!(response.status_code(), 200, "{}", response.text());
    let page: Value = serde_json::from_str(&response.text()).unwrap();
    let rows = page["data"]["items"].as_array().unwrap();
    assert_eq!(rows.len() as u64, page["data"]["total"].as_u64().unwrap());
    rows.iter()
        .map(|r| r["created_by"].as_i64().unwrap())
        .collect()
}

async fn grant(request: &TestServer, token: &str, scope: &str) {
    let (k, v) = auth_header(token);
    let r = request
        .put("/api/admin/roles/1/resource-visibility")
        .add_header(k, v)
        .json(&json!({"resource":"commands","scope":scope}))
        .await;
    assert_eq!(r.status_code(), 200, "{}", r.text());
}

#[tokio::test]
#[serial]
async fn resource_visibility_enforces_owner_department_role_and_tenant() {
    request::<App, _, _>(|request, ctx| async move {
        seed::<App>(&ctx).await.unwrap();
        let login = request
            .post("/api/auth/login")
            .json(&json!({"email":"admin@example.com","password":"1234"}))
            .await;
        let token = serde_json::from_str::<ApiResponse<LoginResponse>>(&login.text())
            .unwrap()
            .data
            .unwrap()
            .token;
        let (k, v) = auth_header(&token);
        let defaults = request
            .get("/api/admin/roles/1/resource-visibility")
            .add_header(k, v)
            .await;
        assert_eq!(defaults.status_code(), 200);
        let defaults: Value = serde_json::from_str(&defaults.text()).unwrap();
        assert_eq!(defaults["data"]["commands"], "owner");
        let mut records = vec![];
        for owner in 1..=3 {
            records.push(
                command_templates::ActiveModel {
                    code: Set(format!("visibility-fixture-{owner}")),
                    name: Set("visibility-fixture".to_string()),
                    command: Set("fixture".to_string()),
                    working_directory: Set(".".to_string()),
                    enabled: Set(false),
                    created_by: Set(Some(owner)),
                    ..Default::default()
                }
                .insert(&ctx.db)
                .await
                .unwrap(),
            );
        }
        assert_eq!(items(&request, &token).await, vec![3]);
        let path = format!("/api/admin/commands/{}", records[0].id);
        let (k, v) = auth_header(&token);
        assert!(!request
            .get(&path)
            .add_header(k, v)
            .await
            .status_code()
            .is_success());
        grant(&request, &token, "tenant").await;
        assert_eq!(items(&request, &token).await, vec![3, 1]);
        let (k, v) = auth_header(&token);
        assert_eq!(request.get(&path).add_header(k, v).await.status_code(), 200);
        let (k, v) = auth_header(&token);
        assert!(!request
            .delete(&path)
            .add_header(k, v)
            .await
            .status_code()
            .is_success());
        command_api_keys::ActiveModel {
            name: Set("visibility-fixture".into()),
            token: Set("disabled-fixture".into()),
            enabled: Set(false),
            created_by: Set(Some(1)),
            ..Default::default()
        }
        .insert(&ctx.db)
        .await
        .unwrap();
        let (k, v) = auth_header(&token);
        let keys = request
            .get("/api/admin/api-keys?keyword=visibility-fixture")
            .add_header(k, v)
            .await;
        assert_eq!(keys.status_code(), 200);
        let keys: Value = serde_json::from_str(&keys.text()).unwrap();
        assert_eq!(keys["data"]["total"], 0);
        grant(&request, &token, "role").await;
        assert_eq!(items(&request, &token).await, vec![3]);
        for id in [1, 2] {
            user_roles::ActiveModel {
                user_id: Set(id),
                role_id: Set(1),
                ..Default::default()
            }
            .insert(&ctx.db)
            .await
            .unwrap();
        }
        assert_eq!(items(&request, &token).await, vec![3, 1]);
        grant(&request, &token, "department").await;
        for (department, expected) in [(1, vec![3, 1]), (2, vec![3])] {
            users::Entity::update_many()
                .col_expr(
                    users::Column::CurrentDepartmentId,
                    sea_orm::sea_query::Expr::value(department),
                )
                .filter(users::Column::Id.eq(3))
                .exec(&ctx.db)
                .await
                .unwrap();
            assert_eq!(items(&request, &token).await, expected);
        }
        grant(&request, &token, "owner").await;
        assert_eq!(items(&request, &token).await, vec![3]);
    })
    .await;
}
