use super::input::{metrics, web_url};
use anyhow::{bail, ensure, Context, Result};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::time::Duration;
use tokio::{net::TcpStream, time::timeout};
use tokio_tungstenite::{connect_async, tungstenite::Message, MaybeTlsStream, WebSocketStream};

pub(super) const MAX_TABS: usize = 16;

#[derive(serde::Serialize, Clone, Debug, PartialEq)]
pub(super) struct Tab {
    pub id: String,
    pub title: String,
    pub url: String,
}

impl Tab {
    pub fn from_info(info: &Value) -> Option<Self> {
        if info["type"] != "page" {
            return None;
        }
        let address = info["url"].as_str().unwrap_or_default();
        let url = match address {
            "" | "about:blank" => String::new(),
            address => web_url(address)?,
        };
        Some(Self {
            id: info["targetId"].as_str()?.to_owned(),
            title: info["title"]
                .as_str()
                .unwrap_or_default()
                .chars()
                .take(160)
                .collect(),
            url,
        })
    }
}

pub(super) struct DevTools {
    pub tabs: Vec<Tab>,
    pub viewport: Value,
    pending: VecDeque<Value>,
    wire: WebSocketStream<MaybeTlsStream<TcpStream>>,
    next_id: u64,
    session: String,
    pub target: String,
}

impl DevTools {
    #[cfg(test)]
    pub async fn open(endpoint: &str) -> Result<Self> {
        Self::resume(endpoint, None).await
    }

    pub async fn resume(endpoint: &str, previous: Option<&str>) -> Result<Self> {
        let (wire, _) = connect_async(endpoint).await?;
        let mut cdp = Self {
            wire,
            next_id: 0,
            session: String::new(),
            target: String::new(),
            tabs: Vec::new(),
            pending: VecDeque::new(),
            viewport: metrics(1280, 800),
        };
        cdp.call("Browser.setDownloadBehavior", json!({"behavior":"deny"}))
            .await?;
        cdp.call("Target.setDiscoverTargets", json!({"discover":true}))
            .await?;
        let result = cdp.call("Target.getTargets", json!({})).await?;
        cdp.pending.clear();
        for info in result["targetInfos"].as_array().context("no targets")? {
            if info["type"] != "page" {
                continue;
            }
            if let Some(tab) = Tab::from_info(info).filter(|_| cdp.tabs.len() < MAX_TABS) {
                cdp.tabs.push(tab);
            } else if info["targetId"].is_string() {
                cdp.send("Target.closeTarget", json!({"targetId":info["targetId"]}))
                    .await?;
            }
        }
        let selected = cdp
            .tabs
            .iter()
            .find(|tab| Some(tab.id.as_str()) == previous)
            .or_else(|| cdp.tabs.iter().find(|tab| !tab.url.is_empty()))
            .or_else(|| cdp.tabs.first())
            .map(|tab| tab.id.clone());
        let id = match selected {
            Some(id) => id,
            None => cdp.new_page().await?,
        };
        cdp.activate(&id).await?;
        Ok(cdp)
    }

    pub async fn new_page(&mut self) -> Result<String> {
        ensure!(self.tabs.len() < MAX_TABS, "tab limit");
        let page = self
            .call("Target.createTarget", json!({"url":"about:blank"}))
            .await?;
        let id = page["targetId"]
            .as_str()
            .context("missing page")?
            .to_owned();
        self.tabs.push(Tab {
            id: id.clone(),
            title: String::new(),
            url: String::new(),
        });
        Ok(id)
    }

    pub async fn activate(&mut self, id: &str) -> Result<()> {
        ensure!(self.tabs.iter().any(|t| t.id == id), "unrecognized page");
        if self.target == id {
            return Ok(());
        }
        if !self.session.is_empty() {
            self.send("Page.stopScreencast", json!({})).await?;
            self.send("Target.detachFromTarget", json!({"sessionId":self.session}))
                .await?;
        }
        let attached = self
            .call(
                "Target.attachToTarget",
                json!({"targetId":id,"flatten":true}),
            )
            .await?;
        self.session = attached["sessionId"]
            .as_str()
            .context("missing page session")?
            .to_owned();
        self.target = id.to_owned();
        self.call("Page.enable", json!({})).await?;
        self.call(
            "Page.setInterceptFileChooserDialog",
            json!({"enabled":true}),
        )
        .await?;
        self.call("Network.enable", json!({})).await?;
        self.call(
            "Network.setBlockedURLs",
            json!({"urls":["file:*","chrome:*","edge:*","devtools:*"]}),
        )
        .await?;
        self.call("Emulation.setDeviceMetricsOverride", self.viewport.clone())
            .await?;
        self.call("Page.bringToFront", json!({})).await?;
        Ok(())
    }

    // Retain target lifecycle events while waiting for the switch handshake.
    pub(super) async fn call(&mut self, method: &str, params: Value) -> Result<Value> {
        let id = self.send(method, params).await?;
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        loop {
            let reply = tokio::time::timeout_at(deadline, self.read_wire()).await??;
            if matches!(
                reply["method"].as_str(),
                Some(
                    "Target.targetCreated" | "Target.targetInfoChanged" | "Target.targetDestroyed"
                )
            ) {
                ensure!(self.pending.len() < 256, "too many tab events");
                self.pending.push_back(reply);
                continue;
            }
            if reply["id"] == id {
                ensure!(
                    reply.get("error").is_none(),
                    "unsupported browser command {method}"
                );
                return Ok(reply["result"].clone());
            }
        }
    }

    pub async fn start_frames(&mut self) -> Result<u64> {
        self.send(
            "Page.startScreencast",
            json!({"format":"jpeg","quality":78,"everyNthFrame":1}),
        )
        .await
    }

    pub async fn send(&mut self, method: &str, params: Value) -> Result<u64> {
        self.next_id += 1;
        let mut command = json!({"id":self.next_id,"method":method,"params":params});
        if !method.starts_with("Target.") && !method.starts_with("Browser.") {
            command["sessionId"] = json!(self.session);
        }
        timeout(
            Duration::from_secs(5),
            self.wire.send(Message::Text(command.to_string().into())),
        )
        .await??;
        Ok(self.next_id)
    }

    pub async fn receive(&mut self) -> Result<Value> {
        loop {
            let event = match self.pending.pop_front() {
                Some(event) => event,
                None => self.read_wire().await?,
            };
            // Frames from a previously active tab may still be in transit.
            if event["sessionId"]
                .as_str()
                .is_none_or(|id| id == self.session)
            {
                return Ok(event);
            }
        }
    }

    async fn read_wire(&mut self) -> Result<Value> {
        while let Some(message) = self.wire.next().await {
            match message? {
                Message::Text(text) => return Ok(serde_json::from_str(&text)?),
                Message::Close(_) => break,
                _ => {}
            }
        }
        bail!("browser disconnected")
    }
}

pub(super) async fn close_browser(endpoint: &str) -> Result<()> {
    let (mut wire, _) = connect_async(endpoint).await?;
    wire.send(Message::Text(
        json!({"id":1,"method":"Browser.close"}).to_string().into(),
    ))
    .await?;
    Ok(())
}
