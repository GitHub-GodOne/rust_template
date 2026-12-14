#![allow(clippy::missing_errors_doc)]
use crate::{
    controllers::admin::authorize,
    errors::{ApiError, ApiResult},
    models::_entities::rathole_profiles,
    responses,
    services::rathole_manager as manager,
};
use axum::extract::Path;
use chrono::Utc;
use loco_rs::prelude::*;
use sea_orm::{ActiveModelTrait, EntityTrait, ModelTrait, Set};
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct SaveProfile {
    pub name: String,
    pub mode: String,
    pub config_toml: String,
    pub enabled: Option<bool>,
    pub activate_at: Option<chrono::DateTime<chrono::FixedOffset>>,
}
#[derive(Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct ValidateProfile {
    pub mode: String,
    pub config_toml: String,
}
#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct GenerateKeyRequest {
    pub curve: Option<String>,
}
#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct ProfileRecord {
    pub id: i32,
    pub name: String,
    pub mode: String,
    pub config_toml: String,
    pub enabled: bool,
    pub status: String,
    pub last_error: Option<String>,
    pub running: bool,
    pub activate_at: Option<String>,
    pub pending_config: Option<rathole_profiles::ProfileConfig>,
    pub has_active_config: bool,
    pub created_at: String,
    pub updated_at: String,
}
fn record(item: rathole_profiles::Model) -> ProfileRecord {
    ProfileRecord {
        id: item.id,
        name: item.name,
        mode: item.mode,
        has_active_config: !item.config_toml.is_empty(),
        config_toml: item.config_toml,
        activate_at: item.activate_at.map(|at| at.to_rfc3339()),
        pending_config: item.pending_config,
        enabled: item.enabled,
        status: item.status,
        last_error: item.last_error,
        running: crate::services::rathole_manager::is_running(item.id),
        created_at: item.created_at.to_rfc3339(),
        updated_at: item.updated_at.to_rfc3339(),
    }
}
fn mode_ok(mode: &str) -> bool {
    matches!(mode, "auto" | "server" | "client")
}
async fn validate_save(p: &SaveProfile) -> ApiResult<()> {
    if p.activate_at.is_some_and(|at| at <= Utc::now()) {
        return Err(ApiError::bad_request("生效时间必须晚于当前时间"));
    }
    if p.name.trim().is_empty() {
        return Err(ApiError::bad_request("配置名称不能为空"));
    }
    if !mode_ok(&p.mode) {
        return Err(ApiError::bad_request("mode 必须是 auto、server 或 client"));
    }
    crate::services::rathole_manager::validate(&p.config_toml, &p.mode)
        .await
        .map_err(|e| ApiError::bad_request(e.to_string()))
}

#[debug_handler]
pub async fn list(auth: auth::JWT, State(ctx): State<AppContext>) -> ApiResult<Response> {
    authorize(&ctx, &auth, "system:rathole:list").await?;
    let items = rathole_profiles::Entity::find()
        .all(&ctx.db)
        .await?
        .into_iter()
        .map(|item| {
            // Polling status must not distribute credentials or large port pools.
            let mut summary = record(item);
            summary.config_toml.clear();
            summary.pending_config = None;
            summary
        })
        .collect::<Vec<_>>();
    Ok(responses::ok(items))
}
#[debug_handler]
pub async fn get(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Path(id): Path<i32>,
) -> ApiResult<Response> {
    authorize(&ctx, &auth, "system:rathole:manage").await?;
    let item = rathole_profiles::Entity::find_by_id(id)
        .one(&ctx.db)
        .await?
        .ok_or_else(|| ApiError::bad_request("rathole 配置不存在"))?;
    Ok(responses::ok(record(item)))
}
#[debug_handler]
pub async fn validate(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Json(params): Json<ValidateProfile>,
) -> ApiResult<Response> {
    authorize(&ctx, &auth, "system:rathole:manage").await?;
    if !mode_ok(&params.mode) {
        return Err(ApiError::bad_request("mode 必须是 auto、server 或 client"));
    }
    crate::services::rathole_manager::validate(&params.config_toml, &params.mode)
        .await
        .map_err(|e| ApiError::bad_request(e.to_string()))?;
    Ok(responses::ok(serde_json::json!({"valid": true})))
}
#[debug_handler]
pub async fn genkey(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Json(params): Json<GenerateKeyRequest>,
) -> ApiResult<Response> {
    authorize(&ctx, &auth, "system:rathole:manage").await?;
    let curve = match params.curve.as_deref() {
        Some("x448") => Some(rathole::KeypairType::X448),
        _ => Some(rathole::KeypairType::X25519),
    };
    let (private_key, public_key) =
        rathole::generate_keypair(curve).map_err(|e| ApiError::bad_request(e.to_string()))?;
    Ok(responses::ok(serde_json::json!({
        "private_key": private_key,
        "public_key": public_key,
    })))
}
#[debug_handler]
pub async fn create(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Json(params): Json<SaveProfile>,
) -> ApiResult<Response> {
    let actor = authorize(&ctx, &auth, "system:rathole:manage").await?;
    save(&ctx, None, params, actor.id).await
}

#[debug_handler]
pub async fn update(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Path(id): Path<i32>,
    Json(params): Json<SaveProfile>,
) -> ApiResult<Response> {
    let actor = authorize(&ctx, &auth, "system:rathole:manage").await?;
    save(&ctx, Some(id), params, actor.id).await
}

async fn profile(ctx: &AppContext, id: i32) -> ApiResult<rathole_profiles::Model> {
    rathole_profiles::Entity::find_by_id(id)
        .one(&ctx.db)
        .await?
        .ok_or_else(|| ApiError::not_found("rathole 配置不存在"))
}

async fn save(
    ctx: &AppContext,
    id: Option<i32>,
    params: SaveProfile,
    actor: i32,
) -> ApiResult<Response> {
    let _guard = manager::PROFILE_CHANGES.lock().await;
    validate_save(&params).await?;
    let now = Utc::now().fixed_offset();
    let config = rathole_profiles::ProfileConfig {
        name: params.name.trim().to_owned(),
        mode: params.mode,
        config_toml: params.config_toml,
        enabled: params.enabled.unwrap_or(false),
    };
    let current = match id {
        Some(id) => Some(profile(ctx, id).await?),
        None => None,
    };
    if config.enabled && params.activate_at.is_none() {
        manager::check_control_port(&config.config_toml, &config.mode, current.as_ref())
            .await
            .map_err(|err| ApiError::bad_request(err.to_string()))?;
    }
    let mut active = match current {
        Some(item) => item.into_active_model(),
        None => rathole_profiles::ActiveModel {
            name: Set(config.name.clone()),
            mode: Set(config.mode.clone()),
            config_toml: Set(String::new()),
            enabled: Set(false),
            status: Set("stopped".into()),
            created_by: Set(Some(actor)),
            created_at: Set(now),
            ..Default::default()
        },
    };
    active.updated_by = Set(Some(actor));
    active.updated_at = Set(now);
    manager::stage(&mut active, config, params.activate_at);
    let item = if id.is_some() {
        active.update(&ctx.db).await?
    } else {
        active.insert(&ctx.db).await?
    };
    if item.activate_at.is_none() {
        manager::apply(&ctx.db, &item)
            .await
            .map_err(|e| ApiError::bad_request(e.to_string()))?;
    }
    Ok(responses::ok(record(item)))
}

#[debug_handler]
pub async fn cancel_activation(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Path(id): Path<i32>,
) -> ApiResult<Response> {
    let actor = authorize(&ctx, &auth, "system:rathole:manage").await?;
    let _guard = manager::PROFILE_CHANGES.lock().await;
    let item = profile(&ctx, id).await?;
    if item.pending_config.is_none() {
        return Err(ApiError::bad_request("没有待生效的配置"));
    }
    if item.config_toml.is_empty() {
        item.delete(&ctx.db).await?;
    } else {
        let mut active = item.into_active_model();
        active.activate_at = Set(None);
        active.pending_config = Set(None);
        active.updated_by = Set(Some(actor.id));
        active.updated_at = Set(Utc::now().fixed_offset());
        active.update(&ctx.db).await?;
    }
    Ok(responses::empty())
}
#[debug_handler]
pub async fn delete(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Path(id): Path<i32>,
) -> ApiResult<Response> {
    authorize(&ctx, &auth, "system:rathole:manage").await?;
    let _guard = manager::PROFILE_CHANGES.lock().await;
    let item = profile(&ctx, id).await?;
    crate::services::rathole_manager::stop(id)
        .await
        .map_err(|e| ApiError::bad_request(e.to_string()))?;
    item.delete(&ctx.db).await?;
    Ok(responses::empty())
}
#[debug_handler]
pub async fn start(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Path(id): Path<i32>,
) -> ApiResult<Response> {
    authorize(&ctx, &auth, "system:rathole:run").await?;
    let _guard = manager::PROFILE_CHANGES.lock().await;
    let item = profile(&ctx, id).await?;
    if item.config_toml.is_empty() {
        return Err(ApiError::bad_request("配置尚未生效"));
    }
    manager::check_control_port(&item.config_toml, &item.mode, Some(&item))
        .await
        .map_err(|err| ApiError::bad_request(err.to_string()))?;
    manager::start(id, &item.mode, &item.config_toml)
        .await
        .map_err(|e| ApiError::bad_request(e.to_string()))?;
    Ok(responses::ok(serde_json::json!({"running": true})))
}
#[debug_handler]
pub async fn stop(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Path(id): Path<i32>,
) -> ApiResult<Response> {
    authorize(&ctx, &auth, "system:rathole:run").await?;
    let _guard = manager::PROFILE_CHANGES.lock().await;
    manager::stop(id)
        .await
        .map_err(|e| ApiError::bad_request(e.to_string()))?;
    Ok(responses::ok(serde_json::json!({"running": false})))
}
