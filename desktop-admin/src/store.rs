use anyhow::{Context, Result, ensure};
use desktop_schema::{DRAFT, Manifest, PUBLISHED};
use serde::Deserialize;
use sqlx::{PgPool, Postgres, Transaction, postgres::PgPoolOptions};
pub mod credentials;
#[cfg(test)]
mod tests;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    time::Duration,
};

#[derive(Deserialize)]
pub struct Config {
    #[serde(default = "default_server")]
    pub server_url: String,
    #[serde(default, alias = "api_key")]
    pub api_token: String,
    #[serde(default)]
    saved_probe_key: Option<credentials::SavedKey>,
    database_url: String,
}
fn default_server() -> String {
    "http://localhost:5155".into()
}

pub fn config_path() -> Result<PathBuf> {
    let exe = std::env::current_exe()?;
    let adjacent = exe.with_file_name("admin.json");
    let project = Path::new(env!("CARGO_MANIFEST_DIR"));
    if !adjacent.exists()
        && exe.starts_with(project.parent().unwrap_or(project).join("desktop/target"))
        && project.join("Cargo.toml").exists()
    {
        return Ok(project.join("admin.json"));
    }
    Ok(adjacent)
}
pub fn read_config(path: &Path) -> Result<Config> {
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("请在 {} 配置数据库地址", path.display()))?;
    let config: Config =
        serde_json::from_str(text.trim_start_matches('\u{feff}')).context("admin.json 格式错误")?;
    Ok(config)
}

pub async fn connect(config: &Config) -> Result<PgPool> {
    ensure!(
        config.database_url.starts_with("postgres://")
            || config.database_url.starts_with("postgresql://"),
        "数据库地址需使用 PostgreSQL 格式"
    );
    PgPoolOptions::new()
        .max_connections(2)
        .acquire_timeout(Duration::from_secs(8))
        .connect(&config.database_url)
        .await
        .context("无法连接配置的 PostgreSQL 数据库")
}

/// Index only the structured diagnostic. Server messages and form values stay out of audit storage.
pub async fn record_diagnostic(
    db: &PgPool,
    record: &desktop_theme::diagnostics::Record,
) -> Result<()> {
    let (method, path) = record
        .service
        .as_deref()
        .and_then(|s| s.split_once(' '))
        .map_or((None, None), |(method, path)| (Some(method), Some(path)));
    let mut tx = db.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext('desktop_diagnostic'), hashtext($1))")
        .bind(&record.trace_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO operation_logs
         (trace_id, log_type, level, module, action, message, method, path, status, error_message, created_at, updated_at)
         SELECT $1, 'desktop', 'error', $2, $3, $4, $5, $6, $7, $8, $9::text::timestamptz, NOW()
         WHERE NOT EXISTS (SELECT 1 FROM operation_logs WHERE trace_id = $1 AND log_type = 'desktop' AND module = $2)"
    ).bind(&record.trace_id).bind(record.system).bind(&record.operation).bind(&record.code)
        .bind(method).bind(path).bind(record.status.map(i32::from)).bind(&record.network)
        .bind(&record.time).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(())
}
#[derive(Clone, Default)]
pub struct Versions {
    pub draft: Option<String>,
    pub published: Option<String>,
}
#[derive(Clone)]
pub struct Role {
    pub id: i32,
    pub name: String,
    pub code: String,
    pub tenant: Option<i32>,
}
#[derive(Clone)]
pub struct Permission {
    pub group: String,
    pub id: i32,
    pub name: String,
    pub code: String,
}
pub type Grants = BTreeSet<i32>;
pub struct Snapshot {
    pub versions: Versions,
    pub roles: Vec<Role>,
    pub permissions: Vec<Permission>,
    pub grants: BTreeMap<i32, Grants>,
}
async fn versions(tx: &mut Transaction<'_, Postgres>) -> Result<Versions> {
    let rows: Vec<(String, String)> =
        sqlx::query_as("SELECT key,value FROM system_settings WHERE key IN ($1,$2)")
            .bind(DRAFT)
            .bind(PUBLISHED)
            .fetch_all(&mut **tx)
            .await?;
    let mut values: BTreeMap<_, _> = rows.into_iter().collect();
    Ok(Versions {
        draft: values.remove(DRAFT),
        published: values.remove(PUBLISHED),
    })
}
pub async fn load(pool: &PgPool) -> Result<Snapshot> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await?;
    let versions = versions(&mut tx).await?;
    let roles = sqlx::query_as::<_, (i32, String, String, Option<i32>)>(
        "SELECT id,name,code,tenant_id FROM roles WHERE enabled ORDER BY name,id",
    )
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .map(|(id, name, code, tenant)| Role {
        id,
        name,
        code,
        tenant,
    })
    .collect();
    let permissions = sqlx::query_as::<_, (i32, String, String, String)>(
        "SELECT id,name,code,COALESCE(NULLIF(group_name,''),'其他') FROM permissions ORDER BY group_name,code",
    )
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .map(|(id, name, code, group)| Permission { id, name, code, group })
    .collect();
    let mut grants = BTreeMap::<i32, Grants>::new();
    for (role, permission) in
        sqlx::query_as::<_, (i32, i32)>("SELECT role_id,permission_id FROM role_permissions")
            .fetch_all(&mut *tx)
            .await?
    {
        grants.entry(role).or_default().insert(permission);
    }
    tx.commit().await?;
    Ok(Snapshot {
        versions,
        roles,
        permissions,
        grants,
    })
}
async fn put(
    tx: &mut Transaction<'_, Postgres>,
    key: &str,
    label: &str,
    value: &str,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO system_settings
         (key, name, group_key, value, value_type, is_public, is_builtin,
          is_encrypted, sort_order, created_at, updated_at)
         VALUES ($1, $2, 'desktop', $3, 'json', false, false, false, 0, now(), now())
         ON CONFLICT (key) DO UPDATE SET value = excluded.value, updated_at = now()",
    )
    .bind(key)
    .bind(label)
    .bind(value)
    .execute(&mut **tx)
    .await?;
    Ok(())
}
pub async fn save(
    pool: &PgPool,
    expected: Versions,
    doc: &Manifest,
    publish: bool,
) -> Result<Versions> {
    if publish {
        doc.validate()?;
    }
    let text = serde_json::to_string(doc)?;
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(1684366196,1)")
        .execute(&mut *tx)
        .await?;
    let current = versions(&mut tx).await?;
    ensure!(
        current.draft == expected.draft && (!publish || current.published == expected.published),
        "其他开发者已更新配置，请重新载入后合并修改"
    );
    put(&mut tx, DRAFT, "桌面页面草稿", &text).await?;
    if publish {
        put(&mut tx, PUBLISHED, "桌面已发布页面", &text).await?;
    }
    tx.commit().await?;
    Ok(Versions {
        draft: Some(text.clone()),
        published: if publish {
            Some(text)
        } else {
            current.published
        },
    })
}
pub async fn assign(pool: &PgPool, role: i32, expected: &Grants, wanted: &Grants) -> Result<()> {
    let mut tx = pool.begin().await?;
    let code: String =
        sqlx::query_scalar("SELECT code FROM roles WHERE id=$1 AND enabled FOR UPDATE")
            .bind(role)
            .fetch_one(&mut *tx)
            .await?;
    ensure!(code != "super_admin", "超级管理员已拥有全部权限");
    let current: Grants =
        sqlx::query_scalar::<_, i32>("SELECT permission_id FROM role_permissions WHERE role_id=$1")
            .bind(role)
            .fetch_all(&mut *tx)
            .await?
            .into_iter()
            .collect();
    ensure!(
        &current == expected,
        "角色权限已被其他开发者修改，请重新载入"
    );
    for id in expected.difference(wanted) {
        sqlx::query("DELETE FROM role_permissions WHERE role_id=$1 AND permission_id=$2")
            .bind(role)
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    for id in wanted.difference(expected) {
        sqlx::query(
            "INSERT INTO role_permissions (role_id, permission_id, created_at, updated_at)
             VALUES ($1, $2, now(), now())",
        )
        .bind(role)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}
pub async fn register_permission(
    pool: &PgPool,
    code: String,
    name: String,
    group: String,
) -> Result<Permission> {
    ensure!(
        !name.trim().is_empty()
            && !group.trim().is_empty()
            && !code.is_empty()
            && code
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b':' | b'_' | b'-' | b'.')),
        "请输入权限名称、分组和有效权限码"
    );
    let id = sqlx::query_scalar(
        "INSERT INTO permissions (code, name, group_name, created_at, updated_at)
         VALUES ($1, $2, $3, now(), now()) RETURNING id",
    )
    .bind(&code)
    .bind(name.trim())
    .bind(group.trim())
    .fetch_one(pool)
    .await
    .context("注册权限失败，请确认权限码唯一")?;
    Ok(Permission {
        id,
        code,
        name,
        group,
    })
}
