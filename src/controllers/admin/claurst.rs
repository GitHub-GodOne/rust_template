//! Authenticated gateway to the embedded Claurst executable.
//! Only administrative web sessions may start a process. Prompts, arguments,
//! provider credentials and terminal traffic never go through HTTP audit bodies.
mod bridge;
pub mod discovery;
mod engine;
pub mod network;
pub mod preferences;
mod quota;
pub(super) mod robot;
pub(crate) use engine::shutdown;
mod transport;

use super::{authorize, require_reauth, SessionExt};
use crate::{
    errors::{ApiError, ApiResult},
    models::{admin_logs, rbac, user_sessions},
    responses,
};
use axum::{
    extract::{ws::WebSocketUpgrade, Path, State},
    http::{header, HeaderMap},
    response::IntoResponse,
};
use loco_rs::prelude::{auth, AppContext, Response};
use serde_json::json;
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};
use uuid::Uuid;

// These roots are resolved only by authenticated file operations. Never add
// them to the public shares, static hosting or ordinary root configuration.
fn workspace_key(pid: Uuid, directory: &str) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::new()
        .chain_update(pid.as_bytes())
        .chain_update(directory.as_bytes())
        .finalize();
    format!("claurst.{}", hex::encode(&digest[..16]))
}

pub(super) async fn file_root(
    ctx: &AppContext,
    auth: &auth::JWT,
    session: &SessionExt,
    key: &str,
) -> ApiResult<super::file_manager::FileRootRecord> {
    let login = operator(ctx, auth, session).await?;
    validate(ctx, &login).await?;
    require_reauth(ctx, session).await?;
    let (dirs, _) = preferences::workspace(ctx, login.pid).await?;
    let dir = dirs
        .into_iter()
        .find(|d| workspace_key(login.pid, &d.path) == key)
        .ok_or_else(denied)?;
    if !std::path::Path::new(&dir.path).is_dir() {
        return Err(ApiError::bad_request("工作目录不存在，请重新选择"));
    }
    Ok(super::file_manager::FileRootRecord {
        name: dir.name,
        key: key.to_owned(),
        url_path: String::new(),
        local_root: dir.path,
        enabled: true,
    })
}

const VIEW: &str = "system:claurst:list";
const RUN: &str = "system:claurst:connect";
const PROTOCOL: &str = "claurst-v1";
static TICKETS: LazyLock<Mutex<HashMap<String, Login>>> = LazyLock::new(Mutex::default);

struct Login {
    pid: Uuid,
    user_id: i32,
    sid: String,
    expires: Instant,
}

fn denied() -> ApiError {
    ApiError::forbidden("仅允许通过后台登录的超级管理员使用 Claurst")
}

async fn operator(ctx: &AppContext, auth: &auth::JWT, session: &SessionExt) -> ApiResult<Login> {
    let user = authorize(ctx, auth, VIEW).await?;
    let session = session
        .as_ref()
        .filter(|s| s.user_id == user.id)
        .ok_or_else(denied)?;
    if !rbac::is_super_admin(&ctx.db, user.id).await? {
        return Err(denied());
    }
    Ok(Login {
        pid: user.pid,
        user_id: user.id,
        sid: session.sid.clone(),
        expires: Instant::now() + Duration::from_secs(40),
    })
}

async fn validate(ctx: &AppContext, login: &Login) -> ApiResult<()> {
    let active = user_sessions::validate(&ctx.db, &login.sid, &login.pid.to_string()).await?;
    if !active.is_some_and(|s| s.user_id == login.user_id)
        || !rbac::is_super_admin(&ctx.db, login.user_id).await?
    {
        return Err(denied());
    }
    rbac::assert_permission(&ctx.db, login.user_id, VIEW).await?;
    rbac::assert_permission(&ctx.db, login.user_id, RUN).await
}

fn private<T: serde::Serialize>(value: T) -> Response {
    let mut res = responses::ok(value);
    res.headers_mut().insert(
        header::CACHE_CONTROL,
        axum::http::HeaderValue::from_static("private, no-store"),
    );
    res
}

/// 获取独立的账号工作目录、原版会话列表和内嵌引擎状态。
#[utoipa::path(get,path="/api/admin/claurst/workspace",tag="claurst",security(("bearer_auth"=[])),
responses((status=200,description="工作目录及私有 root_key，可用于 /api/admin/files 的浏览、预览、上传与编辑。会话摘要和可接续的任务 runs（connected、waiting、done）"),(status=403,description="需要超级管理员网页登录")))]
pub async fn workspace(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    session: SessionExt,
) -> ApiResult<Response> {
    let user = operator(&ctx, &auth, &session).await?;
    let (directories, cwd) = preferences::workspace(&ctx, user.pid).await?;
    let directories = directories
        .into_iter()
        .map(|d| {
            json!({
                "name":d.name,"path":d.path,"root_key":workspace_key(user.pid,&d.path)
            })
        })
        .collect::<Vec<_>>();
    let home = engine::profile(user.pid)?;
    let tools = engine::tools(&home).await?;
    let settings = preferences::settings(&ctx).await?;
    let usage = quota::current(&ctx, user.user_id, &settings.quota.unwrap_or_default()).await?;
    let network = settings.network.unwrap_or_default();
    let workbench = settings
        .workbench
        .map(|w| json!({"provider":w.provider,"api_base":w.api_base,"model":w.model}));
    let sessions = tokio::task::spawn_blocking(move || engine::sessions(&home))
        .await
        .map_err(|_| engine::failure())??;
    Ok(private(
        json!({"runs":transport::background::list(user.pid),"cwd":cwd,"directories":directories,"sessions":sessions,"workbench":workbench,"defaults":settings.defaults.unwrap_or_default(),"usage":usage,"tools":tools,"search_provider":network.provider.name(),"web_search":network.search,"web_read":network.read}),
    ))
}

/// 读取原版模型目录，包含用户设置中的模型覆盖。
#[utoipa::path(get,path="/api/admin/claurst/models",tag="claurst",security(("bearer_auth"=[])),responses((status=200,description="供应商和模型，来自 claurst models --json")))]
pub async fn models(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    session: SessionExt,
) -> ApiResult<Response> {
    let user = operator(&ctx, &auth, &session).await?;
    let home = engine::profile(user.pid)?;
    Ok(private(engine::models(&home).await?))
}

/// 按当前账号读取指定会话的原始消息、消耗和模型。
#[utoipa::path(get,path="/api/admin/claurst/sessions/{id}",tag="claurst",security(("bearer_auth"=[])),params(("id"=String,Path)),responses((status=200,description="会话历史"),(status=404,description="会话不存在")))]
pub async fn history(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    session: SessionExt,
    Path(id): Path<String>,
) -> ApiResult<Response> {
    let user = operator(&ctx, &auth, &session).await?;
    let home = engine::profile(user.pid)?;
    let session = tokio::task::spawn_blocking(move || engine::snapshot(&home, &id))
        .await
        .map_err(|_| engine::failure())??;
    Ok(private(session))
}

/// 签发 40 秒有效的单次运行票据，要求通过敏感操作验证。
#[utoipa::path(post,path="/api/admin/claurst/tickets",tag="claurst",security(("bearer_auth"=[])),responses((status=200,description="单次 WebSocket 票据"),(status=403,description="无运行权限或需要二次验证")))]
pub async fn ticket(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    session: SessionExt,
) -> ApiResult<Response> {
    let login = operator(&ctx, &auth, &session).await?;
    rbac::assert_permission(&ctx.db, login.user_id, RUN).await?;
    require_reauth(&ctx, &session).await?;
    let mut tokens = TICKETS.lock().map_err(|_| engine::failure())?;
    tokens.retain(|_, t| t.expires > Instant::now());
    if tokens.len() >= 128 {
        return Err(ApiError::bad_request("待运行请求过多"));
    }
    let key = Uuid::new_v4().simple().to_string();
    tokens.insert(key.clone(), login);
    Ok(private(json!({"ticket":key})))
}

/// 重连使用首帧 {"resume":"工作台返回的任务 UUID"}，只允许当前账号恢复。后台保留断开的对话最多 30 分钟。
/// 首帧为 JSON {mode, cwd, args, input, images, cols, rows}，或 {resume: 任务编号}。
/// chat 可附带 images（PNG、JPEG、WebP、GIF 的 Base64 数据 URL），整帧上限 8 MiB。
/// terminal 使用伪终端，pipe 支持标准输入输出和 ACP。二进制帧传输输入和输出，
/// JSON 帧用于 submit（终端单行提交）、resize、eof、stop、stderr 和 exit。
#[utoipa::path(get,path="/api/admin/claurst/ws",tag="claurst",
params(("Sec-WebSocket-Protocol"=String,Header,description="claurst-v1, ticket.<ticket>")),
responses((status=101,description="运行原版 Claurst"),(status=401,description="票据已失效")))]
pub async fn connect(
    State(ctx): State<AppContext>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> ApiResult<impl IntoResponse> {
    let protocols = headers
        .get(header::SEC_WEBSOCKET_PROTOCOL)
        .and_then(|h| h.to_str().ok())
        .unwrap_or_default();
    let key = protocols
        .split(',')
        .find_map(|part| part.trim().strip_prefix("ticket."))
        .unwrap_or_default();
    let login = TICKETS
        .lock()
        .map_err(|_| engine::failure())?
        .remove(key)
        .filter(|l| {
            l.expires > Instant::now() && protocols.split(',').any(|p| p.trim() == PROTOCOL)
        })
        .ok_or_else(|| ApiError::unauthorized("Claurst 票据无效或过期"))?;
    validate(&ctx, &login).await?;
    Ok(ws
        .protocols([PROTOCOL])
        .max_message_size(8 * 1024 * 1024)
        .on_upgrade(move |socket| transport::serve(socket, ctx, login)))
}

async fn audit(
    ctx: &AppContext,
    user: i32,
    reference: &str,
    action: &str,
    detail: &str,
    error: bool,
) {
    admin_logs::record_with_trace(
        &ctx.db,
        admin_logs::LogInput {
            log_type: "operation",
            level: if error { "error" } else { "info" },
            module: "claurst",
            action,
            message: detail,
            user_id: Some(user),
            operator: None,
            method: None,
            path: None,
            status: None,
            error_message: None,
        },
        Some(reference.to_owned()),
    )
    .await;
}
