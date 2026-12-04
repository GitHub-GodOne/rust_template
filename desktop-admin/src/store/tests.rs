use super::*;

#[test]
fn probe_key_survives_restart_for_the_same_server_and_can_be_cleared() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("admin.json");
    std::fs::write(
        &path,
        r#"{"database_url":"postgres://example/dev","other":17,"api_key":"legacy"}"#,
    )?;
    let config = read_config(&path)?;
    assert_eq!(credentials::load(&config)?, "legacy");
    credentials::save(&path, &config.server_url, "fixture-key-123")?;
    let doc: serde_json::Value = serde_json::from_slice(&std::fs::read(&path)?)?;
    assert_eq!(doc["other"], 17);
    assert_eq!(doc["database_url"], "postgres://example/dev");
    assert!(doc.get("api_key").is_none());
    #[cfg(windows)]
    assert!(!doc.to_string().contains("fixture-key-123"));
    let mut config = read_config(&path)?;
    assert_eq!(credentials::load(&config)?, "fixture-key-123");
    assert!(credentials::save(&path, "https://other.invalid", "different").is_err());
    config.server_url = "https://other.invalid".into();
    assert_eq!(credentials::load(&config)?, "");
    credentials::save(&path, &default_server(), "")?;
    assert_eq!(credentials::load(&read_config(&path)?)?, "");
    Ok(())
}

#[test]
fn older_config_uses_the_same_loopback_host_as_the_desktop_client() {
    let old: Config =
        serde_json::from_str(r#"{"database_url":"postgres://example/demo"}"#).unwrap();
    let example: Config = serde_json::from_str(include_str!("../../admin.example.json")).unwrap();
    assert_eq!(old.server_url, "http://localhost:5155");
    assert_eq!(example.server_url, old.server_url);
}

#[test]
#[ignore = "reads an installed backend database using STUDIO_TEST_CONFIG"]
fn installed_configuration_loads() -> Result<()> {
    tokio::runtime::Runtime::new()?.block_on(async {
        let config = std::env::var("STUDIO_TEST_CONFIG")?;
        let pool = connect(&read_config(Path::new(&config))?).await?;
        let snapshot = load(&pool).await?;
        if let Some(live) = snapshot.versions.published {
            serde_json::from_str::<Manifest>(&live)?.validate()?;
        }
        pool.close().await;
        Ok(())
    })
}

#[test]
#[ignore = "requires STUDIO_TEST_DATABASE_URL and PostgreSQL temporary tables"]
fn postgres_publish_and_grant() -> Result<()> {
    tokio::runtime::Runtime::new()?.block_on(async {
        // Every connection resolves unqualified names exclusively in its temporary schema.
        let pool = PgPoolOptions::new()
            .max_connections(1)
            .after_connect(|conn, _| Box::pin(async move {
                sqlx::query("SET search_path TO pg_temp").execute(conn).await?;
                Ok(())
            }))
            .connect(&std::env::var("STUDIO_TEST_DATABASE_URL")?).await?;
        sqlx::raw_sql("
            CREATE TEMP TABLE system_settings (key text PRIMARY KEY,name text,group_key text,value text,value_type text,is_public boolean,is_builtin boolean,is_encrypted boolean,sort_order integer,created_at timestamptz,updated_at timestamptz);
            CREATE TEMP TABLE roles (id integer PRIMARY KEY,name text,code text,tenant_id integer,enabled boolean);
            CREATE TEMP TABLE permissions (id serial PRIMARY KEY,name text,code text UNIQUE,group_name text,created_at timestamptz,updated_at timestamptz);
            CREATE TEMP TABLE operation_logs (trace_id text, log_type text, level text, module text, action text, message text, method text, path text, status integer, error_message text, created_at timestamptz, updated_at timestamptz);
            CREATE TEMP TABLE role_permissions (role_id integer REFERENCES roles,permission_id integer REFERENCES permissions,created_at timestamptz,updated_at timestamptz, PRIMARY KEY (role_id,permission_id));
            INSERT INTO roles VALUES (1,'开发者','developer',NULL,true),(2,'管理员','super_admin',NULL,true);
        ").execute(&pool).await?;
        let record = desktop_theme::diagnostics::Record {
            trace_id: desktop_theme::diagnostics::new_id().to_string(),
            time: "2026-12-02T07:08:38+08:00".into(), system: "桌面管理端",
            operation: "试查查询接口".into(), code: "NETWORK_ERROR".into(),
            service: Some("GET /api/admin/dashboard/overview".into()), status: None,
            network: Some("http://127.0.0.1:5155 · 目标端口拒绝连接".into()),
        };
        record_diagnostic(&pool, &record).await?;
        record_diagnostic(&pool, &record).await?;
        let entries: Vec<(String, String, String, Option<i32>)> = sqlx::query_as(
            "SELECT message, method, path, status FROM operation_logs WHERE trace_id = $1 AND log_type = 'desktop'"
        ).bind(&record.trace_id).fetch_all(&pool).await?;
        assert_eq!(entries, [(record.code, "GET".into(), "/api/admin/dashboard/overview".into(), None)]);
        let initial = load(&pool).await?;
        assert!(initial.versions.draft.is_none() && initial.versions.published.is_none());
        let mut doc = Manifest::default();
        doc.pages[0].title = "新标题".into();
        let mut page = desktop_schema::Page::blank();
        page.key = "test-customers".into();
        page.endpoint = "admin/customers".into();
        page.fields[0].query = "keyword".into();
        page.fields[0].query_required = true;
        page.fields[0].required = true;
        page.fields[0].layout.query.right = true;
        page.fields[0].layout.edit.height = Some(72);
        page.fields[0].layout.column_width = Some(280);
        doc.pages.push(page);
        let draft = save(&pool, initial.versions.clone(), &doc, false).await?;
        assert!(draft.published.is_none());
        assert!(save(&pool, initial.versions, &doc, true).await.is_err());
        let live = save(&pool, draft, &doc, true).await?;
        assert_eq!(live.published, live.draft);
        let stored = load(&pool).await?.versions.published.unwrap();
        let reloaded: Manifest = serde_json::from_str(&stored)?;
        let customer = reloaded.pages.last().unwrap();
        assert_eq!(customer.fields[0].layout, doc.pages.last().unwrap().fields[0].layout);
        assert!(customer.fields[0].required && customer.fields[0].query_required);
        doc.pages[0].key.clear();
        assert!(save(&pool, live.clone(), &doc, true).await.is_err());
        assert_eq!(load(&pool).await?.versions.published, live.published);
        let p = register_permission(&pool, "customer:new".into(), "新增客户".into(), "客户".into()).await?;
        let empty = Grants::new();
        let wanted = Grants::from([p.id]);
        assign(&pool, 1, &empty, &wanted).await?;
        assert!(assign(&pool, 1, &empty, &empty).await.is_err());
        assert!(assign(&pool, 1, &wanted, &Grants::from([9999])).await.is_err());
        assert_eq!(load(&pool).await?.grants.get(&1), Some(&wanted));
        assert!(assign(&pool, 2, &empty, &wanted).await.is_err());
        assign(&pool, 1, &wanted, &empty).await?;
        assert!(!load(&pool).await?.grants.contains_key(&1));
        pool.close().await;
        Ok(())
    })
}
