//! Self-service per-user UI preferences (no admin permission needed: every
//! signed-in user reads and writes only their own rows).

#![allow(clippy::missing_errors_doc)]

use loco_rs::prelude::*;
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};
use serde::{Deserialize, Serialize};

use crate::{
    errors::{ApiError, ApiResult},
    models::{_entities::user_preferences, ui_preferences, users},
    responses::{self, ApiResponse, EmptyData},
};

/// Keys clients may store; extend when a new preference is introduced.
use crate::views::home_transactions::{self, HomeTransactions};
const BACKUP_SOURCE: &str = "backup_source";
const ALLOWED_KEYS: &[&str] = &[
    ui_preferences::LANGUAGE_KEY,
    "dock",
    super::bookmarks::KEY,
    "keyboard_shortcuts",
    "mobile_header",
    "desktop_header",
    "mobile_fullscreen",
    "claurst_model",
    "claurst_options",
    "ssh_commands",
    "vnc_commands",
    "rdp_commands",
    home_transactions::KEY,
    BACKUP_SOURCE,
];
const MAX_VALUE_BYTES: usize = 16 * 1024;

#[derive(Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct PreferenceRecord {
    pub key: String,
    /// `null` when the user has not saved this preference yet.
    #[schema(value_type = Object)]
    pub value: Option<serde_json::Value>,
    pub updated_at: Option<String>,
}

#[derive(Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct SavePreferenceParams {
    #[schema(value_type = Object)]
    pub value: serde_json::Value,
}

fn is_table_layout(key: &str) -> bool {
    key.strip_prefix("table_widths_")
        .is_some_and(|id| id.len() == 16 && id.bytes().all(|c| c.is_ascii_hexdigit()))
}

fn ensure_key(key: &str) -> ApiResult<()> {
    if ALLOWED_KEYS.contains(&key) || is_table_layout(key) {
        Ok(())
    } else {
        Err(ApiError::bad_request("unsupported preference key"))
    }
}

async fn current_user(ctx: &AppContext, auth: &auth::JWT) -> ApiResult<users::Model> {
    Ok(users::Model::find_by_pid(&ctx.db, &auth.claims.pid).await?)
}

fn record(key: &str, model: Option<user_preferences::Model>) -> PreferenceRecord {
    PreferenceRecord {
        key: key.to_string(),
        value: model
            .as_ref()
            .and_then(|model| serde_json::from_str(&model.value).ok()),
        updated_at: model.map(|model| model.updated_at.to_rfc3339()),
    }
}

#[utoipa::path(
    get,
    path = "/api/user/preferences/{key}",
    tag = "user-preferences",
    security(("bearer_auth" = [])),
    params(("key" = String, Path)),
    responses((status = 200, body = ApiResponse<PreferenceRecord>))
)]
#[debug_handler]
pub async fn get(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Path(key): Path<String>,
) -> ApiResult<Response> {
    ensure_key(&key)?;
    let user = current_user(&ctx, &auth).await?;
    let model = ui_preferences::find(&ctx.db, user.id, &key).await?;
    Ok(responses::ok(record(&key, model)))
}

#[utoipa::path(
    put,
    path = "/api/user/preferences/{key}",
    tag = "user-preferences",
    security(("bearer_auth" = [])),
    params(("key" = String, Path)),
    request_body = SavePreferenceParams,
    responses((status = 200, body = ApiResponse<PreferenceRecord>))
)]
#[debug_handler]
pub async fn save(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Path(key): Path<String>,
    Json(params): Json<SavePreferenceParams>,
) -> ApiResult<Response> {
    ensure_key(&key)?;
    if !params.value.is_object() {
        return Err(ApiError::bad_request(
            "preference value must be a JSON object",
        ));
    }
    let value = serde_json::to_string(&params.value)
        .map_err(|_| ApiError::bad_request("invalid preference value"))?;
    let max_bytes = if key == super::bookmarks::KEY {
        super::bookmarks::validate(&params.value)?;
        1024 * 1024
    } else {
        MAX_VALUE_BYTES
    };
    if value.len() > max_bytes {
        return Err(ApiError::bad_request("preference value is too large"));
    }
    if is_table_layout(&key)
        && !params.value.as_object().is_some_and(|widths| {
            widths.len() <= 256
                && widths.iter().all(|(name, value)| {
                    !name.is_empty()
                        && name.len() <= 512
                        && !matches!(name.as_str(), "__proto__" | "constructor" | "prototype")
                        && value.as_u64().is_some_and(|n| (48..=2400).contains(&n))
                })
        })
    {
        return Err(ApiError::bad_request("invalid table column widths"));
    }
    if key == "mobile_fullscreen"
        && !params.value.as_object().is_some_and(|options| {
            options.iter().all(|(path, value)| {
                path.starts_with("/admin/") && path.len() <= 200 && value.is_boolean()
            })
        })
    {
        return Err(ApiError::bad_request("invalid fullscreen preferences"));
    }
    if key == "claurst_model"
        && !params.value.as_object().is_some_and(|options| {
            options.iter().all(|(k, v)| {
                matches!(k.as_str(), "model" | "provider" | "connection")
                    && v.as_str()
                        .is_some_and(|s| s.len() <= 2048 && !s.chars().any(char::is_control))
            })
        })
    {
        return Err(ApiError::bad_request("invalid model preference"));
    }
    if key == "claurst_options"
        && !params.value.as_object().is_some_and(|options| {
            options.iter().all(|(k, v)| {
                matches!(
                    k.as_str(),
                    "max-turns"
                        | "max-tokens"
                        | "thinking"
                        | "max-budget-usd"
                        | "fallback-model"
                        | "agent"
                        | "system-prompt"
                        | "append-system-prompt"
                        | "system-prompt-file"
                        | "prefill"
                        | "json-schema"
                        | "mcp-config"
                        | "add-dir"
                        | "allowed-tools"
                        | "disallowed-tools"
                        | "betas"
                        | "workload"
                        | "verbose"
                        | "no-claude-md"
                        | "no-auto-compact"
                        | "auto-commits"
                        | "trust-project-mcp"
                        | "disable-slash-commands"
                        | "bare"
                ) && (v.is_number()
                    || v.is_boolean()
                    || v.as_str().is_some_and(|s| !s.contains('\0')))
            })
        })
    {
        return Err(ApiError::bad_request("invalid Claurst preferences"));
    }
    if matches!(key.as_str(), "mobile_header" | "desktop_header")
        && !params.value.as_object().is_some_and(|options| {
            options.iter().all(|(key, value)| {
                matches!(
                    key.as_str(),
                    "search" | "history" | "notifications" | "theme" | "language"
                ) && value.is_boolean()
            })
        })
    {
        return Err(ApiError::bad_request("invalid mobile header settings"));
    }
    if key == "keyboard_shortcuts" {
        let valid = params.value["enabled"].is_boolean()
            && params.value["bindings"]
                .as_object()
                .is_some_and(|bindings| {
                    bindings.values().all(|chord| {
                        chord.is_null()
                            || chord
                                .as_str()
                                .is_some_and(|s| !s.is_empty() && s.len() <= 40)
                    })
                });
        if !valid {
            return Err(ApiError::bad_request("invalid keyboard shortcut settings"));
        }
    }
    if key == ui_preferences::LANGUAGE_KEY {
        serde_json::from_value::<ui_preferences::LanguagePreference>(params.value.clone())
            .map_err(|_| ApiError::bad_request("unsupported language preference"))?;
    }
    if key == home_transactions::KEY
        && !serde_json::from_value::<HomeTransactions>(params.value.clone())
            .is_ok_and(|pref| pref.valid())
    {
        return Err(ApiError::bad_request(
            "常用交易需要不重复的菜单编码列表 menus",
        ));
    }
    let user = current_user(&ctx, &auth).await?;
    if key == BACKUP_SOURCE {
        use crate::models::_entities::db_connections;
        let id = params
            .value
            .get("connection_id")
            .and_then(serde_json::Value::as_i64)
            .and_then(|id| i32::try_from(id).ok())
            .ok_or_else(|| ApiError::bad_request("请选择已保存的 PostgreSQL 连接"))?;
        let connection = db_connections::Entity::find_by_id(id)
            .filter(db_connections::Column::UserId.eq(user.id))
            .filter(db_connections::Column::DbType.eq("postgres"))
            .one(&ctx.db)
            .await?;
        if !connection.is_some_and(|row| {
            row.database_name
                .is_some_and(|name| !name.trim().is_empty())
        }) {
            return Err(ApiError::bad_request(
                "请选择有明确数据库名称的 PostgreSQL 连接",
            ));
        }
    }
    let saved = ui_preferences::save(&ctx.db, user.id, &key, value).await?;
    Ok(responses::ok(record(&key, Some(saved))))
}

#[utoipa::path(
    delete,
    path = "/api/user/preferences/{key}",
    tag = "user-preferences",
    security(("bearer_auth" = [])),
    params(("key" = String, Path)),
    responses((status = 200, body = ApiResponse<EmptyData>))
)]
#[debug_handler]
pub async fn reset(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Path(key): Path<String>,
) -> ApiResult<Response> {
    ensure_key(&key)?;
    let user = current_user(&ctx, &auth).await?;
    user_preferences::Entity::delete_many()
        .filter(user_preferences::Column::UserId.eq(user.id))
        .filter(user_preferences::Column::PrefKey.eq(key))
        .exec(&ctx.db)
        .await?;
    Ok(responses::empty())
}

#[must_use]
pub fn routes() -> Routes {
    Routes::new()
        .prefix("/api/user/preferences")
        .add("/{key}", axum::routing::get(get).put(save).delete(reset))
}

#[cfg(test)]
mod tests {
    use super::is_table_layout;

    #[test]
    fn table_preferences_have_a_bounded_key_namespace() {
        assert!(is_table_layout("table_widths_aabbccddeeff0000"));
        for key in [
            "table_widths_",
            "table_widths_123",
            "table_widths_aabbccddeeff0000a",
            "table_widths_123456789abcdef/",
        ] {
            assert!(!is_table_layout(key));
        }
    }
}
