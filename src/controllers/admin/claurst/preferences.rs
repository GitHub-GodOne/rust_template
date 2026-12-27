//! Per-account workspace choice and super-admin managed server configuration.
use super::{
    auth, operator, private, require_reauth, ApiError, ApiResult, AppContext, Response, SessionExt,
};
use crate::models::{_entities::claurst_preferences as store, db_connections, rbac};
use axum::{extract::State, Json};
use sea_orm::{sea_query::OnConflict, EntityTrait, Set};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::json;
use std::path::Path;
use uuid::Uuid;

const GLOBAL: &str = "settings";

#[derive(Clone, Deserialize, Serialize, utoipa::ToSchema)]
pub struct Directory {
    pub name: String,
    pub path: String,
}

#[derive(Default, Deserialize, Serialize, utoipa::ToSchema)]
pub struct Workbench {
    pub provider: String,
    pub api_base: String,
    #[serde(default)]
    pub model: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub api_key: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub clear_key: bool,
}

#[derive(Default, Clone, Copy, Deserialize, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Permission {
    Default,
    Plan,
    AcceptEdits,
    #[default]
    BypassPermissions,
}

#[derive(Default, Clone, Copy, Deserialize, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Effort {
    Low,
    Medium,
    #[default]
    High,
    Xhigh,
    Max,
    Ultracode,
}

#[derive(Default, Clone, Copy, Deserialize, Serialize, utoipa::ToSchema)]
#[serde(default)]
pub struct RunDefaults {
    pub permission: Permission,
    pub effort: Effort,
}

#[derive(Default, Deserialize, Serialize, utoipa::ToSchema)]
pub struct Settings {
    #[serde(default)]
    pub defaults: Option<RunDefaults>,
    #[serde(default)]
    pub network: Option<super::network::Network>,
    #[serde(default)]
    pub workbench: Option<Workbench>,
    #[serde(default)]
    pub quota: Option<super::quota::Policy>,
    pub directories: Vec<Directory>,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub provider: String,
    #[serde(default)]
    pub api_base: String,
    #[serde(default)]
    pub model: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub api_key: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub clear_key: bool,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct Choice {
    cwd: String,
}

async fn read<T: DeserializeOwned + Default>(
    db: &impl sea_orm::ConnectionTrait,
    id: &str,
) -> ApiResult<T> {
    let Some(row) = store::Entity::find_by_id(id.to_owned()).one(db).await? else {
        return Ok(T::default());
    };
    serde_json::from_str(&row.value).map_err(|_| ApiError::internal("Claurst 设置读取失败"))
}

async fn write(ctx: &AppContext, id: String, value: impl Serialize) -> ApiResult<()> {
    let value =
        serde_json::to_string(&value).map_err(|_| ApiError::internal("Claurst 设置保存失败"))?;
    store::Entity::insert(store::ActiveModel {
        id: Set(id),
        value: Set(value),
    })
    .on_conflict(
        OnConflict::column(store::Column::Id)
            .update_column(store::Column::Value)
            .to_owned(),
    )
    .exec_without_returning(&ctx.db)
    .await?;
    Ok(())
}

pub(super) async fn settings(ctx: &AppContext) -> ApiResult<Settings> {
    load(&ctx.db).await
}

pub(super) async fn load(db: &impl sea_orm::ConnectionTrait) -> ApiResult<Settings> {
    read(db, GLOBAL).await
}

async fn public(ctx: &AppContext, mut config: Settings) -> ApiResult<Response> {
    let usage = super::quota::counts(ctx).await?;
    let has_workbench_key = config
        .workbench
        .as_mut()
        .is_some_and(|w| !std::mem::take(&mut w.api_key).is_empty());
    config.defaults.get_or_insert_with(Default::default);
    let network = config.network.get_or_insert_with(Default::default);
    let has_search_key = !std::mem::take(&mut network.api_key).is_empty();
    let has_key = !config.api_key.is_empty();
    config.api_key.clear();
    Ok(private(
        json!({"settings":config,"has_key":has_key,"has_workbench_key":has_workbench_key,"has_search_key":has_search_key,"usage":usage}),
    ))
}

// Separate namespace from database credentials even if an encrypted value
// were accidentally copied between the two tables.
fn secret(ctx: &AppContext) -> ApiResult<String> {
    Ok(format!(
        "claurst:group:v1:{}",
        ctx.config.get_jwt_config()?.secret
    ))
}

pub(super) fn key(ctx: &AppContext, settings: &Settings) -> ApiResult<String> {
    if settings.api_key.is_empty() {
        return Ok(String::new());
    }
    db_connections::decrypt_password(&secret(ctx)?, 0, 0, &settings.api_key)
        .map_err(|_| ApiError::bad_request("机器人密钥已失效，请重新设置"))
}

fn work_secret(ctx: &AppContext) -> ApiResult<String> {
    Ok(format!(
        "claurst:workbench:v1:{}",
        ctx.config.get_jwt_config()?.secret
    ))
}

pub(super) fn work_key(ctx: &AppContext, work: &Workbench) -> ApiResult<String> {
    db_connections::decrypt_password(&work_secret(ctx)?, 0, 0, &work.api_key)
        .map_err(|_| ApiError::bad_request("工作台密钥已失效，请重新设置"))
}

fn configure_workbench(
    ctx: &AppContext,
    work: &mut Workbench,
    old: Option<&Workbench>,
) -> ApiResult<()> {
    work.api_base = work.api_base.trim().trim_end_matches('/').to_owned();
    work.model = work.model.trim().to_owned();
    let key = work.api_key.trim();
    if work.api_base.is_empty()
        && key.is_empty()
        && (work.clear_key || old.is_none_or(|o| o.api_key.is_empty()))
    {
        *work = Workbench::default();
        return Ok(());
    }
    super::discovery::endpoint(&work.api_base)?;
    if !matches!(work.provider.as_str(), "anthropic" | "openai" | "google")
        || work.model.len() > 256
        || work.model.starts_with('-')
        || work.model.contains(char::is_control)
        || key.len() > 8192
        || key.contains(char::is_control)
    {
        return Err(ApiError::bad_request("请检查工作台模型服务配置"));
    }
    if work.clear_key {
        *work = Workbench::default();
        return Ok(());
    }
    work.api_key = if !key.is_empty() {
        db_connections::encrypt_password(&work_secret(ctx)?, 0, 0, key)?
    } else if let Some(last) = old.filter(|w| {
        !w.api_key.is_empty() && w.api_base == work.api_base && w.provider == work.provider
    }) {
        last.api_key.clone()
    } else {
        return Err(ApiError::bad_request("请为工作台模型服务输入 API Key"));
    };
    Ok(())
}

fn normalize(dirs: &mut [Directory]) -> ApiResult<()> {
    if dirs.len() > 100 {
        return Err(ApiError::bad_request("工作目录最多 100 个"));
    }
    let mut paths = std::collections::HashSet::new();
    for dir in dirs {
        dir.name = dir.name.trim().to_owned();
        dir.path = dir.path.trim().to_owned();
        let path = Path::new(&dir.path);
        if dir.name.is_empty()
            || dir.name.chars().count() > 80
            || !path.is_absolute()
            || !path.is_dir()
        {
            return Err(ApiError::bad_request(
                "请输入目录名称和服务器上已存在的绝对路径",
            ));
        }
        let canonical = path
            .canonicalize()
            .map_err(|_| ApiError::bad_request("无法读取工作目录"))?;
        if !paths.insert(canonical) {
            return Err(ApiError::bad_request("不能重复添加同一工作目录"));
        }
    }
    Ok(())
}

pub(super) async fn workspace(ctx: &AppContext, pid: Uuid) -> ApiResult<(Vec<Directory>, String)> {
    let mut dirs = settings(ctx).await?.directories;
    if dirs.is_empty() {
        dirs.push(Directory {
            name: "项目目录".into(),
            path: std::env::current_dir()
                .map_err(|_| super::engine::failure())?
                .to_string_lossy()
                .into_owned(),
        });
    }
    let saved: String = read(&ctx.db, &pid.to_string()).await?;
    let cwd = dirs
        .iter()
        .find(|d| d.path == saved)
        .unwrap_or(&dirs[0])
        .path
        .clone();
    Ok((dirs, cwd))
}

/// 切换当前账号的工作目录。仅允许选择管理员配置的路径。
#[utoipa::path(put,path="/api/admin/claurst/workspace",tag="claurst",security(("bearer_auth"=[])),
request_body=Choice,responses((status=200,description="已保存用户工作目录")))]
pub async fn select(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    session: SessionExt,
    Json(body): Json<Choice>,
) -> ApiResult<Response> {
    let login = operator(&ctx, &auth, &session).await?;
    let (dirs, _) = workspace(&ctx, login.pid).await?;
    if !dirs.iter().any(|d| d.path == body.cwd) || !Path::new(&body.cwd).is_dir() {
        return Err(ApiError::bad_request("工作目录不可用，请重新选择"));
    }
    write(&ctx, login.pid.to_string(), &body.cwd).await?;
    Ok(private(json!({"cwd":body.cwd})))
}

/// 获取服务器工作目录和群机器人设置，密钥仅返回是否已配置。
#[utoipa::path(get,path="/api/admin/claurst/settings",tag="claurst",security(("bearer_auth"=[])),responses((status=200,description="Claurst 设置")))]
pub async fn get(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    session: SessionExt,
) -> ApiResult<Response> {
    operator(&ctx, &auth, &session).await?;
    public(&ctx, settings(&ctx).await?).await
}

/// 设置可选目录与群机器人。修改密钥所属地址或提供商时必须重新录入或清除密钥。
#[utoipa::path(put,path="/api/admin/claurst/settings",tag="claurst",security(("bearer_auth"=[])),request_body=Settings,responses((status=200,description="已保存")))]
pub async fn save(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    session: SessionExt,
    Json(mut data): Json<Settings>,
) -> ApiResult<Response> {
    let login = operator(&ctx, &auth, &session).await?;
    rbac::assert_permission(&ctx.db, login.user_id, "system:setting:update").await?;
    require_reauth(&ctx, &session).await?;
    normalize(&mut data.directories)?;
    let old = settings(&ctx).await?;
    data.defaults = data.defaults.or(old.defaults);
    if let Some(policy) = &mut data.network {
        policy.configure(&ctx, old.network.as_ref())?;
    } else {
        data.network = old.network;
    }
    if let Some(policy) = &data.quota {
        policy.validate()?;
    } else {
        data.quota = old.quota;
    }
    if let Some(work) = &mut data.workbench {
        configure_workbench(&ctx, work, old.workbench.as_ref())?;
        if work.api_base.is_empty() {
            data.workbench = None;
        }
    } else {
        data.workbench = old.workbench;
    }
    data.api_base = data.api_base.trim().trim_end_matches('/').to_owned();
    data.model = data.model.trim().to_owned();
    data.provider = data.provider.trim().to_owned();
    if !data.api_base.is_empty() {
        super::discovery::endpoint(&data.api_base)?;
    }
    if !data.provider.is_empty() && !matches!(data.provider.as_str(), "openai" | "anthropic") {
        return Err(ApiError::bad_request(
            "群机器人仅支持 Anthropic 或 OpenAI 兼容提供商",
        ));
    }
    if data.enabled
        && (data.api_base.is_empty() || data.model.is_empty() || data.provider.is_empty())
    {
        return Err(ApiError::bad_request("请选择机器人提供商、接口地址和模型"));
    }
    if [data.model.as_str(), data.provider.as_str()]
        .iter()
        .any(|s| s.len() > 256 || s.starts_with('-') || s.contains(char::is_control))
    {
        return Err(ApiError::bad_request("无效的模型或提供商"));
    }
    let key = data.api_key.trim();
    if key.len() > 8192 || key.contains(char::is_control) {
        return Err(ApiError::bad_request("无效的 API Key"));
    }
    data.api_key = if data.clear_key {
        String::new()
    } else if !key.is_empty() {
        db_connections::encrypt_password(&secret(&ctx)?, 0, 0, key)?
    } else {
        if !old.api_key.is_empty()
            && (old.api_base != data.api_base || old.provider != data.provider)
        {
            return Err(ApiError::bad_request(
                "更换服务地址或提供商时请重新输入或清除 API Key",
            ));
        }
        old.api_key
    };
    data.clear_key = false;
    write(&ctx, GLOBAL.to_owned(), &data).await?;
    public(&ctx, data).await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_unique_existing_absolute_paths() {
        let home = tempfile::tempdir().unwrap();
        let item = Directory {
            name: " Demo ".into(),
            path: home.path().to_string_lossy().into_owned(),
        };
        assert!(normalize(&mut [item.clone()]).is_ok());
        assert!(normalize(&mut [item.clone(), item]).is_err());
        assert!(normalize(&mut [Directory {
            name: "demo".into(),
            path: ".".into()
        }])
        .is_err());
    }
}

#[cfg(test)]
mod run_defaults_tests {
    use super::*;

    #[test]
    fn old_settings_gain_workbench_defaults_only() {
        let settings: Settings = serde_json::from_str(r#"{"directories":[]}"#).unwrap();
        assert_eq!(
            json!(settings.defaults.unwrap_or_default()),
            json!({"permission":"bypass-permissions","effort":"high"})
        );
        assert!(!settings.enabled);
        assert!(serde_json::from_str::<RunDefaults>(r#"{"effort":"unknown"}"#).is_err());
    }
}
