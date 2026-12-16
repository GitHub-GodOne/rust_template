use super::input::metrics;
use anyhow::{bail, ensure, Context, Result};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::time::Duration;
use tokio::{net::TcpStream, time::timeout};
use tokio_tungstenite::{connect_async, tungstenite::Message, MaybeTlsStream, WebSocketStream};

pub(super) struct DevTools {
    wire: WebSocketStream<MaybeTlsStream<TcpStream>>,
    next_id: u64,
    session: String,
    pub target: String,
}

impl DevTools {
    pub async fn open(endpoint: &str) -> Result<Self> {
        let (wire, _) = connect_async(endpoint).await?;
        let mut cdp = Self {
            wire,
            next_id: 0,
            session: String::new(),
            target: String::new(),
        };
        // Make exactly one page available. Never expose the debugging socket to the viewer.
        let result = cdp.call("Target.getTargets", json!({})).await?;
        let page = result["targetInfos"]
            .as_array()
            .context("no targets")?
            .iter()
            .find(|target| target["type"] == "page" && target["url"] == "about:blank")
            .and_then(|page| page["targetId"].as_str())
            .map(str::to_owned);
        cdp.target = if let Some(page) = page {
            page
        } else {
            let page = cdp
                .call("Target.createTarget", json!({"url":"about:blank"}))
                .await?;
            page["targetId"].as_str().context("no page")?.to_owned()
        };
        let attached = cdp
            .call(
                "Target.attachToTarget",
                json!({"targetId":cdp.target,"flatten":true}),
            )
            .await?;
        cdp.session = attached["sessionId"]
            .as_str()
            .context("missing page session")?
            .to_owned();
        cdp.call("Browser.setDownloadBehavior", json!({"behavior":"deny"}))
            .await?;
        cdp.call("Target.setDiscoverTargets", json!({"discover":true}))
            .await?;
        cdp.call("Page.enable", json!({})).await?;
        cdp.call(
            "Page.setInterceptFileChooserDialog",
            json!({"enabled":true}),
        )
        .await?;
        cdp.call("Network.enable", json!({})).await?;
        cdp.call(
            "Network.setBlockedURLs",
            json!({"urls":["file:*","chrome:*","edge:*","devtools:*"]}),
        )
        .await?;
        cdp.call("Emulation.setDeviceMetricsOverride", metrics(1280, 800))
            .await?;
        cdp.call("Page.bringToFront", json!({})).await?;
        Ok(cdp)
    }

    // Only used before screen streaming begins, when there are no competing requests.
    async fn call(&mut self, method: &str, params: Value) -> Result<Value> {
        let id = self.send(method, params).await?;
        loop {
            let reply = self.receive().await?;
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
