#![allow(clippy::missing_errors_doc)]
use crate::journal::config::{BlogConfig, Mode};
use crate::{
    controllers::admin::{authorize, require_reauth, SessionExt},
    errors::{ApiError, ApiResult},
    models::rbac,
    responses,
    services::{
        listener,
        project_config::{self, Document, Fields},
        restart,
    },
};
use loco_rs::{config::Config, environment::Environment, prelude::*};
use serde::Deserialize;

#[derive(Deserialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Save,
    Restore,
    Restart,
    SaveAndRestart,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Change {
    revision: String,
    action: Action,
    #[serde(default)]
    changes: Fields,
}

async fn administrator(ctx: &AppContext, auth: &auth::JWT, session: &SessionExt) -> ApiResult<i32> {
    let user = authorize(ctx, auth, "system:setting:update").await?;
    if session.is_none() || !rbac::is_super_admin(&ctx.db, user.id).await? {
        return Err(ApiError::forbidden("仅限已登录的超级管理员管理项目配置"));
    }
    Ok(user.id)
}

#[debug_handler]
pub async fn status(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    session: SessionExt,
) -> ApiResult<Response> {
    administrator(&ctx, &auth, &session).await?;
    let _lock = project_config::WRITES.lock().await;
    let file = Document::read(&project_config::folder(), &ctx.environment)?;
    Ok(responses::ok(file.snapshot(&ctx.config)?))
}

async fn check_listeners(ctx: &AppContext, next: &Config) -> ApiResult<()> {
    let current = &ctx.config;
    let blog = |config: &Config| {
        BlogConfig::from_settings(config.settings.as_ref())
            .map_err(|_| ApiError::bad_request("博客配置无效"))
    };
    let live_blog = blog(current)?;
    let new_blog = blog(next)?;
    // The default listener only follows the file until the first site edit.
    // Reserve all assigned ports, including disabled sites, just like the sites API.
    let mut inherited = true;
    if let Ok(pool) = crate::journal::sites::pool(ctx) {
        let configs = crate::journal::sites::load(pool, &new_blog).await?;
        inherited = configs.iter().any(|s| s.inherited);
        let mut assigned = std::collections::HashSet::new();
        for site in configs {
            let port = site.address.port();
            if !assigned.insert(port) || i32::from(port) == next.server.port {
                return Err(ApiError::bad_request(format!(
                    "端口 {port} 已分配给后台或其他博客站点"
                )));
            }
        }
    }
    let mut occupied = vec![current.server.port];
    if inherited && live_blog.enabled && live_blog.mode == Mode::Integrated {
        occupied.push(i32::from(live_blog.port));
    }
    // A listener already owned by this process is released on restart.
    // Probe any new interface separately, even if its port is unchanged.
    let probe_port = |port: i32| if occupied.contains(&port) { 0 } else { port };
    if current.server.binding != next.server.binding || current.server.port != next.server.port {
        listener::bind(&format!(
            "{}:{}",
            next.server.binding,
            probe_port(next.server.port)
        ))
        .await
        .map_err(|_| ApiError::bad_request("后台监听地址不可用或端口已被占用"))?;
    }
    if inherited
        && new_blog.enabled
        && new_blog.mode == Mode::Integrated
        && (!live_blog.enabled
            || live_blog.mode != Mode::Integrated
            || new_blog.address() != live_blog.address())
    {
        let mut address = new_blog.address();
        if occupied.contains(&i32::from(address.port())) {
            address.set_port(0);
        }
        listener::bind(&address.to_string())
            .await
            .map_err(|_| ApiError::bad_request("博客监听地址不可用或端口已被占用"))?;
    }
    Ok(())
}

#[debug_handler]
pub async fn change(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    session: SessionExt,
    Json(change): Json<Change>,
) -> ApiResult<Response> {
    let actor = administrator(&ctx, &auth, &session).await?;
    require_reauth(&ctx, &session).await?;
    let _lock = project_config::WRITES.lock().await;
    if restart::pending() || matches!(ctx.environment, Environment::Test) {
        return Err(ApiError::bad_request(
            "服务正在重启或处于测试环境，无法修改配置",
        ));
    }
    let restart_after = matches!(change.action, Action::Restart | Action::SaveAndRestart);
    if matches!(change.action, Action::Restart | Action::Restore) && !change.changes.is_empty() {
        return Err(ApiError::bad_request("还原或重启不能附带字段变更"));
    }
    let current = Document::read(&project_config::folder(), &ctx.environment)?;
    current.check(&change.revision)?;
    let next = current.prepare(
        &ctx.environment,
        &change.changes,
        change.action == Action::Restore,
    )?;
    let _sites = crate::journal::sites::lock(&ctx).await?;
    check_listeners(&ctx, &next.config).await?;
    current.commit(&next, &ctx.environment)?;
    tracing::info!(actor,action=?change.action,fields=?change.changes.keys(),"project configuration operation");
    let snapshot = next.snapshot(&ctx.config)?;
    if restart_after {
        restart::schedule();
    }
    Ok(responses::ok(snapshot))
}
