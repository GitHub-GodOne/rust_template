//! Window-only graphical transport. Both native implementations accept only
//! browser-owned windows. Neither uses global keyboard or cursor injection.
use super::{
    input::{Action, Button},
    notify,
    process::Browser,
    send, web_url, Input, IDLE,
};
use anyhow::{ensure, Context, Result};
use axum::extract::ws::{Message, WebSocket};
use serde_json::json;
use std::time::Duration;
use tokio::time::{interval, timeout, Instant, MissedTickBehavior};

#[repr(C)]
#[derive(Default, Clone, Copy)]
pub(super) struct Window {
    pid: u32,
    window: usize,
    width: i32,
    height: i32,
}
// ABI shared with native/window.h. WebSocket input is decoded into this allowlist.
#[repr(i32)]
#[derive(Default)]
enum Kind {
    #[default]
    Move = 1,
    Press,
    Release,
    Scroll,
    KeyDown,
    KeyUp,
    Text,
    Address,
    CloseBrowser,
}
#[repr(C)]
#[derive(Default)]
struct Event {
    kind: Kind,
    x: i32,
    y: i32,
    dx: i32,
    dy: i32,
    key: i32,
    flags: i32,
    buttons: i32,
    clicks: i32,
}
unsafe extern "C" {
    fn rb_frame(target: *mut Window, buffer: *mut u8, capacity: i32) -> i32;
    fn rb_input(target: *const Window, event: *const Event, text: *const u16, length: i32) -> i32;
}
const CAPACITY: i32 = 4 * 1024 * 1024;

async fn capture(pid: u32, mut bytes: Vec<u8>) -> Result<(Window, Vec<u8>)> {
    timeout(
        Duration::from_secs(4),
        tokio::task::spawn_blocking(move || {
            let mut w = Window {
                pid,
                ..Window::default()
            };
            bytes.clear();
            bytes.reserve(CAPACITY as usize);
            // SAFETY: rb_frame writes at most capacity bytes synchronously and never retains pointers.
            let size = unsafe { rb_frame(&raw mut w, bytes.as_mut_ptr(), CAPACITY) };
            ensure!(
                (0..=CAPACITY).contains(&size),
                "native window access denied"
            );
            // SAFETY: a positive count is the number of JPEG bytes initialized by rb_frame.
            unsafe { bytes.set_len(size as usize) };
            Ok((w, bytes))
        }),
    )
    .await??
}

impl Window {
    pub(super) async fn wait(browser: &mut Browser) -> Result<Self> {
        timeout(Duration::from_secs(20), async {
            let mut bytes = Vec::new();
            loop {
                browser.check_startup().await?;
                let pid = browser.window_pid().context("missing browser pid")?;
                let (window, frame) = capture(pid, bytes).await?;
                if !frame.is_empty() {
                    // The first paint can precede Chromium assigning address bar focus.
                    tokio::time::sleep(Duration::from_millis(650)).await;
                    return Ok(window);
                }
                bytes = frame;
                tokio::time::sleep(Duration::from_millis(120)).await;
            }
        })
        .await?
    }
    fn post(&self, mut event: Event, text: &str) -> Result<()> {
        event.x = event.x.clamp(0, self.width - 1);
        event.y = event.y.clamp(0, self.height - 1);
        let data: Vec<u16> = text.encode_utf16().collect();
        let length = i32::try_from(data.len())?;
        // SAFETY: the platform validates the captured window's PID again before posting.
        // All pointers remain valid for this synchronous call.
        let sent = unsafe { rb_input(self, &raw const event, data.as_ptr(), length) };
        ensure!(sent != 0, "browser window unavailable");
        Ok(())
    }

    pub(super) fn close(self) {
        let _ = self.post(
            Event {
                kind: Kind::CloseBrowser,
                ..Default::default()
            },
            "",
        );
    }

    fn input(&self, input: Input) -> Result<()> {
        let mut e = Event::default();
        match input {
            Input::Navigate { url } => {
                let url = web_url(&url).context("invalid address")?;
                e.kind = Kind::Address;
                return self.post(e, &url);
            }
            Input::Text { text } if text.len() <= 32768 => {
                e.kind = Kind::Text;
                return self.post(e, &text);
            }
            Input::Key {
                which,
                modifiers,
                down,
                ..
            } if matches!(which,8|9|13|27|33..=40|45|46|48..=57|65..=90|112..=123) => {
                e.kind = if down { Kind::KeyDown } else { Kind::KeyUp };
                e.key = which.into();
                e.flags = (modifiers & 15).into();
            }
            Input::Pointer {
                action,
                x,
                y,
                button,
                buttons,
                clicks,
                modifiers,
            } => {
                e.kind = match action {
                    Action::Move => Kind::Move,
                    Action::Down => Kind::Press,
                    Action::Up => Kind::Release,
                };
                e.key = match button {
                    Button::Right => 2,
                    Button::Middle => 1,
                    _ => 0,
                };
                e.x = x as i32;
                e.y = y as i32;
                e.buttons = buttons.into();
                e.clicks = clicks.min(3).into();
                e.flags = (modifiers & 15).into();
            }
            Input::Wheel {
                x,
                y,
                dx,
                dy,
                modifiers,
            } => {
                e.kind = Kind::Scroll;
                e.x = x as i32;
                e.y = y as i32;
                e.dx = dx.clamp(-4096., 4096.) as i32;
                e.dy = dy.clamp(-4096., 4096.) as i32;
                e.flags = (modifiers & 15).into();
            }
            _ => return Ok(()),
        }
        self.post(e, "")
    }

    pub(super) async fn attach(
        &mut self,
        client: &mut WebSocket,
        browser: &mut Browser,
        activity: impl Fn(),
        mut fresh: bool,
    ) -> Result<()> {
        let mut frames = interval(Duration::from_millis(85));
        frames.set_missed_tick_behavior(MissedTickBehavior::Skip);
        let mut heartbeat = interval(Duration::from_secs(20));
        let mut last_input = Instant::now();
        let mut last_seen = last_input;
        let mut last_frame = last_input;
        let mut previous = Vec::new();
        let mut spare = Vec::new();
        let mut paused = false;
        let mut ready = false;
        loop {
            tokio::select! {
                _ = frames.tick(), if !paused => {
                    browser.check_startup().await?;
                    let (window, frame) = capture(self.pid, spare).await?;
                    if frame.is_empty() {
                        ensure!(last_frame.elapsed() < Duration::from_secs(12), "window hidden");
                        spare = frame;
                        continue;
                    }
                    last_frame = Instant::now();
                    *self = window;
                    if !ready {
                        notify(client, json!({"type":"window"})).await?;
                        ready = true;
                    }
                    // Back-pressure the capture loop and avoid re-sending static pages.
                    if previous != frame {
                        send(client, Message::Binary(frame.clone().into())).await?;
                        spare = previous;
                        previous = frame;
                    } else {
                        spare = frame;
                    }
                }
                msg = client.recv() => {
                    last_seen = Instant::now();
                    match msg.transpose()? {
                        Some(Message::Text(text)) if ready => {
                            match serde_json::from_str::<Input>(&text)? {
                                Input::Pause => paused = true,
                                Input::Resume => {
                                    paused = false;
                                    last_frame = Instant::now();
                                    previous.clear();
                                }
                                Input::Viewport { .. } => {}
                                // Never type an initial URL into a restored page.
                                Input::Navigate { .. } if !fresh => {}
                                input if !paused => {
                                    fresh = false;
                                    browser.check_startup().await?;
                                    self.input(input)?;
                                    last_input = Instant::now();
                                    activity();
                                }
                                _ => {}
                            }
                        }
                        None | Some(Message::Close(_)) => return Ok(()),
                        _ => {}
                    }
                }
                _ = heartbeat.tick() => {
                    if last_input.elapsed() >= IDLE {
                        notify(client, json!({"type":"end","code":"idle"})).await?;
                        return Ok(());
                    }
                    if last_seen.elapsed() > Duration::from_secs(65) {
                        return Ok(());
                    }
                    send(client, Message::Ping(Default::default())).await?;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    #[ignore = "requires a logged-in desktop and Chromium"]
    async fn real_window_is_scoped_without_a_debug_port() -> Result<()> {
        let exe = super::super::process::executable().context("no Chrome")?;
        let dir = tempfile::tempdir()?;
        let mut browser = Browser::start(&exe, Some(dir.path()), false, false, None, None)?;
        let test = async {
            let mut window = Window::wait(&mut browser).await?;
            ensure!(window.width>200 && window.height>100);
            ensure!(!dir.path().join("DevToolsActivePort").exists());
            let invalid=Window{pid:0,..window};
            ensure!(invalid.post(Event{kind:Kind::Move,..Default::default()},"").is_err());
            let listener=tokio::net::TcpListener::bind(("127.0.0.1",0)).await?;
            let url=format!("http://{}/native-window",listener.local_addr()?);

            let (current,jpeg)=capture(window.pid,Vec::new()).await?;
            ensure!(jpeg.starts_with(&[0xff,0xd8]));
            window=current;
            window.input(Input::Navigate{url})?;
            use tokio::io::{AsyncReadExt,AsyncWriteExt};
            timeout(Duration::from_secs(7),async{
                loop{
                    let (mut stream,_)=listener.accept().await?;
                    let mut buf=[0;4096];
                    let n=stream.read(&mut buf).await?;
                    if buf[..n].starts_with(b"GET /native-window "){
                        stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nConnection: close\r\n\r\n<body style='background:blue'><input autofocus oninput=\"if(this.value=='hello')fetch('/typed')\">").await?;
                        return Ok::<_,std::io::Error>(());
                    }
                }
            }).await.context("native address input did not navigate")??;
            tokio::time::sleep(Duration::from_millis(500)).await;
            let (_,changed)=capture(window.pid,Vec::new()).await?;
            ensure!(changed.len()>1024 && changed!=jpeg,"no window content");
            window.input(Input::Text{text:"hello".into()})?;
            timeout(Duration::from_secs(5),async {
                loop {
                    let (mut stream,_) = listener.accept().await?;
                    let mut buf = [0;1024];
                    let n=stream.read(&mut buf).await?;
                    if buf[..n].starts_with(b"GET /typed ") {
                        return Ok::<_,std::io::Error>(());
                    }
                }
            }).await.context("browser input did not reach the page")??;
            ensure!(!dir.path().join("DevToolsActivePort").exists());
            window.close();
            Ok::<_,anyhow::Error>(())
        }
        .await;
        browser.finish().await;
        test
    }
}
