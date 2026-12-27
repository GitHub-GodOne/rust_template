//! Per-instance lifecycle feed. Never forward raw config, error dumps or payloads.
use std::{future::Future, io};
use tokio::{sync::mpsc::Sender, task::JoinHandle};

pub struct Event {
    pub kind: &'static str,
    pub subject: String,
    pub reason: Option<String>,
}

tokio::task_local! { static EVENTS: Sender<Event>; }

pub async fn observe<T>(sender: Sender<Event>, future: impl Future<Output = T>) -> T {
    EVENTS.scope(sender, future).await
}

// Propagate the subscription across config reloads, retries and data tasks.
pub(crate) fn spawn<F>(future: F) -> JoinHandle<F::Output>
where
    F: Future + Send + 'static,
    F::Output: Send + 'static,
{
    match EVENTS.try_with(Clone::clone) {
        Ok(sender) => tokio::spawn(EVENTS.scope(sender, future)),
        Err(_) => tokio::spawn(future),
    }
}

pub fn reason(err: &anyhow::Error) -> String {
    let text = format!("{err:#}").to_ascii_lowercase();
    let category = if text.contains("busy")
        || text.contains("already connected")
        || text.contains("mapping port")
    {
        "mapping port unavailable"
    } else if text.contains("no such") || text.contains("not exist") {
        "service not found"
    } else if text.contains("authentication") {
        "authentication failed"
    } else if text.contains("timed out") || text.contains("timeout") || text.contains("deadline") {
        "timeout"
    } else if text.contains("connect to") {
        "connect failed"
    } else if text.contains("listen") {
        "listen failed"
    } else if text.contains("handshake") {
        "handshake failed"
    } else {
        "connection error"
    };
    if let Some(io) = err.downcast_ref::<io::Error>() {
        format!("{category} ({:?})", io.kind())
    } else {
        category.to_owned()
    }
}

pub(crate) async fn send(kind: &'static str, subject: &str, error: Option<&anyhow::Error>) {
    if let Ok(sender) = EVENTS.try_with(Clone::clone) {
        let event = Event {
            kind,
            subject: subject
                .chars()
                .filter(|c| !c.is_control())
                .take(220)
                .collect(),
            reason: error.map(reason),
        };
        let _ = sender.send(event).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn scoped_connections_are_isolated_and_redacted() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(4);
        observe(tx, async {
            spawn(async {
                let error = anyhow::anyhow!("Authentication failed: secret-value");
                send("failed", "demo", Some(&error)).await;
            })
            .await
            .unwrap();
        })
        .await;
        send("connected", "other", None).await;
        let event = rx.recv().await.unwrap();
        assert_eq!(event.subject, "demo");
        assert_eq!(event.reason.as_deref(), Some("authentication failed"));
        assert!(rx.recv().await.is_none());
    }
}
