//! Viewer tickets belong to one authenticated login. Instances belong to an account.
#![allow(clippy::missing_errors_doc)]
pub(crate) mod instances;
pub(crate) mod network;
pub(crate) use instances::shutdown;
pub use instances::{
    close_instance, remove_instance, save_settings, workspace, BrowserInstance, BrowserSettings,
    BrowserWorkspace, TicketOptions,
};
pub(super) use instances::{close_remote_session, close_user_sessions, remote_sessions};
pub use network::diagnostics;

use super::{authorize, remote_sessions::RemoteSessionRecord, require_remote_reauth, SessionExt};
use crate::{
    errors::{ApiError, ApiResult},
    models::{admin_logs, rbac, user_sessions},
    responses::{self, ApiResponse},
    services::remote_browser as browser,
};
use axum::{
    extract::ws::{Message, WebSocket, WebSocketUpgrade},
    http::{header, HeaderMap},
    response::IntoResponse,
};
use chrono::{DateTime, Utc};
use loco_rs::prelude::*;
use serde::Serialize;
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex},
    time::Duration,
};
use tokio::sync::watch;
use uuid::Uuid;

const VIEW: &str = "system:remote_browser:list";
const CONNECT: &str = "system:remote_browser:connect";
const PROTOCOL: &str = "remote-browser-v1";
const MAX_SESSIONS: usize = 4;

#[derive(Serialize, utoipa::ToSchema)]
pub struct BrowserStatus {
    /// 部署服务器的操作系统。
    pub platform: String,
    pub browser: Option<String>,
    pub available: bool,
    /// missing 表示缺少浏览器，invalid_path 表示显式路径无效，installing 表示正在安装。
    pub reason: Option<String>,
    pub architecture: String,
    /// 仅超级管理员可见可自动安装的浏览器名称。
    pub install_package: Option<String>,
    pub installing: bool,
    pub install_error: Option<String>,
    /// Linux 图形模式依赖是否齐全。其他系统使用本机图形环境。
    pub display_ready: bool,
    pub can_install_display: bool,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct BrowserTicket {
    /// 一次性连接票据，有效期 45 秒。
    pub ticket: String,
    pub expires_at: String,
}

struct Login {
    user_id: i32,
    pid: Uuid,
    instance_id: Option<Uuid>,
    sid: String,
    expires: DateTime<Utc>,
}
static TICKETS: LazyLock<Mutex<HashMap<String, Login>>> = LazyLock::new(Mutex::default);
fn busy() -> ApiError {
    ApiError::internal("远程浏览器状态不可用")
}

/// 查看服务器的浏览器环境，不启动进程，不返回二进制文件路径。
#[utoipa::path(get,path="/api/admin/remote-browser/status",tag="admin-remote-browser",security(("bearer_auth"=[])),
responses((status=200,body=ApiResponse<BrowserStatus>),(status=403,description="没有远程浏览器查看权限")))]
pub async fn status(auth: auth::JWT, State(ctx): State<AppContext>) -> ApiResult<Response> {
    let actor = authorize(&ctx, &auth, VIEW).await?;
    let admin = rbac::is_super_admin(&ctx.db, actor.id).await?;
    Ok(responses::ok(browser_status(admin)))
}

fn browser_status(admin: bool) -> BrowserStatus {
    let job = browser::install::state();
    let browser = browser::executable()
        .as_deref()
        .map(browser::label)
        .map(str::to_owned);
    let reason = if job.running {
        Some("installing".into())
    } else if browser.is_none() {
        Some(
            if browser::configured().is_some() {
                "invalid_path"
            } else {
                "missing"
            }
            .into(),
        )
    } else {
        None
    };
    let install_package = if admin && browser.is_none() {
        browser::install::detect().map(|plan| plan.name().to_owned())
    } else {
        None
    };
    BrowserStatus {
        platform: std::env::consts::OS.into(),
        architecture: std::env::consts::ARCH.into(),
        installing: job.running,
        install_package,
        display_ready: browser::install::display_ready(),
        can_install_display: admin && browser::install::can_install_display(),
        install_error: if admin { job.failure } else { None },
        available: reason.is_none(),
        browser,
        reason,
    }
}

/// 超级管理员通过网页登录触发安装。由服务端选择固定软件包，无需传参。通过 status 查询进度，重复请求复用现有任务。
#[utoipa::path(post,path="/api/admin/remote-browser/install",tag="admin-remote-browser",security(("bearer_auth"=[])),
responses((status=200,body=ApiResponse<BrowserStatus>),(status=400,description="系统不支持自动安装或已指定浏览器路径"),(status=403,description="仅限已登录并通过二次验证的超级管理员")))]
pub async fn install(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    session: SessionExt,
) -> ApiResult<Response> {
    let actor = authorize(&ctx, &auth, CONNECT).await?;
    let user = actor.id;
    if !rbac::is_super_admin(&ctx.db, user).await?
        || !session.as_ref().is_some_and(|s| s.user_id == user)
    {
        return Err(ApiError::forbidden(
            "仅允许通过网页登录的超级管理员安装浏览器",
        ));
    }
    super::require_reauth(&ctx, &session).await?;
    if browser::install::state().running {
        return Ok(responses::ok(browser_status(true)));
    }
    let graphical = !instances::settings(&ctx, user).await?.cdp;
    if browser::executable().is_some() && (!graphical || browser::install::display_ready()) {
        return Ok(responses::ok(browser_status(true)));
    }
    let plan = browser::install::for_mode(graphical).ok_or_else(|| {
        ApiError::bad_request(
            "当前环境不支持自动安装，请检查软件包管理器、运行权限和 REMOTE_BROWSER_BIN",
        )
    })?;
    if browser::install::begin() {
        let name = if graphical && !browser::install::display_ready() {
            "图形浏览器环境"
        } else {
            plan.name()
        };
        tokio::spawn(async move {
            audit(&ctx, user, "install_start", &format!("开始安装 {name}")).await;
            let failure = match tokio::task::spawn_blocking(move || plan.run_for(graphical)).await {
                Ok(Ok(())) => None,
                Ok(Err(err)) => Some(err.to_string()),
                Err(_) => Some("安装任务异常退出，请稍后重试".to_owned()),
            };
            browser::install::finish(failure.clone());
            if let Some(err) = failure {
                tracing::warn!(user_id=user, browser=name, reason=%err, "remote browser installation failed");
                audit(
                    &ctx,
                    user,
                    "install_failed",
                    &format!("{name} 安装失败，{err}"),
                )
                .await;
            } else {
                audit(&ctx, user, "install_success", &format!("{name} 安装完成")).await;
            }
        });
    }
    Ok(responses::ok(browser_status(true)))
}

/// 新建或恢复本人浏览器，需要网页登录、查看及使用权限，并遵守远程二次验证设置。
#[utoipa::path(post,path="/api/admin/remote-browser/tickets",tag="admin-remote-browser",params(TicketOptions),security(("bearer_auth"=[])),
responses((status=200,body=ApiResponse<BrowserTicket>),(status=400,description="未安装浏览器或运行账号不支持沙箱"),(status=403,description="无权限、未登录或需要再次确认密码")))]
pub async fn ticket(
    Query(options): Query<TicketOptions>,
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    session: SessionExt,
) -> ApiResult<Response> {
    let user = authorize(&ctx, &auth, CONNECT).await?;
    rbac::assert_permission(&ctx.db, user.id, VIEW).await?;
    require_remote_reauth(&ctx, &session).await?;
    let session = session
        .filter(|s| s.user_id == user.id)
        .ok_or_else(|| ApiError::forbidden("请使用网页登录远程浏览器"))?;
    if browser::install::state().running {
        return Err(ApiError::bad_request("浏览器正在安装，请稍后重试"));
    }
    if browser::executable().is_none() {
        return Err(ApiError::bad_request(
            "服务器未安装可用浏览器，请安装 Chromium、Chrome 或 Edge，或设置 REMOTE_BROWSER_BIN",
        ));
    }
    let config = instances::preflight(&ctx, user.id, user.pid, options.instance_id).await?;
    if !config.cdp && !browser::install::display_ready() {
        return Err(ApiError::bad_request(
            "图形模式需要 Xvfb、x11vnc 和 xdotool，请由超级管理员安装或切换到 CDP 模式",
        ));
    }
    browser::prepare_account().await.map_err(|err| {
        tracing::warn!(user_id=user.id, reason=%err, "remote browser account unavailable");
        ApiError::bad_request(format!("无法准备浏览器专用账号，{err}"))
    })?;
    let mut tickets = TICKETS.lock().map_err(|_| busy())?;
    tickets.retain(|_, t| t.expires > Utc::now() && t.sid != session.sid);
    if tickets.len() >= 256 {
        return Err(ApiError::bad_request("待连接请求过多，请稍后重试"));
    }
    let ticket = Uuid::new_v4().simple().to_string();
    let expires = Utc::now() + chrono::Duration::seconds(45);
    tickets.insert(
        ticket.clone(),
        Login {
            user_id: user.id,
            sid: session.sid.clone(),
            pid: user.pid,
            instance_id: options.instance_id,
            expires,
        },
    );
    Ok(responses::ok(BrowserTicket {
        ticket,
        expires_at: expires.to_rfc3339(),
    }))
}

async fn validate(ctx: &AppContext, login: &Login) -> ApiResult<()> {
    let current = user_sessions::validate(&ctx.db, &login.sid, &login.pid.to_string()).await?;
    if !current.is_some_and(|s| s.user_id == login.user_id) {
        return Err(ApiError::unauthorized("登录已过期"));
    }
    rbac::assert_permission(&ctx.db, login.user_id, VIEW).await?;
    rbac::assert_permission(&ctx.db, login.user_id, CONNECT).await?;
    Ok(())
}

/// 通过 WebSocket 操作远程浏览器。Sec-WebSocket-Protocol 传 remote-browser-v1 和 ticket.加票据值。
/// CDP 模式收到 ready 后支持 JSON 导航、视口、键鼠与标签操作。Windows/macOS 图形模式收到 window 后支持导航和键鼠。二者使用 JPEG 帧。Linux 图形模式收到 graphical 后使用 RFB 二进制帧。图形模式使用原生标签，不启动 CDP。
#[utoipa::path(get,path="/api/admin/remote-browser/ws",tag="admin-remote-browser",
params(("Sec-WebSocket-Protocol"=String,Header,description="remote-browser-v1, ticket.<ticket>")),
responses((status=101,description="升级至 remote-browser-v1"),(status=401,description="票据已过期或已使用"),(status=400,description="会话已达上限")))]
pub async fn connect(
    State(ctx): State<AppContext>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> ApiResult<impl IntoResponse> {
    let protocols = headers
        .get(header::SEC_WEBSOCKET_PROTOCOL)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    let token = protocols
        .split(',')
        .find_map(|v| v.trim().strip_prefix("ticket."))
        .unwrap_or_default();
    if !protocols.split(',').any(|v| v.trim() == PROTOCOL) {
        return Err(ApiError::unauthorized("缺少浏览器协议"));
    }
    let login = TICKETS
        .lock()
        .map_err(|_| busy())?
        .remove(token)
        .filter(|login| login.expires > Utc::now())
        .ok_or_else(|| ApiError::unauthorized("浏览器票据无效或已过期"))?;
    validate(&ctx, &login).await?;
    let path = browser::executable().ok_or_else(|| ApiError::bad_request("找不到服务器浏览器"))?;
    instances::upgrade(ws, ctx, login, path).await
}

async fn audit(ctx: &AppContext, user_id: i32, action: &str, message: &str) {
    record_event(ctx, user_id, action, message, None, None).await;
}

async fn record_event(
    ctx: &AppContext,
    user_id: i32,
    action: &str,
    message: &str,
    id: Option<&str>,
    failure: Option<String>,
) {
    admin_logs::record_with_trace(
        &ctx.db,
        admin_logs::LogInput {
            log_type: "operation",
            level: if failure.is_some() { "error" } else { "info" },
            module: "remote_browser",
            action,
            message,
            user_id: Some(user_id),
            operator: None,
            method: None,
            path: None,
            status: None,
            error_message: failure,
        },
        id.map(str::to_owned)
            .or_else(crate::middleware::access_log::request_id),
    )
    .await;
}
