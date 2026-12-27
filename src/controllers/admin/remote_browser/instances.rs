//! Browser lifetime and viewer lifetime are deliberately independent.
use super::*;
use crate::models::ui_preferences;
use browser::profiles;
use serde::Deserialize;
use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering},
    Arc,
};
use tokio::sync::mpsc;

const KEY: &str = "remote_browser";
const KEEP_ALIVE: Duration = Duration::from_secs(30 * 60);

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct BrowserSettings {
    /// false 使用普通图形浏览器，true 使用无头 CDP 模式。
    #[serde(default)]
    pub cdp: bool,
    /// 当前账号的独立代理。留空直连，支持 http、https、socks5，禁止凭据。
    #[serde(default)]
    pub proxy: Option<String>,
    pub restore: bool,
    pub clear_on_disconnect: bool,
}
impl Default for BrowserSettings {
    fn default() -> Self {
        Self {
            cdp: false,
            proxy: None,
            restore: true,
            clear_on_disconnect: false,
        }
    }
}

pub(super) async fn settings(ctx: &AppContext, user: i32) -> ApiResult<BrowserSettings> {
    let Some(row) = ui_preferences::find(&ctx.db, user, KEY).await? else {
        return Ok(BrowserSettings::default());
    };
    let mut config: BrowserSettings = serde_json::from_str(&row.value)
        .map_err(|_| ApiError::bad_request("远程浏览器配置无法读取，请检查账号设置"))?;
    config.proxy = super::network::proxy(config.proxy.as_deref())?;
    Ok(config)
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct BrowserInstance {
    pub id: String,
    pub status: String,
    pub last_active_at: String,
    pub tabs: usize,
}
#[derive(Serialize, utoipa::ToSchema)]
pub struct BrowserWorkspace {
    pub settings: BrowserSettings,
    pub instances: Vec<BrowserInstance>,
}

#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in=Query)]
pub struct TicketOptions {
    /// 留空新建。提供本人实例编号时恢复该浏览器。
    pub instance_id: Option<Uuid>,
}

#[derive(Copy, Clone, PartialEq)]
enum Stop {
    Running,
    Close,
    Erase,
}

struct Viewer {
    socket: WebSocket,
    login: Login,
}
struct Live {
    owner: Uuid,
    info: RemoteSessionRecord,
    stop: watch::Sender<Stop>,
    viewers: mpsc::Sender<Viewer>,
    count: Arc<AtomicUsize>,
    clear: Arc<AtomicBool>,
}

static LIVE: LazyLock<Mutex<HashMap<String, Live>>> = LazyLock::new(Mutex::default);
// Serializes profile allocation and offline removal, never held during a browser session.
static CHANGES: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub(in crate::controllers::admin) fn remote_sessions() -> Vec<RemoteSessionRecord> {
    LIVE.lock()
        .map(|items| items.values().map(|v| v.info.clone()).collect())
        .unwrap_or_default()
}
fn stop(live: &mut Live, why: Stop) {
    if *live.stop.borrow() != Stop::Erase {
        live.stop.send_replace(why);
    }
    live.info.status = "closing".into();
}
pub(in crate::controllers::admin) fn close_remote_session(id: &str) -> Option<RemoteSessionRecord> {
    let mut sessions = LIVE.lock().ok()?;
    let live = sessions.get_mut(id)?;
    stop(live, Stop::Close);
    Some(live.info.clone())
}
pub(in crate::controllers::admin) fn close_user_sessions(user: i32) -> usize {
    if let Ok(mut tickets) = TICKETS.lock() {
        tickets.retain(|_, t| t.user_id != user);
    }
    LIVE.lock().map_or(0, |mut all| {
        let mut n = 0;
        for live in all.values_mut().filter(|v| v.info.user_id == user) {
            stop(live, Stop::Close);
            n += 1;
        }
        n
    })
}

pub(crate) async fn shutdown() {
    if let Ok(mut all) = LIVE.lock() {
        for live in all.values_mut() {
            stop(live, Stop::Close);
        }
    }
    for _ in 0..60 {
        if LIVE.lock().map_or(true, |v| v.is_empty()) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

async fn saved(owner: Uuid) -> ApiResult<Vec<(Uuid, DateTime<Utc>)>> {
    tokio::task::spawn_blocking(move || profiles::saved(owner))
        .await
        .map_err(|_| busy())?
        .map_err(|_| ApiError::internal("无法读取浏览器配置目录"))
}

/// 仅列出当前账号的运行中、已断开及已保存的浏览器，不返回网址、Cookie 或服务器路径。
#[utoipa::path(get,path="/api/admin/remote-browser/workspace",tag="admin-remote-browser",security(("bearer_auth"=[])),
responses((status=200,body=ApiResponse<BrowserWorkspace>)))]
pub async fn workspace(auth: auth::JWT, State(ctx): State<AppContext>) -> ApiResult<Response> {
    let user = authorize(&ctx, &auth, CONNECT).await?;
    let settings = settings(&ctx, user.id).await?;
    let mut rows = HashMap::new();
    for (id, date) in saved(user.pid).await? {
        rows.insert(
            id.to_string(),
            BrowserInstance {
                id: id.to_string(),
                status: "saved".into(),
                last_active_at: date.to_rfc3339(),
                tabs: 0,
            },
        );
    }
    for (id, item) in LIVE
        .lock()
        .map_err(|_| busy())?
        .iter()
        .filter(|(_, item)| item.owner == user.pid)
    {
        rows.insert(
            id.clone(),
            BrowserInstance {
                id: id.clone(),
                status: item.info.status.clone(),
                last_active_at: item.info.last_active_at.clone(),
                tabs: item.count.load(Ordering::Relaxed),
            },
        );
    }
    let mut instances = rows.into_values().collect::<Vec<_>>();
    instances.sort_by(|a, b| b.last_active_at.cmp(&a.last_active_at));
    Ok(responses::ok(BrowserWorkspace {
        settings,
        instances,
    }))
}

/// 保存本人浏览器设置。切换模式或代理时需要重新启动实例，其他账号不受影响。
#[utoipa::path(put,path="/api/admin/remote-browser/settings",tag="admin-remote-browser",security(("bearer_auth"=[])),
request_body=BrowserSettings,responses((status=200,body=ApiResponse<BrowserSettings>)))]
pub async fn save_settings(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    session: SessionExt,
    Json(mut config): Json<BrowserSettings>,
) -> ApiResult<Response> {
    let user = authorize(&ctx, &auth, CONNECT).await?;
    check_session(&ctx, &session, user.id).await?;
    let _guard = CHANGES.lock().await;
    config.proxy = super::network::proxy(config.proxy.as_deref())?;
    let previous = settings(&ctx, user.id).await?;
    let restart = previous.cdp != config.cdp || previous.proxy != config.proxy;
    if config.clear_on_disconnect {
        config.restore = false;
    }
    ui_preferences::save(
        &ctx.db,
        user.id,
        KEY,
        serde_json::to_string(&config).map_err(|_| busy())?,
    )
    .await?;
    TICKETS
        .lock()
        .map_err(|_| busy())?
        .retain(|_, ticket| ticket.user_id != user.id);
    {
        let mut all = LIVE.lock().map_err(|_| busy())?;
        for item in all.values_mut().filter(|i| i.owner == user.pid) {
            if item.info.viewers > 0 && item.info.status != "closing" {
                item.clear
                    .store(config.clear_on_disconnect, Ordering::Relaxed);
            }
            if restart {
                stop(item, Stop::Close);
            }
        }
    }
    audit(&ctx, user.id, "settings", "修改远程浏览器偏好").await;
    Ok(responses::ok(config))
}

pub(super) async fn check_session(
    ctx: &AppContext,
    session: &SessionExt,
    user: i32,
) -> ApiResult<()> {
    if !session.as_ref().is_some_and(|s| s.user_id == user) {
        return Err(ApiError::forbidden("请通过网页登录操作"));
    }
    require_remote_reauth(ctx, session).await
}

/// 关闭本账号的浏览器进程并保留网站数据。仅适用于未开启断开清除的实例。
#[utoipa::path(post,path="/api/admin/remote-browser/instances/{id}/close",tag="admin-remote-browser",security(("bearer_auth"=[])),
params(("id"=Uuid,Path,description="本账号的实例编号")),responses((status=200,description="已请求关闭并保留数据"),(status=400,description="该实例已设置断开清除"),(status=404,description="实例不存在或已关闭")))]
pub async fn close_instance(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    session: SessionExt,
    axum::extract::Path(id): axum::extract::Path<Uuid>,
) -> ApiResult<Response> {
    let user = authorize(&ctx, &auth, CONNECT).await?;
    check_session(&ctx, &session, user.id).await?;
    let _guard = CHANGES.lock().await;
    let key = id.to_string();
    {
        let mut all = LIVE.lock().map_err(|_| busy())?;
        let item = all
            .get_mut(&key)
            .filter(|item| item.owner == user.pid && item.info.status != "closing")
            .ok_or_else(missing)?;
        if item.clear.load(Ordering::Relaxed) {
            return Err(ApiError::bad_request("该实例已设置断开清除，无法保留数据"));
        }
        stop(item, Stop::Close);
    }
    record_event(
        &ctx,
        user.id,
        "stop",
        "关闭远程浏览器并保留数据",
        Some(&key),
        None,
    )
    .await;
    Ok(responses::ok(serde_json::json!({"closing":true})))
}

/// 完全关闭所选实例并清除该实例的私有浏览数据。不会操作其他账号或系统的日常浏览器。
#[utoipa::path(delete,path="/api/admin/remote-browser/instances/{id}",tag="admin-remote-browser",security(("bearer_auth"=[])),
params(("id"=Uuid,Path,description="本账号的实例编号")),responses((status=200,description="已请求关闭或已清除存档"),(status=404,description="实例不存在")))]
pub async fn remove_instance(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    session: SessionExt,
    axum::extract::Path(id): axum::extract::Path<Uuid>,
) -> ApiResult<Response> {
    let user = authorize(&ctx, &auth, CONNECT).await?;
    check_session(&ctx, &session, user.id).await?;
    let _guard = CHANGES.lock().await;
    let running = {
        let mut all = LIVE.lock().map_err(|_| busy())?;
        if let Some(item) = all.get_mut(&id.to_string()).filter(|i| i.owner == user.pid) {
            stop(item, Stop::Erase);
            true
        } else {
            false
        }
    };
    if !running {
        if !saved(user.pid).await?.iter().any(|(s, _)| *s == id) {
            return Err(missing());
        }
        profiles::remove(user.pid, id)
            .await
            .map_err(|_| ApiError::internal("无法清除浏览器数据"))?;
    }
    record_event(
        &ctx,
        user.id,
        "erase",
        "完全关闭并清除远程浏览器",
        Some(&id.to_string()),
        None,
    )
    .await;
    Ok(responses::ok(serde_json::json!({"closing":running})))
}

fn missing() -> ApiError {
    ApiError::not_found("浏览器实例不存在或已关闭")
}

enum Destination {
    Live(mpsc::Sender<Viewer>),
    Launch(bool),
}

async fn destination(
    ctx: &AppContext,
    user: i32,
    owner: Uuid,
    requested: Option<Uuid>,
) -> ApiResult<(Destination, BrowserSettings)> {
    let config = settings(ctx, user).await?;
    {
        let sessions = LIVE.lock().map_err(|_| busy())?;
        if let Some(item) = requested.and_then(|s| sessions.get(&s.to_string())) {
            if item.owner != owner
                || item.info.status == "closing"
                || *item.stop.borrow() != Stop::Running
            {
                return Err(missing());
            }
            return Ok((Destination::Live(item.viewers.clone()), config));
        }
        if sessions.len() >= MAX_SESSIONS
            || sessions.values().filter(|v| v.owner == owner).count() >= 3
        {
            return Err(ApiError::bad_request(
                "浏览器实例已达上限，请先完全关闭一个实例",
            ));
        }
    }
    let saved = saved(owner).await?;
    if let Some(id) = requested {
        if !saved.iter().any(|(p, _)| *p == id) {
            return Err(missing());
        }
    } else if !config.clear_on_disconnect && saved.len() >= 12 {
        return Err(ApiError::bad_request(
            "已保存 12 个浏览器，请先清除不再使用的实例",
        ));
    }
    Ok((Destination::Launch(requested.is_some()), config))
}

pub(super) async fn preflight(
    ctx: &AppContext,
    user: i32,
    owner: Uuid,
    requested: Option<Uuid>,
) -> ApiResult<BrowserSettings> {
    destination(ctx, user, owner, requested)
        .await
        .map(|(_, config)| config)
}

struct Actor {
    id: Uuid,
    owner: Uuid,
    user: i32,
    path: std::path::PathBuf,
    stop: watch::Receiver<Stop>,
    viewers: mpsc::Receiver<Viewer>,
    count: Arc<AtomicUsize>,
    clear: Arc<AtomicBool>,
    existing: bool,
    config: BrowserSettings,
}

impl Drop for Actor {
    fn drop(&mut self) {
        if let Ok(mut all) = LIVE.lock() {
            all.remove(&self.id.to_string());
        }
    }
}

pub(super) async fn upgrade(
    ws: WebSocketUpgrade,
    ctx: AppContext,
    login: Login,
    path: std::path::PathBuf,
) -> ApiResult<Response> {
    let _guard = CHANGES.lock().await;
    let (dest, config) = destination(&ctx, login.user_id, login.pid, login.instance_id).await?;
    let ws = ws
        .protocols([PROTOCOL])
        .max_frame_size(65536)
        .max_message_size(65536);
    let existing = match dest {
        Destination::Live(tx) => {
            return Ok(ws
                .on_upgrade(move |socket| async move {
                    let _ = tx.try_send(Viewer { socket, login });
                })
                .into_response())
        }
        Destination::Launch(existing) => existing,
    };
    let id = login.instance_id.unwrap_or_else(Uuid::new_v4);
    let now = Utc::now().to_rfc3339();
    let info = RemoteSessionRecord {
        kind: "browser".into(),
        id: id.to_string(),
        user_id: login.user_id,
        user_name: None,
        user_email: None,
        target_key: "local-browser".into(),
        target_name: browser::label(&path).into(),
        address: None,
        status: "starting".into(),
        viewers: 1,
        created_at: now.clone(),
        last_active_at: now,
    };
    let (stop, rx) = watch::channel(Stop::Running);
    let (tx, viewers) = mpsc::channel(1);
    let count = Arc::new(AtomicUsize::new(0));
    let clear = Arc::new(AtomicBool::new(config.clear_on_disconnect));
    LIVE.lock().map_err(|_| busy())?.insert(
        id.to_string(),
        Live {
            owner: login.pid,
            info,
            stop,
            viewers: tx,
            count: count.clone(),
            clear: clear.clone(),
        },
    );
    let mut actor = Actor {
        id,
        user: login.user_id,
        owner: login.pid,
        path,
        stop: rx,
        viewers,
        count,
        clear,
        existing,
        config,
    };
    Ok(ws
        .on_upgrade(move |socket| async move { actor.serve(ctx, Viewer { socket, login }).await })
        .into_response())
}

fn mark(id: &str, state: Option<&str>) {
    if let Ok(mut all) = LIVE.lock() {
        if let Some(item) = all.get_mut(id) {
            if let Some(state) = state {
                if *item.stop.borrow() != Stop::Running {
                    return;
                }
                item.info.status = state.into();
                item.info.viewers = usize::from(state == "connected");
            }
            item.info.last_active_at = Utc::now().to_rfc3339();
        }
    }
}

async fn message(ws: &mut WebSocket, value: serde_json::Value) {
    let _ = tokio::time::timeout(
        Duration::from_secs(2),
        ws.send(Message::Text(value.to_string().into())),
    )
    .await;
}

impl Actor {
    async fn report(&self, ctx: &AppContext, ws: &mut WebSocket, error: &anyhow::Error) {
        let (failure, reason) = browser::diagnostic(error);
        let name = browser::label(&self.path);
        let id = self.id.to_string();
        tracing::warn!(session_id=%id,user_id=self.user,browser=name,stage=failure.code(),%reason,"remote browser ended");
        message(
            ws,
            serde_json::json!({"type":"end","code":failure.code(),"reference":id}),
        )
        .await;
        record_event(
            ctx,
            self.user,
            "failed",
            &format!("{name} · {reason} · {id}"),
            Some(&id),
            Some(reason),
        )
        .await;
    }

    async fn serve(&mut self, ctx: AppContext, mut viewer: Viewer) {
        let id = self.id.to_string();
        let mut temporary = None;
        let folder = if self.clear.load(Ordering::Relaxed) && !self.existing {
            profiles::temporary(self.owner, self.id).map(|dir| {
                let path = dir.path().to_owned();
                temporary = Some(dir);
                path
            })
        } else {
            profiles::prepare(self.owner, self.id, self.existing)
        };
        let prepared = folder.is_ok();
        let result = match folder {
            Ok(dir) => {
                browser::Runtime::start(
                    &self.path,
                    &dir,
                    self.existing,
                    self.config.cdp,
                    self.config.proxy.as_deref(),
                )
                .await
            }
            Err(error) => Err(anyhow::Error::new(error).context(browser::Failure::Launch)),
        };
        match result {
            Ok(mut runtime) => {
                self.view(&ctx, &mut runtime, viewer).await;
                mark(&id, Some("closing"));
                runtime.finish().await;
            }
            Err(error) => {
                self.report(&ctx, &mut viewer.socket, &error).await;
                if !self.existing {
                    self.clear.store(true, Ordering::Relaxed);
                }
            }
        }
        let _guard = CHANGES.lock().await;
        let erase = self.clear.load(Ordering::Relaxed) || *self.stop.borrow() == Stop::Erase;
        let owner = self.owner;
        let key = self.id;
        let cleanup = match (temporary, erase) {
            (Some(folder), erase) => tokio::task::spawn_blocking(move || {
                if erase {
                    folder.close()
                } else {
                    profiles::retain(folder)
                }
            })
            .await
            .unwrap_or_else(|err| Err(err.into())),
            (None, true) if prepared || *self.stop.borrow() == Stop::Erase => {
                profiles::remove(owner, key).await
            }
            (None, _) => Ok(()),
        };
        if let Err(err) = cleanup {
            tracing::warn!(session_id=%id,reason=%err.kind(),"browser profile finalization failed");
            record_event(
                &ctx,
                self.user,
                "cleanup_failed",
                if erase {
                    "清除远程浏览器数据失败"
                } else {
                    "保存远程浏览器数据失败"
                },
                Some(&id),
                Some("请检查浏览器配置目录权限".into()),
            )
            .await;
        }
        record_event(
            &ctx,
            self.user,
            "close",
            &format!("关闭远程浏览器 {id}"),
            Some(&id),
            None,
        )
        .await;
    }

    async fn view(&mut self, ctx: &AppContext, runtime: &mut browser::Runtime, mut viewer: Viewer) {
        let id = self.id.to_string();
        loop {
            if *self.stop.borrow() != Stop::Running || validate(ctx, &viewer.login).await.is_err() {
                break;
            }
            {
                // A previously detached instance may be reopened after the
                // owner changed retention. Apply it only to the resumed viewer.
                let _guard = CHANGES.lock().await;
                let Ok(prefs) = settings(ctx, self.user).await else {
                    break;
                };
                if prefs.cdp != self.config.cdp
                    || prefs.proxy != self.config.proxy
                    || *self.stop.borrow() != Stop::Running
                {
                    break;
                }
                self.clear
                    .store(prefs.clear_on_disconnect, Ordering::Relaxed);
                mark(&id, Some("connected"));
            }
            record_event(
                ctx,
                self.user,
                "open",
                &format!(
                    "连接远程浏览器 {id} · {} · {}",
                    if self.config.cdp { "CDP" } else { "图形" },
                    if self.config.proxy.is_some() {
                        "代理"
                    } else {
                        "直连"
                    }
                ),
                Some(&id),
                None,
            )
            .await;
            message(
                &mut viewer.socket,
                serde_json::json!({"type":"instance","id":id}),
            )
            .await;
            let monitor = async {
                loop {
                    tokio::time::sleep(Duration::from_secs(20)).await;
                    if !matches!(
                        tokio::time::timeout(Duration::from_secs(10), validate(ctx, &viewer.login))
                            .await,
                        Ok(Ok(()))
                    ) {
                        break;
                    }
                }
            };
            let result = tokio::select! {
                biased;
                _=self.stop.changed()=>None,
                ()=monitor=>None,
                next=self.viewers.recv()=>{
                    message(&mut viewer.socket,serde_json::json!({"type":"end","code":"replaced"})).await;
                    let Some(next)=next else {break;};
                    viewer=next;
                    continue;
                }
                result=runtime.attach(&mut viewer.socket,self.count.clone(),||mark(&id,None))=>Some(result)
            };
            let Some(result) = result else {
                message(
                    &mut viewer.socket,
                    serde_json::json!({"type":"end","code":"revoked"}),
                )
                .await;
                break;
            };
            if let Err(error) = result {
                // A viewer can disappear without a close frame (reload, network loss).
                if error.downcast_ref::<axum::Error>().is_none() {
                    self.report(ctx, &mut viewer.socket, &error).await;
                    break;
                }
            }
            if self.clear.load(Ordering::Relaxed) {
                break;
            }
            drop(viewer);
            mark(&id, Some("detached"));
            record_event(
                ctx,
                self.user,
                "detach",
                &format!("断开远程浏览器 {id}"),
                Some(&id),
                None,
            )
            .await;
            let idle = async {
                let deadline = tokio::time::sleep(KEEP_ALIVE);
                tokio::pin!(deadline);
                loop {
                    tokio::select! {
                        _=&mut deadline=>return,
                        _=tokio::time::sleep(Duration::from_secs(10))=>if !runtime.alive().await{return;}
                    }
                }
            };
            viewer = tokio::select! {
                _=self.stop.changed()=>break,
                ()=idle=>break,
                next=self.viewers.recv()=>match next{Some(next)=>next,None=>break}
            };
        }
    }
}
