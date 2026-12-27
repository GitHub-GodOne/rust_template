//! Independent public rooms and permission-scoped storage grants. Browser-facing
//! endpoints never use the operator's account, JWT or private chat records.
#![allow(clippy::missing_errors_doc)]
mod access;
mod attachments;
mod files;
mod links;
pub(super) use links::publish_file;
pub use links::Publish;
pub(crate) use links::{__path_content, __path_publish, content, link_path, publish};
mod ports;
pub(crate) use access::{__path_enter, __path_info, __path_messages, __path_send};
pub use access::{enter, info, messages, send, Entry, NewMessage};
pub(crate) use attachments::{__path_attach, __path_attachment};
pub use attachments::{attach, attachment};
pub(crate) use files::{__path_browse, __path_download};
pub(crate) use files::{__path_change, __path_upload};
pub use files::{browse, change, download, upload, Change};
pub(crate) use ports::{install, restore, shutdown};

use super::{authorize, require_reauth, SessionExt};
use crate::{
    errors::{ApiError, ApiResult},
    models::rbac,
    responses,
};
use axum::extract::{Path, State};
use loco_rs::{
    app::AppContext,
    hash,
    prelude::{auth, Json, Response},
};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;

fn pool(ctx: &AppContext) -> ApiResult<&PgPool> {
    if !matches!(
        &ctx.db,
        sea_orm::DatabaseConnection::SqlxPostgresPoolConnection(_)
    ) {
        return Err(ApiError::bad_request("公共访问需要 PostgreSQL"));
    }
    Ok(ctx.db.get_postgres_connection_pool())
}

fn db_error(err: sqlx::Error) -> ApiError {
    if err
        .as_database_error()
        .is_some_and(sqlx::error::DatabaseError::is_unique_violation)
    {
        return ApiError::bad_request("访问后缀或监听端口已被使用");
    }
    tracing::error!(error=%err,"public space database operation failed");
    ApiError::internal("公共访问服务暂不可用")
}

#[derive(Clone, Copy, Default, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(default)]
pub struct Permissions {
    upload: bool,
    /// New storage shares default to public uploads. Missing on legacy records means private.
    #[serde(skip_serializing_if = "Option::is_none")]
    auto_publish: Option<bool>,
    create: bool,
    edit: bool,
    rename: bool,
    delete: bool,
    chat_images: bool,
    chat_files: bool,
}

fn require(allowed: bool) -> ApiResult<()> {
    if allowed {
        Ok(())
    } else {
        Err(ApiError::forbidden("该入口未开放此操作"))
    }
}

#[derive(sqlx::FromRow, Serialize)]
struct Space {
    id: i32,
    name: String,
    slug: String,
    kind: String,
    target: String,
    #[serde(skip)]
    fingerprint: String,
    #[serde(skip)]
    password_hash: Option<String>,
    #[serde(skip)]
    revision: i32,
    #[sqlx(json)]
    permissions: Permissions,
    include_private: bool,
    on_main: bool,
    port: Option<i32>,
    enabled: bool,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct SaveSpace {
    name: String,
    slug: String,
    kind: String,
    #[serde(default)]
    target: String,
    #[serde(default)]
    include_private: bool,
    #[serde(default)]
    permissions: Permissions,
    password: Option<String>,
    #[serde(default)]
    clear_password: bool,
    on_main: bool,
    port: Option<u16>,
    enabled: bool,
}

fn validate(p: &SaveSpace) -> ApiResult<()> {
    if p.name.trim().is_empty()
        || p.name.chars().count() > 64
        || p.name.chars().any(char::is_control)
    {
        return Err(ApiError::bad_request("名称需要 1 至 64 个字符"));
    }
    if !(1..=64).contains(&p.slug.len())
        || !p
            .slug
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'-' | b'_'))
    {
        return Err(ApiError::bad_request(
            "后缀仅支持小写字母、数字、短横线和下划线",
        ));
    }
    if (!p.on_main && p.port.is_none()) || p.port.is_some_and(|p| p < 1024) {
        return Err(ApiError::bad_request(
            "请选择主站访问或填写 1024 至 65535 的独立端口",
        ));
    }
    if !matches!(p.kind.as_str(), "chat" | "files" | "library")
        || (p.kind == "chat" && (!p.target.is_empty() || p.include_private))
        || (p.kind != "chat" && p.target.trim().is_empty())
    {
        return Err(ApiError::bad_request("请选择有效的开放内容"));
    }
    if let Some(pwd) = &p.password {
        if p.clear_password || !(4..=128).contains(&pwd.trim().chars().count()) || pwd.len() > 512 {
            return Err(ApiError::bad_request("请设置 4 至 128 位访问密码"));
        }
    }
    Ok(())
}

async fn admin(ctx: &AppContext, auth: &auth::JWT) -> ApiResult<i32> {
    let actor = authorize(ctx, auth, "system:setting:update").await?;
    if !rbac::is_super_admin(&ctx.db, actor.id).await? {
        return Err(ApiError::forbidden("仅超级管理员可以管理公共访问"));
    }
    Ok(actor.id)
}

#[derive(sqlx::FromRow, Serialize)]
struct Target {
    kind: String,
    value: String,
    label: String,
}

#[utoipa::path(
    get,
    path = "/api/admin/public-spaces/targets",
    tag = "public-spaces",
    security(("bearer_auth" = [])),
    responses((status = 200, description = "可分享的已启用存储桶和根目录，不包含存储密钥"))
)]
pub async fn targets(auth: auth::JWT, State(ctx): State<AppContext>) -> ApiResult<Response> {
    admin(&ctx, &auth).await?;
    let mut targets = sqlx::query_as::<_, Target>(
        "SELECT 'library' AS kind, b.id::text AS value,
                concat(p.name, ' / ', b.name, ' (#', b.id, ')') AS label
         FROM storage_buckets b JOIN storage_profiles p
           ON p.id = b.storage_profile_id AND p.tenant_id = b.tenant_id
         WHERE p.enabled AND b.enabled ORDER BY p.name, b.name",
    )
    .fetch_all(pool(&ctx)?)
    .await
    .map_err(db_error)?;
    targets.extend(
        super::file_manager::file_roots(&ctx)
            .await?
            .into_iter()
            .map(|r| Target {
                kind: "files".into(),
                value: r.key,
                label: r.name,
            }),
    );
    Ok(responses::ok(targets))
}

#[utoipa::path(
    get,
    path = "/api/admin/public-spaces",
    tag = "public-spaces",
    security(("bearer_auth" = [])),
    responses((status = 200, description = "公共群组和存储入口、密码状态与独立端口运行状态，不返回访问密码"))
)]
pub async fn list(auth: auth::JWT, State(ctx): State<AppContext>) -> ApiResult<Response> {
    admin(&ctx, &auth).await?;
    let state = ports::runtime(&ctx)?;
    let registry = state.listeners.lock().await;
    let rows = sqlx::query_as::<_, Space>("SELECT * FROM public_spaces ORDER BY id DESC")
        .fetch_all(pool(&ctx)?)
        .await
        .map_err(db_error)?;
    Ok(responses::ok(
        rows.into_iter()
            .map(|row| {
                let mut item = serde_json::json!(row);
                item["protected"] = serde_json::json!(row.password_hash.is_some());
                item["listening"] = serde_json::json!(registry.running(&row));
                item
            })
            .collect::<Vec<_>>(),
    ))
}

#[utoipa::path(
    post,
    path = "/api/admin/public-spaces",
    tag = "public-spaces",
    security(("bearer_auth" = [])),
    request_body = SaveSpace,
    responses((status = 200, description = "创建入口。启用端口时先尝试监听，再提交配置"))
)]
pub async fn create(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    session: SessionExt,
    Json(data): Json<SaveSpace>,
) -> ApiResult<Response> {
    save(&ctx, &auth, &session, None, data).await
}

#[utoipa::path(
    put,
    path = "/api/admin/public-spaces/{id}",
    tag = "public-spaces",
    security(("bearer_auth" = [])),
    params(("id"=i32, Path)),
    request_body = SaveSpace,
    responses((status = 200, description = "更新入口并撤销旧访客凭据。省略密码保留原值，clear_password 显式清除"))
)]
pub async fn update(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    session: SessionExt,
    Path(id): Path<i32>,
    Json(data): Json<SaveSpace>,
) -> ApiResult<Response> {
    save(&ctx, &auth, &session, Some(id), data).await
}

async fn save(
    ctx: &AppContext,
    auth: &auth::JWT,
    session: &SessionExt,
    id: Option<i32>,
    mut data: SaveSpace,
) -> ApiResult<Response> {
    let actor = admin(ctx, auth).await?;
    require_reauth(ctx, session).await?;
    validate(&data)?;
    if data.kind != "chat" && data.permissions.upload {
        data.permissions.auto_publish.get_or_insert(id.is_none());
    } else {
        data.permissions.auto_publish = None;
    }
    let db = pool(ctx)?;
    let state = ports::runtime(ctx)?;
    let mut registry = state.listeners.lock().await;
    let old = if let Some(id) = id {
        let old = sqlx::query_as::<_, Space>("SELECT * FROM public_spaces WHERE id=$1")
            .bind(id)
            .fetch_optional(db)
            .await
            .map_err(db_error)?
            .ok_or_else(missing)?;
        if old.kind != data.kind {
            return Err(ApiError::bad_request("不能更改公共入口的类型"));
        }
        Some(old)
    } else {
        None
    };
    let fingerprint = if data.enabled {
        files::fingerprint(ctx, &data.kind, &data.target).await?
    } else {
        String::new()
    };
    let hash = match data.password {
        Some(password) => Some(
            tokio::task::spawn_blocking(move || hash::hash_password(&password))
                .await
                .map_err(|_| ApiError::internal("保存密码失败"))?
                .map_err(|_| ApiError::internal("保存密码失败"))?,
        ),
        None if data.clear_password => None,
        None => old.and_then(|s| s.password_hash),
    };
    let socket = registry
        .reserve(ctx, id, data.port.filter(|_| data.enabled))
        .await?;
    let sql = if id.is_some() {
        "UPDATE public_spaces SET name=$1, slug=$2, kind=$3, target=$4,
                fingerprint=$5, password_hash=$6, include_private=$7, on_main=$8,
                port=$9, enabled=$10, permissions=$12, revision=revision+1, updated_at=now()
         WHERE id=$11 RETURNING *"
    } else {
        "INSERT INTO public_spaces(name, slug, kind, target, fingerprint, password_hash,
                                   include_private, on_main, port, enabled, created_by, permissions)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12) RETURNING *"
    };
    let row = sqlx::query_as::<_, Space>(sql)
        .bind(data.name.trim())
        .bind(data.slug)
        .bind(data.kind)
        .bind(data.target)
        .bind(fingerprint)
        .bind(hash)
        .bind(data.include_private)
        .bind(data.on_main)
        .bind(data.port.map(i32::from))
        .bind(data.enabled)
        .bind(id.unwrap_or(actor))
        .bind(sqlx::types::Json(data.permissions))
        .fetch_one(db)
        .await
        .map_err(db_error)?;
    registry.apply(ctx, &row, socket).await;
    state.revoke(row.id);
    tracing::info!(
        actor,
        space = row.id,
        enabled = row.enabled,
        "public space saved"
    );
    Ok(responses::ok(row))
}

#[utoipa::path(
    delete,
    path = "/api/admin/public-spaces/{id}",
    tag = "public-spaces",
    security(("bearer_auth" = [])),
    params(("id"=i32, Path)),
    responses((status = 200, description = "关闭入口，删除该群的访客消息。存储中的文件保留"))
)]
pub async fn remove(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    session: SessionExt,
    Path(id): Path<i32>,
) -> ApiResult<Response> {
    let actor = admin(&ctx, &auth).await?;
    require_reauth(&ctx, &session).await?;
    let state = ports::runtime(&ctx)?;
    let mut registry = state.listeners.lock().await;
    let result = sqlx::query("DELETE FROM public_spaces WHERE id=$1")
        .bind(id)
        .execute(pool(&ctx)?)
        .await
        .map_err(db_error)?;
    if result.rows_affected() == 0 {
        return Err(missing());
    }
    registry.stop(id).await;
    state.revoke(id);
    tracing::info!(actor, space = id, "public space removed");
    Ok(responses::ok(responses::EmptyData {}))
}

fn invitation_for(ctx: &AppContext, space: &Space) -> ApiResult<super::share_link::Grant> {
    let hash = space.password_hash.as_ref().ok_or_else(missing)?;
    super::share_link::Grant::new(
        ctx,
        format!(
            "space:{}:{}:{}:{hash}",
            space.id, space.revision, space.slug
        ),
    )
}

#[utoipa::path(
    post, path="/api/admin/public-spaces/{id}/invitation",tag="public-spaces",
    security(("bearer_auth"=[])),params(("id"=i32,Path)),
    responses((status=200,description="生成当前入口直达凭证。使用 URL 片段 #access= 传递，访客将凭证作为 access 提交。编辑、停用或删除入口即撤销。"))
)]
pub async fn invitation(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    session: SessionExt,
    Path(id): Path<i32>,
) -> ApiResult<Response> {
    admin(&ctx, &auth).await?;
    require_reauth(&ctx, &session).await?;
    let row = sqlx::query_as::<_, Space>("SELECT * FROM public_spaces WHERE enabled AND id=$1")
        .bind(id)
        .fetch_optional(pool(&ctx)?)
        .await
        .map_err(db_error)?
        .ok_or_else(missing)?;
    Ok(invitation_for(&ctx, &row)?.issue())
}

fn missing() -> ApiError {
    ApiError::not_found("公共入口不存在或已关闭")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_invalid_or_unroutable_grants() {
        let mut config: SaveSpace = serde_json::from_value(serde_json::json!({
            "name":"chat","slug":"a-room","kind":"chat","enabled":true,"on_main":true
        }))
        .unwrap();
        assert!(validate(&config).is_ok());
        config.on_main = false;
        assert!(validate(&config).is_err());
        config.port = Some(443);
        assert!(validate(&config).is_err());
        config.port = Some(8040);
        assert!(validate(&config).is_ok());
        config.slug = "../other".into();
        assert!(validate(&config).is_err());
        config.slug = "photos".into();
        config.kind = "library".into();
        assert!(validate(&config).is_err());
        config.target = "12".into();
        assert!(validate(&config).is_ok());
        config.password = Some("   ".into());
        assert!(validate(&config).is_err());
    }
}
