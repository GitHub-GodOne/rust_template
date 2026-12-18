//! One CDP page session streams at a time. Other tabs remain in Chromium.
use super::{
    devtools::{Tab, MAX_TABS},
    notify, DevTools, View, WebSocket,
};
use anyhow::Result;
use serde_json::{json, Value};
use std::sync::atomic::Ordering;

impl View {
    pub(super) async fn publish_tabs(&self, client: &mut WebSocket, cdp: &DevTools) -> Result<()> {
        self.count.store(cdp.tabs.len(), Ordering::Relaxed);
        notify(
            client,
            json!({"type":"tabs","active":cdp.target,"tabs":cdp.tabs}),
        )
        .await
    }

    pub(super) async fn select_tab(
        &mut self,
        client: &mut WebSocket,
        cdp: &mut DevTools,
        id: &str,
    ) -> Result<()> {
        if !cdp.tabs.iter().any(|tab| tab.id == id) || id == cdp.target {
            return self.publish_tabs(client, cdp).await;
        }
        cdp.activate(id).await?;
        self.history = None;
        self.page_info = None;
        self.navigation = None;
        self.streaming = if self.paused {
            None
        } else {
            Some(cdp.start_frames().await?)
        };
        self.publish_tabs(client, cdp).await?;
        self.request_history(cdp, 0).await
    }

    pub(super) async fn new_tab(
        &mut self,
        client: &mut WebSocket,
        cdp: &mut DevTools,
    ) -> Result<()> {
        if cdp.tabs.len() >= MAX_TABS {
            return notify(client, json!({"type":"notice","code":"tab_limit"})).await;
        }
        let id = cdp.new_page().await?;
        self.select_tab(client, cdp, &id).await
    }

    pub(super) async fn remove_tab(
        &mut self,
        client: &mut WebSocket,
        cdp: &mut DevTools,
        id: &str,
        close: bool,
    ) -> Result<()> {
        let Some(index) = cdp.tabs.iter().position(|tab| tab.id == id) else {
            return Ok(());
        };
        cdp.tabs.remove(index);
        if id == cdp.target {
            let next = if cdp.tabs.is_empty() {
                cdp.new_page().await?
            } else {
                cdp.tabs[index.min(cdp.tabs.len() - 1)].id.clone()
            };
            self.select_tab(client, cdp, &next).await?;
        } else {
            self.publish_tabs(client, cdp).await?;
        }
        if close {
            cdp.send("Target.closeTarget", json!({"targetId":id}))
                .await?;
        }
        Ok(())
    }

    pub(super) async fn page_changed(
        &mut self,
        client: &mut WebSocket,
        cdp: &mut DevTools,
        info: &Value,
        created: bool,
    ) -> Result<()> {
        if info["type"] != "page" {
            return Ok(());
        }
        let Some(id) = info["targetId"].as_str() else {
            return Ok(());
        };
        // Detaching while closing a page can emit one final info change
        // before targetDestroyed. Do not reinsert the tab or steal focus.
        if !created && !cdp.tabs.iter().any(|t| t.id == id) {
            return Ok(());
        }
        let Some(tab) = Tab::from_info(info) else {
            if cdp.tabs.iter().any(|t| t.id == id) {
                self.remove_tab(client, cdp, id, true).await?;
            } else {
                cdp.send("Target.closeTarget", json!({"targetId":id}))
                    .await?;
            }
            return Ok(());
        };
        if let Some(found) = cdp.tabs.iter_mut().find(|t| t.id == id) {
            if *found == tab {
                return Ok(());
            }
            *found = tab;
            return self.publish_tabs(client, cdp).await;
        }
        if cdp.tabs.len() >= MAX_TABS {
            cdp.send("Target.closeTarget", json!({"targetId":id}))
                .await?;
            return notify(client, json!({"type":"notice","code":"tab_limit"})).await;
        }
        let activate = info["openerId"] == cdp.target
            || (cdp.tabs.iter().all(|t| t.url.is_empty()) && !tab.url.is_empty());
        cdp.tabs.push(tab);
        if activate {
            self.select_tab(client, cdp, id).await
        } else {
            self.publish_tabs(client, cdp).await
        }
    }
}
