use gpt_images::app::App;
use loco_rs::testing::prelude::*;
use sea_orm::{ConnectionTrait, DbBackend, Statement};
use serde_json::{json, Value};
use serial_test::serial;

use super::prepare_data::auth_header;

/// Runs pg_dump/pg_restore/psql against an explicitly disposable PostgreSQL DB.
#[tokio::test]
#[serial]
#[ignore = "requires a disposable loco_backup_check_* database and PostgreSQL tools on PATH"]
async fn backup_library_and_transactional_restores() {
    let url = url::Url::parse(&std::env::var("DATABASE_URL").unwrap()).unwrap();
    assert!(url.path().starts_with("/loco_backup_check_"));
    request::<App, _, _>(exercise).await;
}

async fn exercise(server: loco_rs::TestServer, ctx: loco_rs::app::AppContext) {
    seed::<App>(&ctx).await.unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().to_str().unwrap();
    for sql in [
        "UPDATE storage_buckets SET local_root=$1 WHERE id=1",
        "UPDATE system_settings SET value=$1 WHERE key='backup.storage_root'",
    ] {
        ctx.db
            .execute(Statement::from_sql_and_values(
                DbBackend::Postgres,
                sql,
                [path.into()],
            ))
            .await
            .unwrap();
    }
    ctx.db.execute_unprepared(r#"CREATE SCHEMA "Case Study";
            CREATE TABLE "Case Study"."Parent ""A""" (id integer GENERATED ALWAYS AS IDENTITY PRIMARY KEY, val text);
            CREATE TABLE "Case Study"."Child" (id integer PRIMARY KEY REFERENCES "Case Study"."Parent ""A"""(id));
            CREATE TABLE "Case Study".untouched (val text);
            INSERT INTO "Case Study"."Parent ""A""" (val) VALUES ('before');
            ALTER TABLE "Case Study"."Parent ""A""" ALTER COLUMN id RESTART WITH 41;
            INSERT INTO "Case Study"."Child" VALUES (1);
            INSERT INTO "Case Study".untouched VALUES ('before');"#).await.unwrap();
    let login = server
        .post("/api/auth/login")
        .json(&json!({"email":"admin@example.com","password":"1234"}))
        .await;
    let token = login.json::<Value>()["data"]["token"]
        .as_str()
        .unwrap()
        .to_owned();
    let (key, value) = auth_header(&token);
    let get = |route: &str| server.get(route).add_header(key.clone(), value.clone());
    let post = |route: &str| server.post(route).add_header(key.clone(), value.clone());
    let destinations = get("/api/admin/backups/destinations").await.json::<Value>();
    assert!(destinations["data"]
        .as_array()
        .unwrap()
        .iter()
        .any(|d| d["kind"] == "library" && d["id"] == "1"));
    let created = post("/api/admin/backups")
        .json(&json!({"delivery_targets":["library:1"]}))
        .await;
    created.assert_status_ok();
    let backup = &created.json::<Value>()["data"];
    let route = format!("/api/admin/backups/{}", backup["id"]);
    let status: Value = serde_json::from_str(backup["delivery_status"].as_str().unwrap()).unwrap();
    assert!(
        status["library:1"]
            .as_str()
            .unwrap()
            .starts_with("success:"),
        "{status}"
    );
    let repeat = post(&format!("{route}/deliver"))
        .json(&json!({"delivery_targets":["library:1"]}))
        .await;
    assert_eq!(
        repeat.json::<Value>()["data"]["delivery_status"],
        backup["delivery_status"]
    );
    let file = ctx
        .db
        .query_one(Statement::from_string(
            DbBackend::Postgres,
            "SELECT object_key,visibility,sha256,url FROM upload_files WHERE category='数据库备份'",
        ))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(file.try_get::<String>("", "visibility").unwrap(), "private");
    assert!(file
        .try_get::<String>("", "url")
        .unwrap()
        .ends_with("/download"));
    assert_eq!(
        file.try_get::<String>("", "sha256").unwrap(),
        backup["sha256"]
    );
    assert_eq!(
        std::fs::read(
            tmp.path()
                .join(file.try_get::<String>("", "object_key").unwrap())
        )
        .unwrap(),
        std::fs::read(backup["storage_path"].as_str().unwrap()).unwrap()
    );
    let catalog = get(&format!("{route}/archive")).await;
    catalog.assert_status_ok();
    let manifest = catalog.json::<Value>();
    let tables = manifest["data"]["tables"].as_array().unwrap();
    let id = |name: &str| {
        tables
            .iter()
            .find(|t| t["schema"] == "Case Study" && t["name"] == name)
            .unwrap()["id"]
            .as_u64()
            .unwrap()
    };
    let parent = id("Parent \"A\"");
    let child = id("Child");
    post("/api/auth/reauth")
        .json(&json!({"password":"1234"}))
        .await
        .assert_status_ok();
    let endpoint = format!("{route}/restore");
    let selected = |ids: Value| {
        post(&endpoint).json(&json!({"confirm_phrase":"RESTORE DATABASE","table_ids":ids}))
    };
    for invalid in [json!([]), json!([0]), json!([parent, parent]), Value::Null] {
        assert!(!selected(invalid).await.status_code().is_success());
    }
    let backup_id = i32::try_from(backup["id"].as_i64().unwrap()).unwrap();
    ctx.db.execute(Statement::from_sql_and_values(DbBackend::Postgres,
        "WITH saved AS (
            INSERT INTO db_connections(name,db_type,read_only,sort_order,user_id)
            SELECT 'Read-only backup source','postgres',true,0,id FROM users WHERE email='admin@example.com'
            RETURNING id
        ) UPDATE database_backups SET database_connection_id=saved.id FROM saved WHERE database_backups.id=$1",
        [backup_id.into()])).await.unwrap();
    selected(json!([child])).await.assert_status_forbidden();
    ctx.db
        .execute(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "UPDATE database_backups SET database_connection_id=NULL WHERE id=$1",
            [backup_id.into()],
        ))
        .await
        .unwrap();
    ctx.db
        .execute_unprepared(
            r#"UPDATE "Case Study"."Parent ""A""" SET val='after';
            UPDATE "Case Study".untouched SET val='keep';"#,
        )
        .await
        .unwrap();
    let check = |sql: &'static str| {
        let db = &ctx.db;
        async move {
            db.query_one(Statement::from_string(DbBackend::Postgres, sql))
                .await
                .unwrap()
                .unwrap()
                .try_get::<String>("", "val")
                .unwrap()
        }
    };
    let parent_sql = r#"SELECT val FROM "Case Study"."Parent ""A""" WHERE id=1"#;
    let other_sql = r#"SELECT val FROM "Case Study".untouched"#;
    let rejected = selected(json!([parent])).await;
    assert_eq!(
        rejected.json::<Value>()["data"]["status"],
        "failed",
        "{}",
        rejected.text()
    );
    assert_eq!(check(parent_sql).await, "after");
    ctx.db.execute_unprepared(r#"ALTER TABLE "Case Study"."Child" ADD CONSTRAINT force_copy_failure CHECK (id>2) NOT VALID"#).await.unwrap();
    let copy_failure = selected(json!([child, parent])).await;
    assert_eq!(copy_failure.json::<Value>()["data"]["status"], "failed");
    assert_eq!(check(parent_sql).await, "after");
    ctx.db
        .execute_unprepared(
            r#"ALTER TABLE "Case Study"."Child" DROP CONSTRAINT force_copy_failure"#,
        )
        .await
        .unwrap();
    let restored = selected(json!([child, parent])).await;
    assert_eq!(
        restored.json::<Value>()["data"]["status"],
        "success",
        "{}",
        restored.text()
    );
    assert_eq!(check(parent_sql).await, "before");
    assert_eq!(check(other_sql).await, "keep");
    assert_eq!(check(r#"INSERT INTO "Case Study"."Parent ""A"""(val) VALUES ('next') RETURNING id::text AS val"#).await,"41");
    let full = post(&endpoint)
        .json(&json!({"confirm_phrase":"RESTORE DATABASE"}))
        .await;
    let audit = &full.json::<Value>()["data"];
    assert_eq!(audit["status"], "success", "{}", full.text());
    assert_eq!(check(other_sql).await, "before");
    let safety = get(&format!(
        "/api/admin/backups/{}",
        audit["pre_restore_backup_id"]
    ))
    .await;
    assert!(std::path::Path::new(
        safety.json::<Value>()["data"]["storage_path"]
            .as_str()
            .unwrap()
    )
    .is_file());
    let history = get(&format!(
        "/api/admin/backups/{}/restores",
        audit["backup_id"]
    ))
    .await;
    assert!(history.json::<Value>()["data"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["id"] == audit["id"]));
    std::fs::write(backup["storage_path"].as_str().unwrap(), b"damaged").unwrap();
    get(&format!(
        "/api/admin/backups/{}/archive",
        audit["backup_id"]
    ))
    .await
    .assert_status_bad_request();
}
