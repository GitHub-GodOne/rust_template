//! Terminal and raw pipe processes follow the socket. Conversations can outlive it.
pub(super) mod background;
use background::Link;
// Pipe mode preserves stdio framing (including ACP); TUI mode uses ConPTY/PTY.
use super::{
    audit, bridge::Bridge, engine, preferences, validate, ApiError, ApiResult, AppContext, Login,
};
use crate::services::child_processes;
use anyhow::{anyhow, bail, Context, Result};
use axum::extract::ws::{Message, WebSocket};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use portable_pty::{native_pty_system, CommandBuilder, MasterPty, PtySize};
use serde::Deserialize;
use serde_json::json;
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    process::Stdio,
    sync::{Arc, LazyLock},
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWriteExt},
    sync::{mpsc, OwnedSemaphorePermit, Semaphore},
    time,
};
use uuid::Uuid;

static SLOTS: LazyLock<Arc<Semaphore>> = LazyLock::new(|| Arc::new(Semaphore::new(8)));

pub(super) fn acquire() -> ApiResult<OwnedSemaphorePermit> {
    SLOTS
        .clone()
        .try_acquire_owned()
        .map_err(|_| ApiError::bad_request("Claurst 运行数量已达上限"))
}

#[derive(Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "snake_case")]
enum Mode {
    Chat,
    Terminal,
    Pipe,
}

#[derive(Deserialize)]
struct Start {
    mode: Mode,
    cwd: PathBuf,
    #[serde(default)]
    args: Vec<String>,
    #[serde(default)]
    input: String,
    #[serde(default)]
    images: Vec<String>,
    #[serde(default)]
    cols: u16,
    #[serde(default)]
    rows: u16,
    #[serde(default)]
    eof: bool,
    #[serde(skip)]
    api_key: Option<String>,
    #[serde(skip)]
    environment: Vec<(&'static str, String)>,
    #[serde(default)]
    live: Option<LiveOptions>,
}

#[derive(Deserialize)]
struct LiveOptions {
    prompt: Option<serde_json::Value>,
    permission: Option<preferences::Permission>,
    effort: Option<preferences::Effort>,
    model: Option<String>,
    allowed: Option<String>,
    denied: Option<String>,
}

const KEY_VAR: &str = "CLAURST_WEB_API_KEY";
const KEY_REF: &str = "{env:CLAURST_WEB_API_KEY}";

impl Start {
    async fn configure(&mut self, ctx: &AppContext, bridge: &Bridge) -> Result<()> {
        self.environment
            .push(("CLAURST_WEB_ENDPOINT", bridge.endpoint.clone()));
        let acp = self.mode == Mode::Pipe && self.args.first().is_some_and(|a| a == "acp");
        if self.mode == Mode::Chat || acp {
            self.environment
                .push(("CLAURST_WEB_QUESTIONS", "1".to_owned()));
        }
        let settings = preferences::settings(ctx)
            .await
            .map_err(|_| anyhow!("读取工作台配置失败"))?;
        let defaults = settings.defaults.unwrap_or_default();
        let mut profile = json!({});
        if acp {
            profile["permission"] = json!(self
                .live
                .as_ref()
                .and_then(|v| v.permission)
                .unwrap_or(defaults.permission));
            profile["effort"] = json!(self
                .live
                .as_ref()
                .and_then(|v| v.effort)
                .unwrap_or(defaults.effort));
        } else if self.mode == Mode::Chat {
            for (name, value) in [
                ("--permission-mode", json!(defaults.permission)),
                ("--effort", json!(defaults.effort)),
            ] {
                if !self
                    .args
                    .iter()
                    .take_while(|a| *a != "--")
                    .any(|a| a.split('=').next() == Some(name))
                {
                    if let Some(v) = value.as_str() {
                        self.args.insert(0, format!("{name}={v}"));
                    }
                }
            }
        }
        let mut model = None;
        if let Some(live) = self.live.as_ref().filter(|_| acp) {
            profile["allowed"] = json!(live.allowed);
            profile["denied"] = json!(live.denied);
            model = live.model.clone();
        }
        // Explicit CLI connections are self-contained. Never pair a saved
        // credential with an endpoint supplied in argv.
        let explicit = self.args.iter().any(|arg| {
            matches!(
                arg.split('=').next(),
                Some("--provider" | "--api-key" | "--api-base")
            )
        });
        if !explicit {
            if let Some(work) = settings.workbench {
                let key =
                    preferences::work_key(ctx, &work).map_err(|_| anyhow!("工作台密钥不可用"))?;
                self.api_key = Some(key);
                profile["api_base"] = json!(work.api_base);
                profile["provider"] = json!(work.provider);
                if !self
                    .args
                    .iter()
                    .any(|a| matches!(a.split('=').next(), Some("--model" | "-m")))
                    && model.is_none()
                {
                    model = Some(work.model);
                }
            }
        }
        profile["model"] = json!(model);
        self.environment
            .push(("CLAURST_WEB_PROFILE", profile.to_string()));
        Ok(())
    }

    // Transform the prompt only after the text-only background journal
    // has been registered. Image bytes stay off command lines and audit logs.
    fn attach_images(&mut self) -> Result<()> {
        if self.images.is_empty() {
            return Ok(());
        }
        if self.mode != Mode::Chat || self.images.len() > 12 {
            bail!("无效的图片附件");
        }
        let mut remaining = 4 * 1024 * 1024_usize;
        let mut blocks = Vec::new();
        for image in self.images.drain(..) {
            let (media, data) = image
                .strip_prefix("data:")
                .and_then(|v| v.split_once(";base64,"))
                .context("无效的图片附件")?;
            if !matches!(
                media,
                "image/png" | "image/jpeg" | "image/webp" | "image/gif"
            ) || data.is_empty()
            {
                bail!("不支持的图片格式");
            }
            let bytes = STANDARD.decode(data).context("无效的图片附件")?;
            remaining = remaining
                .checked_sub(bytes.len())
                .context("每条消息中的图片总大小不能超过 4 MiB")?;
            blocks.push(
                json!({"type":"image","source":{"type":"base64","media_type":media,"data":data}}),
            );
        }
        blocks.push(json!({"type":"text","text":self.input}));
        self.input = serde_json::to_string(&json!({"role":"user","content":blocks}))?;
        self.input.push('\n');
        self.args
            .splice(0..0, ["--input-format", "stream-json"].map(String::from));
        Ok(())
    }

    fn prepare(&mut self) -> Result<()> {
        if self.cwd.as_os_str().is_empty() {
            self.cwd = std::env::current_dir()?
        }
        if !self.cwd.is_dir() {
            bail!("工作目录不存在或不可访问")
        }
        if self.args.len() > 512
            || self
                .args
                .iter()
                .any(|a| a.contains('\0') || a.len() > 128 * 1024)
        {
            bail!("无效的 Claurst 参数")
        }
        // Claurst resolves {env:...} itself. Avoid publishing temporary UI keys
        // in process listings. Leave positional arguments after -- untouched.
        for index in 0..self.args.len() {
            let arg = &self.args[index];
            if arg == "--" {
                break;
            }
            if arg == "--api-key" {
                if let Some(value) = self.args.get_mut(index + 1) {
                    self.api_key = Some(std::mem::replace(value, KEY_REF.to_owned()));
                }
                break;
            }
            if let Some(value) = arg.strip_prefix("--api-key=") {
                self.api_key = Some(value.to_owned());
                self.args[index] = format!("--api-key={KEY_REF}");
                break;
            }
        }
        if self.mode == Mode::Chat {
            if self.input.trim().is_empty() {
                bail!("请输入消息")
            }
            self.args.splice(
                0..0,
                ["--print", "--output-format", "stream-json"].map(String::from),
            );
            self.eof = true;
        }
        Ok(())
    }
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Control {
    Stop,
    Eof,
    Resize { cols: u16, rows: u16 },
    Submit { text: String },
    Answer { id: String, text: String },
}

fn size(cols: u16, rows: u16) -> PtySize {
    PtySize {
        cols: cols.clamp(20, 500),
        rows: rows.clamp(5, 200),
        pixel_width: 0,
        pixel_height: 0,
    }
}

type Writer = mpsc::Sender<Vec<u8>>;
type Output = mpsc::Sender<Message>;

struct Console {
    child: Box<dyn portable_pty::Child + Send + Sync>,
    _track: child_processes::Tracked,
    master: Box<dyn MasterPty + Send>,
}

impl Drop for Console {
    fn drop(&mut self) {
        if self.child.try_wait().ok().flatten().is_none() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

enum Process {
    Tui(Console),
    Pipe(tokio::process::Child, child_processes::Tracked),
}

impl Process {
    fn poll(&mut self) -> Result<Option<u32>> {
        match self {
            Self::Tui(c) => Ok(c.child.try_wait()?.map(|s| s.exit_code())),
            Self::Pipe(c, _tracked) => Ok(c
                .try_wait()?
                .map(|s| s.code().and_then(|n| u32::try_from(n).ok()).unwrap_or(1))),
        }
    }

    async fn stop(&mut self) {
        if self.poll().ok().flatten().is_some() {
            return;
        }
        let pid = match self {
            Self::Tui(c) => c.child.process_id(),
            Self::Pipe(c, _) => c.id(),
        };
        if let Some(pid) = pid {
            let _ = child_processes::kill_tree(pid).await;
        }
        match self {
            Self::Tui(c) => {
                let _ = c.child.kill();
            }
            Self::Pipe(c, _) => {
                let _ = c.kill().await;
            }
        }
    }
}

fn console(
    engine: &engine::Engine,
    home: &Path,
    start: &Start,
    out: Output,
) -> Result<(Process, Writer)> {
    let pair = native_pty_system().openpty(size(start.cols, start.rows))?;
    let mut cmd = CommandBuilder::new(&engine.exe);
    cmd.env_clear();
    for (key, value) in engine::environment(home) {
        cmd.env(key, value);
    }
    if let Some(key) = &start.api_key {
        cmd.env(KEY_VAR, key);
    }
    for (key, value) in &start.environment {
        cmd.env(*key, value);
    }
    cmd.cwd(&start.cwd);
    cmd.args(&start.args);
    let mut reader = pair.master.try_clone_reader()?;
    let mut writer = pair.master.take_writer()?;
    let child = pair.slave.spawn_command(cmd)?;
    drop(pair.slave);
    let console = Console {
        _track: child_processes::track_terminal(child.as_ref()),
        child,
        master: pair.master,
    };
    let (tx, mut input) = mpsc::channel::<Vec<u8>>(32);
    std::thread::Builder::new()
        .name("claurst-pty-read".into())
        .spawn(move || {
            let mut buf = [0; 16384];
            while let Ok(n) = reader.read(&mut buf) {
                if n == 0
                    || out
                        .blocking_send(Message::Binary(buf[..n].to_vec().into()))
                        .is_err()
                {
                    break;
                }
            }
        })?;
    std::thread::Builder::new()
        .name("claurst-pty-write".into())
        .spawn(move || {
            while let Some(data) = input.blocking_recv() {
                if writer
                    .write_all(&data)
                    .and_then(|()| writer.flush())
                    .is_err()
                {
                    break;
                }
            }
        })?;
    Ok((Process::Tui(console), tx))
}

async fn forward(mut stream: impl AsyncRead + Unpin, out: Output, diagnostic: bool) {
    let mut buf = [0; 16384];
    while let Ok(n) = stream.read(&mut buf).await {
        if n == 0 {
            break;
        }
        let msg = if diagnostic {
            Message::Text(
                json!({"type":"stderr","text":String::from_utf8_lossy(&buf[..n])})
                    .to_string()
                    .into(),
            )
        } else {
            Message::Binary(buf[..n].to_vec().into())
        };
        if out.send(msg).await.is_err() {
            break;
        }
    }
}

fn pipe(
    engine: &engine::Engine,
    home: &Path,
    start: &Start,
    out: Output,
) -> Result<(Process, Writer)> {
    let mut cmd = engine::command(engine, home, &start.cwd);
    if let Some(key) = &start.api_key {
        cmd.env(KEY_VAR, key);
    }
    for (key, value) in &start.environment {
        cmd.env(*key, value);
    }
    let mut child = cmd
        .args(&start.args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let track = child_processes::track(&child);
    let mut stdin = child.stdin.take().context("stdin")?;
    let stdout = child.stdout.take().context("stdout")?;
    let stderr = child.stderr.take().context("stderr")?;
    tokio::spawn(forward(stdout, out.clone(), false));
    tokio::spawn(forward(stderr, out, true));
    let (tx, mut input) = mpsc::channel::<Vec<u8>>(32);
    tokio::spawn(async move {
        while let Some(data) = input.recv().await {
            if stdin.write_all(&data).await.is_err() {
                break;
            }
        }
        let _ = stdin.shutdown().await;
    });
    Ok((Process::Pipe(child, track), tx))
}

async fn send(socket: &mut WebSocket, message: Message) -> Result<()> {
    time::timeout(Duration::from_secs(15), socket.send(message)).await??;
    Ok(())
}

async fn interact(
    socket: &mut Link,
    ctx: &AppContext,
    login: &Login,
    run: &str,
    child: &mut Process,
    input: Writer,
    mut output: mpsc::Receiver<Message>,
    start: Start,
    bridge: Bridge,
) -> Result<u32> {
    socket.begin(&input).await?;
    let mut input = Some(input);
    if !start.input.is_empty() {
        input
            .as_ref()
            .context("stdin")?
            .try_send(start.input.into_bytes())
            .map_err(|_| anyhow!("输入已关闭"))?;
    }
    if start.eof {
        input.take();
    }
    socket
        .emit(background::event(json!({"type":"ready","reference":run})))
        .await?;
    let mut heartbeat = time::interval(Duration::from_secs(20));
    let mut poll = time::interval(Duration::from_millis(120));
    let mut output_closed = false;

    loop {
        tokio::select! {
            _ = heartbeat.tick() => {
                socket.check()?;
                validate(ctx, login).await.map_err(|_| anyhow!("登录已过期或权限已撤销"))?;
                socket.emit(Message::Ping(Vec::new().into())).await?;
            }
            _ = poll.tick() => {
                if let Some(code) = child.poll()? {
                    input.take();
                    drop(bridge);
                    // Flush the final JSON result even when the child exits before its reader.
                    while let Ok(Some(frame)) = time::timeout(Duration::from_secs(1), output.recv()).await {
                        socket.output(frame,input.as_ref()).await?;
                    }
                    return Ok(code);
                }
            }
            frame = output.recv(), if !output_closed => {
                if let Some(frame) = frame {
                    socket.output(frame,input.as_ref()).await?;
                } else {
                    output_closed = true;
                }
            }
            frame = socket.recv() => match Some(frame?) {
                None | Some(Message::Close(_)) => return Ok(130),
                Some(Message::Pong(_)) => {validate(ctx,login).await.map_err(|_|anyhow!("登录已过期或权限已撤销"))?; socket.reconnect().await;},
                Some(Message::Binary(bytes)) => {
                    if let Some(tx) = &input {
                        socket.client_input(&bytes);
                        tx.try_send(bytes.to_vec())
                            .map_err(|_| anyhow!("输入缓冲已满或进程已结束"))?;
                    }
                }
                Some(Message::Text(text)) => match serde_json::from_str::<Control>(&text)? {
                    Control::Answer{id,text}=>{
                        if text.len()>65536 {bail!("回答过长");}
                        socket.note(json!({"type":"turn","text":text}));
                        bridge.answer(&id,text).await;
                    }
                    Control::Stop => return Ok(130),
                    Control::Eof => { input.take(); }
                    Control::Submit { text } => {
                        if !matches!(child, Process::Tui(_)) || text.contains(['\r', '\n', '\0']) {
                            bail!("终端输入应为单行文本");
                        }
                        let tx = input.as_ref().context("终端输入已关闭")?;
                        if !text.is_empty() {
                            tx.try_send(text.into_bytes()).map_err(|_| anyhow!("输入缓冲已满"))?;
                            // Claurst drains bursts of key events as a paste. Keep Enter
                            // separate on the PTY side even on a slow WebSocket link.
                            time::sleep(Duration::from_millis(150)).await;
                        }
                        tx.try_send(vec![b'\r']).map_err(|_| anyhow!("终端输入已关闭"))?;
                    }
                    Control::Resize { cols, rows } => {
                        if let Process::Tui(c) = child {
                            c.master.resize(size(cols, rows))?;
                        }
                    }
                },
                Some(Message::Ping(_)) => {}
            }
        }
    }
}

async fn run(
    socket: &mut Link,
    ctx: &AppContext,
    login: &Login,
    id: &str,
    mut start: Start,
) -> Result<u32> {
    let (directories, selected) = super::preferences::workspace(ctx, login.pid)
        .await
        .map_err(|_| anyhow!("读取工作目录失败"))?;
    if start.cwd.as_os_str().is_empty() {
        start.cwd = selected.into();
    }
    if !directories.iter().any(|d| Path::new(&d.path) == start.cwd) {
        bail!("工作目录配置已更改，请重新选择");
    }
    start.prepare()?;
    if start.mode == Mode::Chat
        || (start.mode == Mode::Pipe
            && start.args == ["acp"]
            && start
                .live
                .as_ref()
                .is_some_and(|live| live.prompt.is_some()))
    {
        socket.register(id, login.pid, &mut start)?;
    }
    start.attach_images()?;
    let home = engine::profile(login.pid).map_err(|_| anyhow!("个人配置目录不可用"))?;
    let engine = engine::executable()
        .await
        .map_err(|_| anyhow!("无法加载内嵌 Claurst"))?;
    validate(ctx, login)
        .await
        .map_err(|_| anyhow!("身份验证失败"))?;
    let (out, output) = mpsc::channel(64);
    engine::tools(&home)
        .await
        .map_err(|_| anyhow!("Claurst 引擎不兼容，请重新编译"))?;
    let bridge = Bridge::start(ctx, login.user_id, out.clone()).await?;
    start.configure(ctx, &bridge).await?;
    let (mut child, writer) = match start.mode {
        Mode::Terminal => console(&engine, &home, &start, out),
        Mode::Chat | Mode::Pipe => pipe(&engine, &home, &start, out),
    }
    .context("无法启动 Claurst，请检查服务目录的执行权限")?;
    audit(
        ctx,
        login.user_id,
        id,
        "start",
        &format!("Claurst {:?}", start.mode),
        false,
    )
    .await;
    let result = interact(
        socket, ctx, login, id, &mut child, writer, output, start, bridge,
    )
    .await;
    child.stop().await;
    result
}

pub(super) async fn serve(mut socket: WebSocket, ctx: AppContext, login: Login) {
    let Ok(Some(Ok(Message::Text(raw)))) =
        time::timeout(Duration::from_secs(20), socket.recv()).await
    else {
        return;
    };
    let Ok(frame) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return;
    };
    if validate(&ctx, &login).await.is_err() {
        return;
    }
    if let Some(id) = frame.get("resume").and_then(serde_json::Value::as_str) {
        if let Some(mut rejected) = background::attach(login.pid, id, socket) {
            let _ = send(
                &mut rejected,
                background::event(json!({"type":"exit","code":1,"error":"对话已结束或不可访问"})),
            )
            .await;
        }
        return;
    }
    let id = Uuid::new_v4().to_string();
    let mut link = Link::new(socket);
    let result: Result<u32> = async {
        let start: Start = serde_json::from_value(frame).context("启动参数错误")?;
        let _slot = acquire().map_err(|_| anyhow!("Claurst 运行数量已达上限"))?;
        run(&mut link, &ctx, &login, &id, start).await
    }
    .await;
    let code = result.as_ref().copied().unwrap_or(1);
    let error = result.err().map(|e| e.to_string());
    audit(
        &ctx,
        login.user_id,
        &id,
        "exit",
        &format!("Claurst exit {code}"),
        code != 0 && code != 130,
    )
    .await;
    link.finish(background::event(
        json!({"type":"exit","code":code,"error":error,"reference":id}),
    ))
    .await;
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn temporary_keys_are_not_part_of_the_launched_argv() {
        for args in [
            json!(["--api-key", "temporary"]),
            json!(["--api-key=temporary"]),
        ] {
            let mut start: Start =
                serde_json::from_value(json!({"mode":"terminal","cwd":"","args":args})).unwrap();
            start.prepare().unwrap();
            assert_eq!(start.api_key.as_deref(), Some("temporary"));
            assert!(!start.args.join(" ").contains("temporary"));
            assert!(start.args.join(" ").contains(KEY_REF));
        }
    }

    #[test]
    fn image_turn_uses_json_stdin_without_leaking_data_to_argv() {
        let mut task:Start=serde_json::from_value(json!({"mode":"chat","cwd":"","input":"explain","images":["data:image/png;base64,YWJj"]})).unwrap();
        task.prepare().unwrap();
        task.attach_images().unwrap();
        let body: serde_json::Value = serde_json::from_str(&task.input).unwrap();
        assert_eq!(body["content"][0]["source"]["data"], "YWJj");
        assert_eq!(body["content"][1]["text"], "explain");
        assert!(!task.args.join(" ").contains("YWJj"));
    }

    #[test]
    fn image_input_rejects_unsupported_and_oversized_payloads() {
        let mut task: Start = serde_json::from_value(json!({
            "mode":"chat", "cwd":"", "input":"explain"
        }))
        .unwrap();
        for bad in [
            "file:///local",
            "data:image/svg+xml;base64,YWJj",
            "data:image/png;base64,?",
        ] {
            task.images = vec![bad.to_owned()];
            assert!(task.attach_images().is_err());
        }
        task.images = vec!["data:image/png;base64,YWJj".to_owned(); 13];
        assert!(task.attach_images().is_err());
        task.images = vec![
            format!(
                "data:image/png;base64,{}",
                STANDARD.encode(vec![0; 2 * 1024 * 1024 + 1])
            );
            2
        ];
        assert!(task.attach_images().is_err());
    }

    #[test]
    fn prompts_are_data_and_never_command_arguments() {
        let mut s: Start = serde_json::from_value(
            json!({"mode":"chat","cwd":"","input":"--model hello\nquoted string"}),
        )
        .unwrap();
        s.prepare().unwrap();
        assert_eq!(s.args, ["--print", "--output-format", "stream-json"]);
        assert!(s.eof);
        assert_eq!(size(0, 999).rows, 200);
    }
}
