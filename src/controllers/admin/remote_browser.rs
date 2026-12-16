//! Remote browser sessions belong to one authenticated web login.
#![allow(clippy::missing_errors_doc)]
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
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct BrowserTicket {
    /// 一次性连接票据，有效期 45 秒。
    pub ticket: String,
    pub expires_at: String,
}

struct Login {
    user_id: i32,
    pid: String,
    sid: String,
    expires: DateTime<Utc>,
}
static TICKETS: LazyLock<Mutex<HashMap<String, Login>>> = LazyLock::new(Mutex::default);
struct Live {
    info: RemoteSessionRecord,
    stop: watch::Sender<bool>,
}
static LIVE: LazyLock<Mutex<HashMap<String, Live>>> = LazyLock::new(Mutex::default);

fn busy() -> ApiError {
    ApiError::internal("远程浏览器状态不可用")
}

pub(super) fn remote_sessions() -> Vec<RemoteSessionRecord> {
    LIVE.lock()
        .map(|items| items.values().map(|v| v.info.clone()).collect())
        .unwrap_or_default()
}
pub(super) fn close_remote_session(id: &str) -> Option<RemoteSessionRecord> {
    let mut items = LIVE.lock().ok()?;
    let live = items.get_mut(id)?;
    live.stop.send_replace(true);
    live.info.status = "closed".into();
    Some(live.info.clone())
}
pub(super) fn close_user_sessions(user_id: i32) -> usize {
    if let Ok(mut tickets) = TICKETS.lock() {
        tickets.retain(|_, session| session.user_id != user_id);
    }
    LIVE.lock().map_or(0, |items| {
        items
            .values()
            .filter(|s| s.info.user_id == user_id)
            .map(|s| {
                s.stop.send_replace(true);
                1
            })
            .sum()
    })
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
        install_error: if admin && browser.is_none() {
            job.failure
        } else {
            None
        },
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
    if browser::install::state().running || browser::executable().is_some() {
        return Ok(responses::ok(browser_status(true)));
    }
    let plan = browser::install::detect().ok_or_else(|| {
        ApiError::bad_request(
            "当前环境不支持自动安装，请检查软件包管理器、运行权限和 REMOTE_BROWSER_BIN",
        )
    })?;
    if browser::install::begin() {
        let name = plan.name();
        tokio::spawn(async move {
            audit(&ctx, user, "install_start", &format!("开始安装 {name}")).await;
            let failure = match tokio::task::spawn_blocking(move || plan.run()).await {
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

/// 申请临时浏览器连接，需要网页登录、查看及使用权限，并遵守远程二次验证设置。
#[utoipa::path(post,path="/api/admin/remote-browser/tickets",tag="admin-remote-browser",security(("bearer_auth"=[])),
responses((status=200,body=ApiResponse<BrowserTicket>),(status=400,description="未安装浏览器或运行账号不支持沙箱"),(status=403,description="无权限、未登录或需要再次确认密码")))]
pub async fn ticket(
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
    // Give the user an actionable HTTP error before attempting a WebSocket upgrade.
    {
        let sessions = LIVE.lock().map_err(|_| busy())?;
        check_capacity(&sessions, user.id)?;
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
            pid: user.pid.to_string(),
            expires,
        },
    );
    Ok(responses::ok(BrowserTicket {
        ticket,
        expires_at: expires.to_rfc3339(),
    }))
}

async fn validate(ctx: &AppContext, login: &Login) -> ApiResult<()> {
    let current = user_sessions::validate(&ctx.db, &login.sid, &login.pid).await?;
    if !current.is_some_and(|s| s.user_id == login.user_id) {
        return Err(ApiError::unauthorized("登录已过期"));
    }
    rbac::assert_permission(&ctx.db, login.user_id, VIEW).await?;
    rbac::assert_permission(&ctx.db, login.user_id, CONNECT).await?;
    Ok(())
}

struct Registration(String);
impl Drop for Registration {
    fn drop(&mut self) {
        if let Ok(mut sessions) = LIVE.lock() {
            sessions.remove(&self.0);
        }
    }
}

fn check_capacity(sessions: &HashMap<String, Live>, user_id: i32) -> ApiResult<()> {
    if sessions.len() >= MAX_SESSIONS || sessions.values().any(|s| s.info.user_id == user_id) {
        return Err(ApiError::bad_request(
            "浏览器会话已达上限，请先断开已有连接",
        ));
    }
    Ok(())
}

fn register(user_id: i32, name: &str) -> ApiResult<(Registration, watch::Receiver<bool>)> {
    let mut sessions = LIVE.lock().map_err(|_| busy())?;
    // Recheck atomically with insertion in case two tickets were issued together.
    check_capacity(&sessions, user_id)?;
    let id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();
    let info = RemoteSessionRecord {
        kind: "browser".into(),
        id: id.clone(),
        user_id,
        user_name: None,
        user_email: None,
        target_key: "local-browser".into(),
        target_name: name.into(),
        address: None,
        status: "connected".into(),
        viewers: 1,
        created_at: now.clone(),
        last_active_at: now,
    };
    let (stop, rx) = watch::channel(false);
    sessions.insert(id.clone(), Live { info, stop });
    Ok((Registration(id), rx))
}

/// 通过 WebSocket 操作临时浏览器。Sec-WebSocket-Protocol 传 remote-browser-v1 和 ticket.加票据值。
/// 接收 ready 后发送 JSON 导航、视口和键鼠事件。二进制帧为 JPEG，文本帧为状态。断开时销毁临时配置。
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
    let (registration, rx) = register(login.user_id, browser::label(&path))?;
    Ok(ws
        .protocols([PROTOCOL])
        .max_frame_size(65536)
        .max_message_size(65536)
        .on_upgrade(move |socket| serve(socket, ctx, login, path, registration, rx)))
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

async fn serve(
    mut socket: WebSocket,
    ctx: AppContext,
    login: Login,
    path: std::path::PathBuf,
    registration: Registration,
    rx: watch::Receiver<bool>,
) {
    let id = &registration.0;
    let user = login.user_id;
    record_event(
        &ctx,
        user,
        "open",
        &format!("打开远程浏览器 {id}"),
        Some(id),
        None,
    )
    .await;
    let monitor = async {
        loop {
            tokio::time::sleep(Duration::from_secs(20)).await;
            if !matches!(
                tokio::time::timeout(Duration::from_secs(10), validate(&ctx, &login)).await,
                Ok(Ok(()))
            ) {
                close_remote_session(id);
                break;
            }
        }
    };
    let result = {
        let run = browser::run(&mut socket, &path, rx, || {
            if let Ok(mut items) = LIVE.lock() {
                if let Some(live) = items.get_mut(id) {
                    live.info.last_active_at = Utc::now().to_rfc3339();
                }
            }
        });
        tokio::pin!(run);
        tokio::select! {result=&mut run=>result, ()=monitor=>run.await}
    };
    if let Err(err) = result {
        // Never include the URL, page content, cookies or input in diagnostics.
        let (failure, reason) = browser::diagnostic(&err);
        let name = browser::label(&path);
        tracing::warn!(session_id=%id,user_id=user,browser=name,stage=failure.code(),%reason,"remote browser ended");
        let error = serde_json::json!({"type":"end","code":failure.code(),"reference":id});
        let _ = tokio::time::timeout(
            Duration::from_secs(2),
            socket.send(Message::Text(error.to_string().into())),
        )
        .await;
        record_event(
            &ctx,
            user,
            "failed",
            &format!("{name} · {reason} · {id}"),
            Some(id),
            Some(reason),
        )
        .await;
    }
    record_event(
        &ctx,
        user,
        "close",
        &format!("关闭远程浏览器 {id}"),
        Some(id),
        None,
    )
    .await;
}
