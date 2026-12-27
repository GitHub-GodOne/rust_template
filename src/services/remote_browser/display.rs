//! A private, non-CDP Linux display per browser. The RFB connection is a
//! connected loopback pair. Drop the transient listener before spawning x11vnc.
use super::{linux, notify, process::Browser, send, Failure, IDLE};
use crate::services::child_processes::{self, Tracked};
use anyhow::{ensure, Context, Result};
use axum::extract::ws::{Message, WebSocket};
use serde_json::json;
use std::{
    io::Write,
    os::unix::{fs::OpenOptionsExt, process::CommandExt},
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tempfile::TempDir;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
    process::{Child, Command},
    time::{interval, timeout, Instant},
};

pub(super) struct Display {
    server: Child,
    _tracked: Tracked,
    runtime: TempDir,
    profile: PathBuf,
    name: String,
    auth: PathBuf,
}

// FamilyWild, empty address and display number: this authority file is
// private to this instance, including while Xvfb chooses the display number.
fn authority(file: &mut std::fs::File) -> Result<()> {
    let cookie = uuid::Uuid::new_v4();
    file.write_all(&[255, 255, 0, 0, 0, 0])?;
    for bytes in [
        b"MIT-MAGIC-COOKIE-1".as_slice(),
        cookie.as_bytes().as_slice(),
    ] {
        file.write_all(&u16::try_from(bytes.len())?.to_be_bytes())?;
        file.write_all(bytes)?;
    }
    linux::share_authority(file)?;
    Ok(())
}

fn command(exe: &str) -> Command {
    let mut cmd = Command::new(exe);
    cmd.kill_on_drop(true)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    cmd.as_std_mut().process_group(0);
    cmd
}

impl Display {
    pub(super) async fn start(profile: &Path) -> Result<Self> {
        let mut cmd = command("/usr/bin/Xvfb");
        let (_, runtime) = linux::configure(cmd.as_std_mut(), profile)?;
        let auth = runtime.path().join("Xauthority");
        let mut file = std::fs::File::options()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&auth)?;
        authority(&mut file)?;
        drop(file);
        let mut server = cmd
            .args([
                "-displayfd",
                "1",
                "-screen",
                "0",
                "1280x800x24",
                "-nolisten",
                "tcp",
                "-noreset",
                "-auth",
            ])
            .arg(&auth)
            .stdout(Stdio::piped())
            .spawn()?;
        let tracked = child_processes::track(&server);
        let mut out = BufReader::new(server.stdout.take().context("display pipe")?.take(16));
        let mut line = String::new();
        timeout(Duration::from_secs(6), out.read_line(&mut line)).await??;
        let number: u16 = line.trim().parse()?;
        ensure!(server.try_wait()?.is_none(), "Xvfb stopped");
        Ok(Self {
            server,
            _tracked: tracked,
            runtime,
            profile: profile.to_owned(),
            name: format!(":{number}"),
            auth,
        })
    }

    pub(super) fn environment(&self) -> (&str, &Path) {
        (&self.name, &self.auth)
    }

    fn client(&self, path: &str) -> Result<Command> {
        let mut cmd = command(path);
        let temp = if linux::is_root() {
            self.runtime.path().join("run")
        } else {
            self.runtime.path().to_owned()
        };
        linux::helper(cmd.as_std_mut(), &self.profile, &temp)?;
        cmd.env("DISPLAY", &self.name).env("XAUTHORITY", &self.auth);
        Ok(cmd)
    }

    pub(super) async fn wait_for_window(&self, browser: &mut Browser) -> Result<()> {
        let mut focus = self
            .client("/usr/bin/xdotool")
            .context(Failure::Display)?
            .args([
                "search",
                "--sync",
                "--onlyvisible",
                "--limit",
                "1",
                "--class",
                "(chrom|edge|brave)",
                "windowmove",
                "0",
                "0",
                "windowsize",
                "1280",
                "800",
                "windowfocus",
            ])
            .spawn()
            .context(Failure::Display)?;
        let _tracked = child_processes::track(&focus);
        let mut clock = interval(Duration::from_millis(120));
        let deadline = tokio::time::sleep(Duration::from_secs(18));
        tokio::pin!(deadline);
        loop {
            tokio::select! {
                _=clock.tick()=>browser.check_startup().await?,
                _=&mut deadline=>return Err(Failure::Timeout.into()),
                result=focus.wait()=>{
                    browser.check_startup().await?;
                    ensure!(result.context(Failure::Display)?.success(),Failure::Display);
                    return Ok(());
                }
            }
        }
    }

    pub(super) fn alive(&mut self) -> bool {
        matches!(self.server.try_wait(), Ok(None))
    }

    pub(super) async fn finish(mut self) {
        if let Some(pid) = self.server.id() {
            // SAFETY: we still own this child. Allow Xvfb to remove its socket.
            unsafe {
                libc::kill(pid as libc::pid_t, libc::SIGTERM);
            }
        }
        if timeout(Duration::from_secs(1), self.server.wait())
            .await
            .is_err()
        {
            let _ = self.server.kill().await;
        }
    }

    async fn bridge(&self) -> Result<(Child, TcpStream)> {
        // x11vnc rejects unnamed AF_UNIX peers. Only our own connected TCP
        // peer is inherited; a racing local connection fails closed.
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).await?;
        let local = timeout(
            Duration::from_secs(3),
            TcpStream::connect(listener.local_addr()?),
        )
        .await??;
        let (peer, address) = listener.accept().await?;
        drop(listener);
        ensure!(address == local.local_addr()?, "unexpected display peer");
        local.set_nodelay(true)?;
        let peer = peer.into_std()?;
        peer.set_nonblocking(false)?;
        let mut cmd = self.client("/usr/bin/x11vnc")?;
        let read_fd: std::os::fd::OwnedFd = peer.try_clone()?.into();
        let write_fd: std::os::fd::OwnedFd = peer.into();
        let child = cmd
            .args([
                "-norc",
                "-inetd",
                "-q",
                "-no6",
                "-nolookup",
                "-nocmds",
                "-noremote",
                "-nopw",
                "-xkb",
                "-repeat",
                "-display",
                &self.name,
            ])
            .stdin(Stdio::from(read_fd))
            .stdout(Stdio::from(write_fd))
            .spawn()?;
        Ok((child, local))
    }

    pub(super) async fn attach(
        &mut self,
        ws: &mut WebSocket,
        browser: &mut Browser,
        activity: impl Fn(),
    ) -> Result<()> {
        let (mut bridge, mut peer) = self.bridge().await?;
        let _tracked = child_processes::track(&bridge);
        let mut header = [0u8; 12];
        timeout(Duration::from_secs(6), peer.read_exact(&mut header)).await??;
        ensure!(header.starts_with(b"RFB "), "invalid display handshake");
        notify(ws, json!({"type":"graphical"})).await?;
        let ready = timeout(Duration::from_secs(10), ws.recv())
            .await?
            .transpose()?;
        match ready {
            None | Some(Message::Close(_)) => return Ok(()),
            Some(Message::Text(text)) if text.as_str() == "display_ready" => {}
            _ => anyhow::bail!("unexpected display handshake"),
        }
        send(ws, Message::Binary(header.to_vec().into())).await?;
        let mut buffer = vec![0u8; 65536];
        let mut last_seen = Instant::now();
        let mut last_input = last_seen;
        let mut clock = interval(Duration::from_secs(5));
        loop {
            tokio::select! {
                event=ws.recv()=>{
                    last_seen=Instant::now();
                    match event.transpose()? {
                        Some(Message::Binary(data))=>{
                            // RFB framebuffer requests continue while idle. Only
                            // user key/pointer/clipboard messages renew activity.
                            if matches!(data.first(),Some(4..=6)) {
                                last_input=Instant::now();
                                activity();
                            }
                            timeout(Duration::from_secs(5),peer.write_all(&data)).await??;
                        }
                        Some(Message::Ping(_) | Message::Pong(_))=>{},
                        Some(Message::Close(_)) | None=>break,
                        _=>anyhow::bail!("unexpected display data"),
                    }
                }
                result=peer.read(&mut buffer)=>{
                    let n=result?;
                    ensure!(n>0,"display disconnected");
                    send(ws,Message::Binary(buffer[..n].to_vec().into())).await?;
                }
                _=clock.tick()=>{
                    if browser.check_startup().await.is_err() || !self.alive(){break}
                    if last_input.elapsed()>=IDLE {
                        notify(ws,json!({"type":"end","code":"idle"})).await?;
                        break
                    }
                    if last_seen.elapsed()>Duration::from_secs(65){break}
                    send(ws,Message::Ping(Default::default())).await?;
                }
            }
        }
        let _ = bridge.kill().await;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    #[ignore = "Requires a Linux graphical browser, Xvfb, x11vnc and xdotool"]
    async fn graphical_chromium_uses_its_proxy_without_devtools() -> Result<()> {
        let exe = super::super::executable().context("browser not installed")?;
        let proxy = TcpListener::bind("127.0.0.1:0").await?;
        let addr = format!("http://{}", proxy.local_addr()?);
        let profile = tempfile::tempdir_in("/tmp")?;
        let runtime =
            super::super::Runtime::start(&exe, profile.path(), false, false, Some(&addr)).await?;
        let screen = runtime.display.as_ref().context("no X display")?;
        let mut command = screen.client("/usr/bin/xdotool")?;
        ensure!(command
            .args([
                "key",
                "ctrl+l",
                "type",
                "--delay",
                "5",
                "http://graphical-test.invalid/"
            ])
            .status()
            .await?
            .success());
        ensure!(screen
            .client("/usr/bin/xdotool")?
            .args(["key", "Return"])
            .status()
            .await?
            .success());
        let observed = timeout(Duration::from_secs(8), async {
            loop {
                let (mut stream, _) = proxy.accept().await?;
                let mut buffer = [0; 2048];
                let Ok(Ok(n)) = timeout(Duration::from_millis(300), stream.read(&mut buffer)).await
                else {
                    continue;
                };
                if String::from_utf8_lossy(&buffer[..n]).contains("graphical-test.invalid") {
                    return Ok::<_, std::io::Error>(());
                }
            }
        })
        .await;
        let debug_port = profile.path().join("DevToolsActivePort").exists()
            || profile.path().join("home/DevToolsActivePort").exists();
        runtime.finish().await;
        ensure!(!debug_port, "native mode unexpectedly enabled debugging");
        observed??;
        Ok(())
    }

    #[tokio::test]
    #[ignore = "Requires Linux Xvfb, x11vnc and a provisioned service account if root"]
    async fn isolated_displays_support_reconnect_without_a_vnc_listener() -> Result<()> {
        let a = tempfile::tempdir_in("/tmp")?;
        let b = tempfile::tempdir_in("/tmp")?;
        let first = Display::start(a.path()).await?;
        let other = Display::start(b.path()).await?;
        assert_ne!(first.name, other.name);
        let denied = first
            .client("/usr/bin/xdotool")?
            .env("XAUTHORITY", &other.auth)
            .arg("getmouselocation")
            .status()
            .await?;
        assert!(!denied.success());
        for _ in 0..2 {
            let (mut child, mut peer) = first.bridge().await?;
            let mut header = [0; 12];
            timeout(Duration::from_secs(5), peer.read_exact(&mut header)).await??;
            assert_eq!(&header[..4], b"RFB ");
            peer.write_all(b"RFB 003.008\n").await?;
            let mut types = [0; 2];
            timeout(Duration::from_secs(5), peer.read_exact(&mut types)).await??;
            assert_eq!(types, [1, 1]);
            peer.write_all(&[1]).await?;
            let mut result = [0; 4];
            peer.read_exact(&mut result).await?;
            assert_eq!(result, [0; 4]);
            peer.write_all(&[1]).await?;
            let mut size = [0; 4];
            peer.read_exact(&mut size).await?;
            assert_eq!(size, [5, 0, 3, 32]);
            child.kill().await?;
        }
        first.finish().await;
        other.finish().await;
        Ok(())
    }
}
