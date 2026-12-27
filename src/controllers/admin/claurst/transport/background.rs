//! One task owns a conversation and its child. A browser is a replaceable viewer.
//! The registry holds routing information only. Never persist launch argv or API keys.
use super::{send, Message, Start, WebSocket, Writer};
use anyhow::{anyhow, bail, ensure, Context, Result};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, VecDeque},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, LazyLock, Mutex,
    },
    time::{Duration, Instant},
};
use tokio::sync::{mpsc, Semaphore};
use uuid::Uuid;

const DISCONNECTED: Duration = Duration::from_secs(30 * 60);
const MAX_HISTORY: usize = 8 * 1024 * 1024;
static RUNS: LazyLock<Mutex<HashMap<String, Entry>>> = LazyLock::new(Mutex::default);
static COMPLETED: Semaphore = Semaphore::const_new(8);

#[derive(Default)]
struct Status {
    connected: AtomicBool,
    done: AtomicBool,
    waiting: AtomicBool,
}
struct Entry {
    owner: Uuid,
    created: Instant,
    mode: &'static str,
    title: String,
    cwd: String,
    session: Option<String>,
    status: Arc<Status>,
    viewer: mpsc::Sender<WebSocket>,
}
impl Entry {
    fn visible_to(&self, owner: Uuid) -> bool {
        self.owner == owner && !self.viewer.is_closed()
    }
}
pub(in crate::controllers::admin::claurst) fn list(owner: Uuid) -> Vec<Value> {
    let Ok(runs) = RUNS.lock() else {
        return Vec::new();
    };
    let mut entries = runs
        .iter()
        .filter(|(_, e)| e.visible_to(owner))
        .collect::<Vec<_>>();
    entries.sort_by_key(|(_, e)| std::cmp::Reverse(e.created));
    entries
        .into_iter()
        .map(|(id, e)| {
            json!({
                "id":id,"mode":e.mode,"title":e.title,"cwd":e.cwd,"session":e.session,
                "connected":e.status.connected.load(Ordering::Relaxed),
                "done":e.status.done.load(Ordering::Relaxed),
                "waiting":e.status.waiting.load(Ordering::Relaxed)
            })
        })
        .collect()
}

pub(super) fn attach(owner: Uuid, id: &str, socket: WebSocket) -> Option<WebSocket> {
    if let Ok(runs) = RUNS.lock() {
        if let Some(entry) = runs.get(id).filter(|e| e.visible_to(owner)) {
            return entry
                .viewer
                .try_send(socket)
                .err()
                .map(|err| err.into_inner());
        }
    }
    Some(socket)
}

pub(super) fn event(data: Value) -> Message {
    Message::Text(data.to_string().into())
}

#[derive(Default)]
struct Journal {
    frames: VecDeque<Message>,
    size: usize,
    truncated: bool,
}
fn bytes(frame: &Message) -> usize {
    match frame {
        Message::Text(value) => value.len(),
        Message::Binary(data) => data.len(),
        _ => 0,
    }
}
impl Journal {
    fn append(&mut self, frame: Message) {
        self.size += bytes(&frame);
        self.frames.push_back(frame);
        while self.size > MAX_HISTORY || self.frames.len() > 20000 {
            let Some(old) = self.frames.pop_front() else {
                break;
            };
            self.size -= bytes(&old);
            self.truncated = true;
        }
    }
}

struct Registration {
    id: String,
    accept: mpsc::Receiver<WebSocket>,
    status: Arc<Status>,
    intro: Message,
    acp_session: Option<String>,
    journal: Journal,
}
impl Drop for Registration {
    fn drop(&mut self) {
        if let Ok(mut runs) = RUNS.lock() {
            runs.remove(&self.id);
        }
    }
}

pub(super) struct Link {
    socket: Option<WebSocket>,
    pending: Option<WebSocket>,
    registration: Option<Registration>,
    last: Instant,
    acp: Option<Handshake>,
    partial: Vec<u8>,
}
enum Handshake {
    Initialize(String, Value),
    Session(Value),
}

impl Link {
    pub fn new(socket: WebSocket) -> Self {
        Self {
            socket: Some(socket),
            pending: None,
            registration: None,
            last: Instant::now(),
            acp: None,
            partial: Vec::new(),
        }
    }
    pub fn register(&mut self, id: &str, owner: Uuid, start: &mut Start) -> Result<()> {
        let (viewer, accept) = mpsc::channel(1);
        let status = Arc::new(Status::default());
        status.connected.store(true, Ordering::Relaxed);
        let cwd = start.cwd.to_string_lossy().into_owned();
        let (mode, prompt) = if start.mode == super::Mode::Chat {
            ("chat", start.input.clone())
        } else {
            let parts = start
                .live
                .as_mut()
                .and_then(|o| o.prompt.take())
                .context("缺少实时协作消息")?;
            ensure!(parts.is_array(), "无效的协作消息");
            let text = prompt_text(&parts);
            self.acp = Some(Handshake::Initialize(cwd.clone(), parts));
            ("live", text)
        };
        let session = start
            .args
            .windows(2)
            .find(|w| w[0] == "--session-id")
            .map(|w| w[1].clone());
        let intro =
            event(json!({"type":"restoring","reference":id,"text":prompt,"session":session}));
        let title = prompt.chars().take(54).collect();
        let entry = Entry {
            owner,
            mode,
            cwd,
            session,
            status: status.clone(),
            created: Instant::now(),
            title,
            viewer,
        };
        RUNS.lock()
            .map_err(|_| anyhow!("无法登记对话"))?
            .insert(id.to_owned(), entry);
        self.registration = Some(Registration {
            id: id.to_owned(),
            accept,
            status,
            intro,
            acp_session: None,
            journal: Journal::default(),
        });
        Ok(())
    }
    pub async fn begin(&mut self, tx: &Writer) -> Result<()> {
        if self.acp.is_some() {
            rpc(tx,json!({"id":1,"method":"initialize","params":{"protocolVersion":1,"clientCapabilities":{},"clientInfo":{"name":"claurst-web","version":"1"}}})).await?;
        }
        Ok(())
    }
    pub fn connected(&self) -> bool {
        self.socket.is_some()
    }
    pub fn check(&mut self) -> Result<()> {
        if self.connected() && self.last.elapsed() > Duration::from_secs(75) {
            self.detach()?;
        } else if !self.connected() && self.last.elapsed() > DISCONNECTED {
            bail!("后台对话等待重连超时")
        }
        Ok(())
    }
    fn detach(&mut self) -> Result<()> {
        let r = self.registration.as_ref().context("浏览器已断开")?;
        self.socket = None;
        self.last = Instant::now();
        r.status.connected.store(false, Ordering::Relaxed);
        Ok(())
    }
    pub fn note(&mut self, data: Value) {
        if let Some(r) = &mut self.registration {
            r.journal.append(event(data));
        }
    }
    pub fn client_input(&mut self, bytes: &[u8]) {
        let Some(r) = &self.registration else { return };
        let Ok(data) = serde_json::from_slice::<Value>(bytes) else {
            return;
        };
        if data["method"] == "session/prompt" {
            self.note(json!({"type":"turn","rpcId":data["id"],"text":prompt_text(&data["params"]["prompt"])}));
        } else if data.pointer("/result/outcome").is_some() {
            r.status.waiting.store(false, Ordering::Relaxed);
            self.note(json!({"type":"decided","rpcId":data["id"]}));
        }
    }

    // Keep application frames intact for replay. The server completes the ACP handshake
    // even if the first viewer disappears before the engine becomes ready.
    pub async fn output(&mut self, msg: Message, tx: Option<&Writer>) -> Result<()> {
        if self.registration.is_none() {
            return self.emit(msg).await;
        }
        let Message::Binary(bytes) = msg else {
            if let Message::Text(ref raw) = msg {
                if let Ok(v) = serde_json::from_str::<Value>(raw) {
                    if matches!(v["type"].as_str(), Some("question" | "answered")) {
                        if let Some(r) = &self.registration {
                            r.status
                                .waiting
                                .store(v["type"] == "question", Ordering::Relaxed);
                        }
                    }
                }
            }
            return self.emit(msg).await;
        };
        for chunk in bytes.split_inclusive(|b| *b == b'\n') {
            self.partial.extend_from_slice(chunk);
            ensure!(self.partial.len() <= 16 * 1024 * 1024, "对话输出过长");
            if !chunk.ends_with(b"\n") {
                continue;
            }
            let line = std::mem::take(&mut self.partial);
            if let Ok(v) = serde_json::from_slice::<Value>(&line) {
                if v["method"] == "session/request_permission" {
                    if let Some(r) = &self.registration {
                        r.status.waiting.store(true, Ordering::Relaxed);
                    }
                }
                if v.get("method").is_none() && v.get("result").is_some() {
                    if let Some(step) = self.acp.take() {
                        let tx = tx.context("协作输入已关闭")?;
                        match step {
                            Handshake::Initialize(cwd, parts) if v["id"] == 1 => {
                                rpc(tx,json!({"id":2,"method":"session/new","params":{"cwd":cwd,"mcpServers":[]}})).await?;
                                self.acp = Some(Handshake::Session(parts));
                            }
                            Handshake::Session(parts) if v["id"] == 2 => {
                                let sid = v["result"]["sessionId"]
                                    .as_str()
                                    .context("协作会话未建立")?;
                                if let Some(r) = &mut self.registration {
                                    r.acp_session = Some(sid.to_owned());
                                }
                                rpc(tx,json!({"id":3,"method":"session/prompt","params":{"sessionId":sid,"prompt":parts}})).await?;
                            }
                            pending => self.acp = Some(pending),
                        }
                    }
                }
            }
            self.emit(Message::Binary(line.into())).await?;
        }
        Ok(())
    }
    pub async fn emit(&mut self, msg: Message) -> Result<()> {
        if let Some(r) = &mut self.registration {
            if matches!(msg, Message::Text(_) | Message::Binary(_)) {
                r.journal.append(msg.clone());
            }
        }
        if let Some(ws) = self.socket.as_mut() {
            if send(ws, msg).await.is_err() {
                self.detach()?;
            }
        }
        Ok(())
    }
    async fn restore(&mut self, mut ws: WebSocket) -> Result<()> {
        let r = self.registration.as_ref().context("对话已结束")?;
        if let Some(mut previous) = self.socket.take() {
            let _ = send(&mut previous, event(json!({"type":"replaced"}))).await;
        }
        r.status.connected.store(false, Ordering::Relaxed);
        self.last = Instant::now();
        send(&mut ws, r.intro.clone()).await?;
        if r.journal.truncated {
            // The initial ready and session/new frames can fall outside the
            // rolling history. Restore the parser without starting a new turn.
            send(&mut ws, event(json!({"type":"ready","reference":r.id}))).await?;
            if let Some(sid) = &r.acp_session {
                let reply = json!({"jsonrpc":"2.0","id":2,"result":{"sessionId":sid}});
                send(
                    &mut ws,
                    Message::Binary(format!("{reply}\n").into_bytes().into()),
                )
                .await?;
            }
            send(&mut ws, event(json!({"type":"truncated"}))).await?;
        }
        for frame in &r.journal.frames {
            send(&mut ws, frame.clone()).await?;
        }
        self.socket = Some(ws);
        r.status.connected.store(true, Ordering::Relaxed);
        Ok(())
    }
    pub async fn reconnect(&mut self) {
        if let Some(ws) = self.pending.take() {
            let _ = self.restore(ws).await;
        }
    }
    pub async fn recv(&mut self) -> Result<Message> {
        loop {
            tokio::select! {
                biased;
                next=async{
                    match &mut self.registration{Some(r)=>r.accept.recv().await,None=>std::future::pending().await}
                }=>{
                    if let Some(ws)=next{
                        self.pending=Some(ws);
                        return Ok(Message::Pong(Default::default()));
                    }
                }
                next=async{
                    match &mut self.socket{Some(s)=>s.recv().await,None=>std::future::pending().await}
                }=>match next{
                    Some(Ok(Message::Pong(_)))=>self.last=Instant::now(),
                    Some(Ok(Message::Close(_)))|None|Some(Err(_))=>{
                        if self.registration.is_none(){return Ok(Message::Close(None));}
                        self.detach()?;
                    }
                    Some(Ok(msg))=>return Ok(msg),
                }
            }
        }
    }
    pub async fn finish(mut self, exit: Message) {
        if !self.partial.is_empty() {
            let bytes = std::mem::take(&mut self.partial);
            let _ = self.emit(Message::Binary(bytes.into())).await;
        }
        let _ = self.emit(exit).await;
        if !self.connected() {
            if let Some(r) = &mut self.registration {
                r.status.done.store(true, Ordering::Relaxed);
                r.status.waiting.store(false, Ordering::Relaxed);
                if let Ok(_space) = COMPLETED.try_acquire() {
                    if let Ok(Some(ws)) = tokio::time::timeout(DISCONNECTED, r.accept.recv()).await
                    {
                        let _ = self.restore(ws).await;
                    }
                }
            }
        }
        if let Some(mut socket) = self.socket {
            let _ = socket.send(Message::Close(None)).await;
        }
    }
}

fn prompt_text(parts: &Value) -> String {
    parts
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| p["text"].as_str())
        .collect::<Vec<_>>()
        .join("\n")
}
async fn rpc(tx: &Writer, mut body: Value) -> Result<()> {
    body["jsonrpc"] = json!("2.0");
    tx.send(format!("{body}\n").into_bytes())
        .await
        .context("协作输入已关闭")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replay_is_bounded_and_drops_whole_frames() {
        let mut log = Journal::default();
        log.append(event(json!({"type":"ready"})));
        log.append(Message::Binary(vec![0; MAX_HISTORY].into()));
        assert!(log.truncated);
        assert_eq!(log.frames.len(), 1);
        assert_eq!(log.size, MAX_HISTORY);
    }
    #[test]
    fn detached_tasks_belong_to_one_account() {
        let (viewer, _rx) = mpsc::channel(1);
        let owner = Uuid::new_v4();
        let e = Entry {
            owner,
            created: Instant::now(),
            mode: "chat",
            title: "test".into(),
            cwd: String::new(),
            session: None,
            status: Arc::default(),
            viewer,
        };
        assert!(e.visible_to(owner));
        assert!(!e.visible_to(Uuid::new_v4()));
    }
}
