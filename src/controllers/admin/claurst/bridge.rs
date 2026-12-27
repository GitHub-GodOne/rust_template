//! Per-process loopback channel for the embedded engine. Stdio remains
//! available for native PTY, streaming JSON and ACP. Never accept a user id
//! from a client. An answer can only resume a pending question on this run.
use super::{network, quota, AppContext};
use anyhow::Result;
use axum::extract::ws::Message;
use serde::Deserialize;
use serde_json::{json, Value};
use std::{collections::HashMap, net::Ipv4Addr, sync::Arc, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
    sync::{mpsc, oneshot, Mutex},
    task::{JoinHandle, JoinSet},
    time::timeout,
};
use uuid::Uuid;

type Pending = Arc<Mutex<HashMap<String, oneshot::Sender<String>>>>;
pub(super) struct Bridge {
    pub endpoint: String,
    pending: Pending,
    task: JoinHandle<()>,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Callback {
    Begin {
        tools: Vec<String>,
    },
    Browse {
        operation: network::Action,
        input: String,
        count: usize,
    },
    Question {
        question: String,
        options: Option<Vec<String>>,
    },
}

struct Host {
    ctx: AppContext,
    account: i32,
    secret: String,
    pending: Pending,
    out: Option<mpsc::Sender<Message>>,
    calls: std::sync::atomic::AtomicUsize,
}
impl Drop for Bridge {
    fn drop(&mut self) {
        self.task.abort();
    }
}
impl Bridge {
    pub async fn start(ctx: &AppContext, account: i32, out: mpsc::Sender<Message>) -> Result<Self> {
        Self::open(ctx, account, Some(out)).await
    }
    pub async fn group(ctx: &AppContext, account: i32) -> Result<Self> {
        Self::open(ctx, account, None).await
    }
    async fn open(
        ctx: &AppContext,
        account: i32,
        out: Option<mpsc::Sender<Message>>,
    ) -> Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let pending = Pending::default();
        let secret = Uuid::new_v4().to_string();
        let endpoint = format!("{}:{secret}", listener.local_addr()?.port());
        let host = Arc::new(Host {
            ctx: ctx.clone(),
            account,
            secret,
            pending: pending.clone(),
            out,
            calls: std::sync::atomic::AtomicUsize::new(0),
        });
        let task = tokio::spawn(async move {
            let mut active = JoinSet::new();
            loop {
                tokio::select! {
                    Some(_) = active.join_next(), if !active.is_empty()=>{},
                    conn=listener.accept(), if active.len()<24=>{
                        let Ok((stream,_))=conn else {break};
                        let server=host.clone();
                        active.spawn(async move{let _=server.handle(stream).await;});
                    }
                }
            }
        });
        Ok(Self {
            endpoint,
            pending,
            task,
        })
    }

    pub async fn answer(&self, id: &str, text: String) {
        if let Some(reply) = self.pending.lock().await.remove(id) {
            let _ = reply.send(text);
        }
    }
}

impl Host {
    async fn event(&self, value: Value) -> Result<()> {
        self.out
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("no interactive client"))?
            .send(Message::Text(value.to_string().into()))
            .await?;
        Ok(())
    }

    async fn handle(&self, stream: TcpStream) -> Result<()> {
        let (reader, mut writer) = stream.into_split();
        let mut input = BufReader::new(reader.take(512 * 1024));
        let mut line = String::new();
        timeout(Duration::from_secs(4), input.read_line(&mut line)).await??;
        let body: Value = serde_json::from_str(&line)?;
        if body["token"].as_str() != Some(self.secret.as_str()) {
            return Ok(());
        }
        let reply = match serde_json::from_value::<Callback>(body)? {
            // An IM mention was charged once before starting its process.
            Callback::Begin { tools } if self.out.is_none() => {
                if tools
                    .iter()
                    .all(|t| matches!(t.as_str(), "WebSearch" | "WebFetch"))
                {
                    json!({"result":"ok"})
                } else {
                    json!({"error":"群聊工具列表无效"})
                }
            }
            Callback::Browse {
                operation,
                input,
                count,
            } => {
                let group = self.out.is_none();
                if group
                    && self
                        .calls
                        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
                        >= 4
                {
                    json!({"error":"本次群聊任务已达到网页调用上限"})
                } else {
                    let result = network::browse(&self.ctx, group, operation, &input, count).await;
                    tracing::info!(
                        account = self.account,
                        group,
                        ?operation,
                        success = result.is_ok(),
                        "Claurst browser tool"
                    );
                    match result {
                        Ok(text) => json!({"result":text}),
                        Err(error) => json!({"error":error.to_string()}),
                    }
                }
            }
            Callback::Question { .. } if self.out.is_none() => {
                json!({"error":"群聊不支持交互式工具提问"})
            }
            Callback::Begin { tools } => match quota::reserve(&self.ctx, self.account).await {
                Ok(Some(usage)) => {
                    self.event(json!({"type":"usage","usage":usage,"tools":tools}))
                        .await?;
                    json!({"result":"ok"})
                }
                other => {
                    let error = if other.is_err() {
                        "Claurst 用量校验失败"
                    } else {
                        "今日 Claurst 任务额度已用完"
                    };
                    self.event(json!({"type":"limit","error":error})).await?;
                    json!({"error":error})
                }
            },
            Callback::Question { question, options } => {
                let id = Uuid::new_v4().to_string();
                let (tx, rx) = oneshot::channel();
                self.pending.lock().await.insert(id.clone(), tx);
                self.event(
                    json!({"type":"question","id":id,"question":question,"options":options}),
                )
                .await?;
                let answer = tokio::select! {
                    result=timeout(Duration::from_secs(1800),rx)=>result.ok().and_then(|v|v.ok()),
                    _=input.fill_buf()=>None
                };
                self.pending.lock().await.remove(&id);
                self.event(json!({"type":"answered","id":id})).await?;
                match answer {
                    Some(answer) => json!({"result":answer}),
                    None => json!({"error":"问题已取消或超时"}),
                }
            }
        };
        writer.write_all(format!("{reply}\n").as_bytes()).await?;
        Ok(())
    }
}
