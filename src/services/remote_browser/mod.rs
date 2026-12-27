//! Private Chromium instances outlive individual viewers.
pub(crate) mod reading;
mod devtools;
#[cfg(target_os = "linux")]
mod display;
mod input;
pub(crate) mod install;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(any(windows, target_os = "macos"))]
mod native;
mod process;
pub(crate) mod profiles;
#[cfg(target_os = "linux")]
mod startup;
mod tabs;
#[cfg(test)]
mod tests;
#[cfg(windows)]
mod windows;
pub(crate) use process::{configured, executable, label};

use anyhow::{bail, Context, Result};
use axum::extract::ws::{Message, WebSocket};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use devtools::DevTools;
use input::{metrics, web_url, Input};
use serde_json::{json, Value};
use std::{
    path::Path,
    sync::{atomic::AtomicUsize, Arc},
    time::Duration,
};
use tokio::time::{interval, timeout, Instant};

pub(crate) async fn prepare_account() -> Result<()> {
    #[cfg(target_os = "linux")]
    if linux::is_root() {
        tokio::task::spawn_blocking(linux::provision).await??;
    }
    Ok(())
}

const IDLE: Duration = Duration::from_secs(15 * 60);

async fn send(client: &mut WebSocket, msg: Message) -> Result<()> {
    timeout(Duration::from_secs(6), client.send(msg)).await??;
    Ok(())
}

async fn notify(client: &mut WebSocket, value: Value) -> Result<()> {
    send(client, Message::Text(value.to_string().into())).await
}

#[derive(Default)]
struct View {
    history: Option<(u64, i64)>,
    navigation: Option<u64>,
    page_info: Option<u64>,
    streaming: Option<u64>,
    paused: bool,
    count: Arc<AtomicUsize>,
}

impl View {
    async fn navigate(&mut self, cdp: &mut DevTools, url: String) -> Result<()> {
        self.navigation = Some(cdp.send("Page.navigate", json!({"url":url})).await?);
        Ok(())
    }

    async fn request_history(&mut self, cdp: &mut DevTools, direction: i64) -> Result<()> {
        if direction != 0 || self.history.is_none() {
            self.history = Some((
                cdp.send("Page.getNavigationHistory", json!({})).await?,
                direction,
            ));
        }
        Ok(())
    }

    async fn input(
        &mut self,
        client: &mut WebSocket,
        cdp: &mut DevTools,
        input: Input,
    ) -> Result<()> {
        match input {
            Input::Navigate { url } => {
                if let Some(url) = web_url(url.trim()) {
                    self.navigate(cdp, url).await?;
                } else {
                    notify(client, json!({"type":"notice","code":"invalid_url"})).await?;
                }
            }
            Input::NewTab => self.new_tab(client, cdp).await?,
            Input::SelectTab { id } => self.select_tab(client, cdp, &id).await?,
            Input::CloseTab { id } => self.remove_tab(client, cdp, &id, true).await?,
            Input::Back => self.request_history(cdp, -1).await?,
            Input::Forward => self.request_history(cdp, 1).await?,
            Input::Reload => {
                cdp.send("Page.reload", json!({})).await?;
            }
            Input::Stop => {
                cdp.send("Page.stopLoading", json!({})).await?;
            }
            Input::Viewport { width, height } => {
                cdp.viewport = metrics(width, height);
                cdp.send("Emulation.setDeviceMetricsOverride", cdp.viewport.clone())
                    .await?;
            }
            Input::Pause if !self.paused => {
                self.paused = true;
                cdp.send("Page.stopScreencast", json!({})).await?;
            }
            Input::Resume if self.paused => {
                self.paused = false;
                self.streaming = Some(cdp.start_frames().await?);
            }
            other => {
                if let Some((method, params)) = other.event() {
                    cdp.send(method, params).await?;
                }
            }
        }
        Ok(())
    }

    async fn history_result(
        &mut self,
        client: &mut WebSocket,
        cdp: &mut DevTools,
        result: &Value,
        direction: i64,
    ) -> Result<()> {
        let Some(entries) = result["entries"].as_array() else {
            return Ok(());
        };
        let index = result["currentIndex"].as_i64().unwrap_or_default();
        if direction != 0 {
            if let Some(entry) = usize::try_from(index + direction)
                .ok()
                .and_then(|i| entries.get(i))
            {
                if entry["url"].as_str().and_then(web_url).is_some() {
                    cdp.send(
                        "Page.navigateToHistoryEntry",
                        json!({"entryId":entry["id"]}),
                    )
                    .await?;
                }
            }
            return Ok(());
        }
        let current = usize::try_from(index).unwrap_or_default();
        if let Some(entry) = entries.get(current) {
            let url = entry["url"].as_str().and_then(web_url).unwrap_or_default();
            let back = current
                .checked_sub(1)
                .and_then(|i| entries.get(i))
                .and_then(|e| e["url"].as_str())
                .and_then(web_url)
                .is_some();
            notify(
                client,
                json!({"type":"location","url":url,"back":back,"forward":current+1<entries.len()}),
            )
            .await?;
        }
        Ok(())
    }

    async fn event(
        &mut self,
        client: &mut WebSocket,
        cdp: &mut DevTools,
        message: Value,
    ) -> Result<()> {
        if let Some(id) = message["id"].as_u64() {
            if self.page_info == Some(id) {
                self.page_info = None;
                let info = &message["result"]["targetInfo"];
                if info["targetId"] == cdp.target {
                    self.page_changed(client, cdp, info, false).await?;
                }
            }
            if let Some((expected, direction)) = self.history {
                if expected == id {
                    self.history = None;
                    self.history_result(client, cdp, &message["result"], direction)
                        .await?;
                }
            }
            if self.streaming == Some(id) && message.get("error").is_some() {
                bail!("screen capture unavailable");
            }
            if self.navigation == Some(id)
                && (message.get("error").is_some() || message["result"]["errorText"].is_string())
            {
                notify(client, json!({"type":"notice","code":"navigation"})).await?;
            }
            return Ok(());
        }
        let p = &message["params"];
        match message["method"].as_str().unwrap_or_default() {
            "Page.screencastFrame" => {
                // Acknowledge only after the viewer accepted this frame. The browser
                // naturally throttles when network bandwidth is limited.
                if !self.paused {
                    let data = p["data"].as_str().context("missing image")?;
                    let jpeg = STANDARD.decode(data)?;
                    send(client, Message::Binary(jpeg.into())).await?;
                }
                cdp.send(
                    "Page.screencastFrameAck",
                    json!({"sessionId":p["sessionId"]}),
                )
                .await?;
            }
            "Page.frameNavigated" if p["frame"].get("parentId").is_none() => {
                self.request_history(cdp, 0).await?;
            }
            "Page.navigatedWithinDocument" => self.request_history(cdp, 0).await?,
            "Page.frameStartedLoading" => {
                notify(client, json!({"type":"loading","active":true})).await?
            }
            "Page.loadEventFired" => {
                // Chromium sometimes only emits the initial URL as title. Read
                // the completed document's tab metadata once, without polling.
                self.page_info = Some(
                    cdp.send("Target.getTargetInfo", json!({"targetId":cdp.target}))
                        .await?,
                );
                self.request_history(cdp, 0).await?;
                notify(client, json!({"type":"loading","active":false})).await?;
            }
            "Page.frameStoppedLoading" => {
                self.request_history(cdp, 0).await?;
                notify(client, json!({"type":"loading","active":false})).await?;
            }
            "Target.targetCreated" | "Target.targetInfoChanged" => {
                self.page_changed(
                    client,
                    cdp,
                    &p["targetInfo"],
                    message["method"] == "Target.targetCreated",
                )
                .await?;
            }
            "Target.targetDestroyed" => {
                if let Some(id) = p["targetId"].as_str() {
                    self.remove_tab(client, cdp, id, false).await?;
                }
            }
            "Page.javascriptDialogOpening" => {
                cdp.send("Page.handleJavaScriptDialog", json!({"accept":false}))
                    .await?;
                notify(client, json!({"type":"notice","code":"dialog"})).await?;
            }
            "Page.fileChooserOpened" => {
                notify(client, json!({"type":"notice","code":"file"})).await?
            }
            "Inspector.targetCrashed" => bail!("page unavailable"),
            _ => {}
        }
        Ok(())
    }
}

async fn stream(
    client: &mut WebSocket,
    cdp: &mut DevTools,
    active: &mut Option<String>,
    count: Arc<AtomicUsize>,
    activity: impl Fn(),
) -> Result<()> {
    let mut view = View {
        count,
        streaming: Some(cdp.start_frames().await?),
        ..View::default()
    };
    view.publish_tabs(client, cdp).await?;
    view.request_history(cdp, 0).await?;
    notify(client, json!({"type":"ready"})).await?;
    let mut last_input = Instant::now();
    let mut clock = interval(Duration::from_secs(20));
    let mut last_seen = Instant::now();
    loop {
        // Persist the selection even when a replacement viewer cancels this stream.
        if active.as_deref() != Some(cdp.target.as_str()) {
            *active = Some(cdp.target.clone());
        }
        tokio::select! {
            received=client.recv()=>{
                last_seen=Instant::now();
                match received.transpose()? {
                    Some(Message::Text(text))=>{
                        let input=serde_json::from_str::<Input>(&text).context("invalid viewer event")?;
                        if !matches!(input,Input::Pause|Input::Resume|Input::Viewport{..}){
                            last_input=Instant::now();
                            activity();
                        }
                        view.input(client,cdp,input).await?;
                    }
                    None|Some(Message::Close(_))=>return Ok(()),
                    Some(Message::Binary(_))=>bail!("invalid viewer data"),
                    _=>{}
                }
            }
            event=cdp.receive()=>view.event(client,cdp,event?).await?,
            _=clock.tick()=>{
                if last_input.elapsed()>=IDLE{
                    notify(client,json!({"type":"end","code":"idle"})).await?;
                    return Ok(());
                }
                if last_seen.elapsed()>Duration::from_secs(65){return Ok(());}
                send(client,Message::Ping(Default::default())).await?;
            }
        }
    }
}

/// Only these fixed diagnostic categories (plus numeric OS/exit codes) may
/// leave the browser service. Protocol errors can contain URL or input data.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Failure {
    #[cfg(any(windows, target_os = "macos"))]
    NativeWindow,
    #[cfg(target_os = "linux")]
    Display,
    Launch,
    Exited(Option<i32>),
    Timeout,
    Handshake,
    Stream,
}

impl Failure {
    pub(crate) fn code(self) -> &'static str {
        match self {
            #[cfg(target_os = "linux")]
            Self::Display => "display",
            #[cfg(any(windows, target_os = "macos"))]
            Self::NativeWindow => "native_window",
            Self::Launch => "launch",
            Self::Exited(_) => "exited",
            Self::Timeout => "startup_timeout",
            Self::Handshake => "handshake",
            Self::Stream => "stream",
        }
    }
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            #[cfg(target_os = "linux")]
            Self::Display => f.write_str("图形显示服务不可用，请检查 Xvfb、x11vnc 和 xdotool"),
            #[cfg(any(windows, target_os = "macos"))]
            Self::NativeWindow => {
                f.write_str("无法捕获浏览器窗口，请检查交互式桌面、最小化状态和应用授权")
            }
            Self::Launch => f.write_str("无法启动浏览器进程"),
            Self::Exited(Some(code)) => write!(f, "浏览器在启动期间退出，退出码 {code}"),
            Self::Exited(None) => f.write_str("浏览器在启动期间被终止"),
            Self::Timeout => f.write_str("等待浏览器就绪超时"),
            Self::Handshake => f.write_str("无法建立浏览器调试连接"),
            Self::Stream => f.write_str("浏览器画面传输中断"),
        }
    }
}

impl std::error::Error for Failure {}

pub(crate) fn diagnostic(error: &anyhow::Error) -> (Failure, String) {
    let failure = error
        .downcast_ref::<Failure>()
        .copied()
        .unwrap_or(Failure::Stream);
    let os_code = error
        .downcast_ref::<std::io::Error>()
        .and_then(std::io::Error::raw_os_error);
    let reason = os_code.map_or_else(
        || failure.to_string(),
        |code| format!("{failure}，系统错误码 {code}"),
    );
    #[cfg(target_os = "linux")]
    if let Some(details) = error.downcast_ref::<startup::ExitDetails>() {
        return (failure, format!("{reason}{details}"));
    }
    (failure, reason)
}

pub(crate) struct Runtime {
    browser: process::Browser,
    #[cfg(target_os = "linux")]
    display: Option<display::Display>,
    #[cfg(any(windows, target_os = "macos"))]
    window: Option<native::Window>,
    #[cfg(any(windows, target_os = "macos"))]
    fresh_window: bool,
    endpoint: String,
    active: Option<String>,
}

impl Runtime {
    pub(crate) async fn start(
        path: &Path,
        profile: &Path,
        restore: bool,
        cdp: bool,
        proxy: Option<&str>,
    ) -> Result<Self> {
        #[cfg(target_os = "linux")]
        let display = if cdp {
            None
        } else {
            Some(
                display::Display::start(profile)
                    .await
                    .context(Failure::Display)?,
            )
        };
        #[cfg(target_os = "linux")]
        let x11 = display.as_ref().map(display::Display::environment);
        #[cfg(not(target_os = "linux"))]
        let x11 = None;
        let mut browser = process::Browser::start(path, Some(profile), restore, cdp, proxy, x11)
            .context(Failure::Launch)?;
        #[cfg(target_os = "linux")]
        if let Some(screen) = display {
            if let Err(err) = screen.wait_for_window(&mut browser).await {
                browser.request_close();
                browser.finish().await;
                screen.finish().await;
                return Err(err);
            }
            return Ok(Self {
                browser,
                display: Some(screen),
                endpoint: String::new(),
                active: None,
            });
        }
        #[cfg(any(windows, target_os = "macos"))]
        if !cdp {
            return match native::Window::wait(&mut browser).await {
                Ok(window) => Ok(Self {
                    browser,
                    window: Some(window),
                    fresh_window: !restore,
                    endpoint: String::new(),
                    active: None,
                }),
                Err(err) => {
                    browser.finish().await;
                    Err(err.context(Failure::NativeWindow))
                }
            };
        }
        let endpoint = timeout(Duration::from_secs(20), browser.endpoint())
            .await
            .context(Failure::Timeout)
            .and_then(|v| v);
        match endpoint {
            Ok(endpoint) => Ok(Self {
                browser,
                #[cfg(target_os = "linux")]
                display: None,
                #[cfg(any(windows, target_os = "macos"))]
                window: None,
                #[cfg(any(windows, target_os = "macos"))]
                fresh_window: false,
                endpoint,
                active: None,
            }),
            Err(err) => {
                browser.finish().await;
                Err(err)
            }
        }
    }

    pub(crate) async fn attach(
        &mut self,
        client: &mut WebSocket,
        count: Arc<AtomicUsize>,
        activity: impl Fn(),
    ) -> Result<()> {
        self.browser.check_startup().await?;
        #[cfg(target_os = "linux")]
        if let Some(screen) = &mut self.display {
            return screen
                .attach(client, &mut self.browser, activity)
                .await
                .context(Failure::Display);
        }
        #[cfg(any(windows, target_os = "macos"))]
        if let Some(window) = &mut self.window {
            let fresh = std::mem::take(&mut self.fresh_window);
            return window
                .attach(client, &mut self.browser, activity, fresh)
                .await
                .context(Failure::NativeWindow);
        }
        let mut cdp = timeout(
            Duration::from_secs(12),
            DevTools::resume(&self.endpoint, self.active.as_deref()),
        )
        .await
        .context(Failure::Timeout)?
        .context(Failure::Handshake)?;
        // Drop the DevTools connection when the viewer goes away. The actual
        // browser and its tabs remain alive without a screen capture stream.
        stream(client, &mut cdp, &mut self.active, count, activity)
            .await
            .context(Failure::Stream)
    }

    pub(crate) async fn alive(&mut self) -> bool {
        #[cfg(target_os = "linux")]
        if self.display.as_mut().is_some_and(|s| !s.alive()) {
            return false;
        }
        self.browser.check_startup().await.is_ok()
    }

    pub(crate) async fn finish(self) {
        #[cfg(any(windows, target_os = "macos"))]
        if let Some(window) = self.window {
            let mut browser = self.browser;
            if browser.check_startup().await.is_ok() {
                window.close();
            }
            browser.finish().await;
            return;
        }
        #[cfg(target_os = "linux")]
        if let Some(screen) = self.display {
            let mut browser = self.browser;
            browser.request_close();
            browser.finish().await;
            screen.finish().await;
            return;
        }
        let _ = timeout(
            Duration::from_secs(2),
            devtools::close_browser(&self.endpoint),
        )
        .await;
        self.browser.finish().await;
    }
}
