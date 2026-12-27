//! Launch a private browser for one connection. Never attach to a user's profile.
use crate::services::child_processes::{self, Tracked};
use std::{
    env,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tempfile::TempDir;
use tokio::{
    process::{Child, Command},
    time::{sleep, timeout},
};

pub(crate) fn configured() -> Option<PathBuf> {
    env::var_os("REMOTE_BROWSER_BIN")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

fn usable(path: &Path) -> bool {
    if !path.is_absolute() || !path.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if !path
            .metadata()
            .is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
        {
            return false;
        }
    }
    true
}

pub(crate) fn executable() -> Option<PathBuf> {
    if let Some(path) = configured() {
        return usable(&path).then_some(path);
    }
    candidates().into_iter().find(|path| usable(path))
}

#[cfg(target_os = "windows")]
fn candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    for directory in ["PROGRAMFILES", "PROGRAMFILES(X86)", "LOCALAPPDATA"] {
        if let Some(root) = env::var_os(directory) {
            for exe in [
                r"Google\Chrome\Application\chrome.exe",
                r"Microsoft\Edge\Application\msedge.exe",
                r"Chromium\Application\chrome.exe",
            ] {
                candidates.push(Path::new(&root).join(exe));
            }
        }
    }
    candidates
}

#[cfg(target_os = "macos")]
fn candidates() -> Vec<PathBuf> {
    let mut roots = vec![PathBuf::from("/Applications")];
    if let Some(home) = env::var_os("HOME") {
        roots.push(Path::new(&home).join("Applications"));
    }
    roots
        .into_iter()
        .flat_map(|root| {
            ["Google Chrome", "Chromium", "Microsoft Edge"]
                .map(|name| root.join(format!("{name}.app/Contents/MacOS/{name}")))
        })
        .collect()
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn candidates() -> Vec<PathBuf> {
    [
        "/usr/bin/chromium",
        "/usr/bin/google-chrome-stable",
        "/usr/bin/google-chrome",
        "/usr/bin/microsoft-edge-stable",
        "/usr/bin/microsoft-edge",
        "/usr/bin/chromium-browser",
        "/usr/local/bin/chromium",
        "/snap/bin/chromium",
    ]
    .into_iter()
    // Snap uses a private /tmp and cannot read a root service's per-session home.
    .filter(|path| match *path {
        "/snap/bin/chromium" => !needs_service_account(),
        "/usr/bin/chromium-browser" => {
            !needs_service_account() || !Path::new("/etc/lsb-release").is_file()
        }
        _ => true,
    })
    .map(PathBuf::from)
    .collect()
}

pub(crate) fn label(path: &Path) -> &'static str {
    let name = path.to_string_lossy().to_ascii_lowercase();
    if name.contains("edge") {
        "Microsoft Edge"
    } else if name.contains("chromium") {
        "Chromium"
    } else {
        "Google Chrome"
    }
}

pub(crate) fn needs_service_account() -> bool {
    #[cfg(target_os = "linux")]
    return super::linux::is_root();
    #[cfg(not(target_os = "linux"))]
    false
}

pub(super) struct Browser {
    child: Child,
    _tracked: Option<Tracked>,
    #[cfg(windows)]
    executable: PathBuf,
    #[cfg(windows)]
    profile_arg: std::ffi::OsString,
    #[cfg(windows)]
    relaunched: Option<super::windows::Relaunched>,
    #[cfg(target_os = "linux")]
    _runtime: TempDir,
    #[cfg(target_os = "linux")]
    startup: super::startup::StartupLog,
    profile: Option<TempDir>,
    port_file: PathBuf,
}

impl Browser {
    #[cfg(test)]
    pub(super) fn launch(path: &Path) -> std::io::Result<Self> {
        Self::start(path, None, false, true, None, None)
    }

    pub(super) fn start(
        path: &Path,
        saved: Option<&Path>,
        restore: bool,
        cdp: bool,
        proxy: Option<&str>,
        display: Option<(&str, &Path)>,
    ) -> std::io::Result<Self> {
        Self::launch_with_policy(path, saved, restore, cdp, proxy, display, false)
    }

    pub(super) fn reader(path: &Path, proxy: &str) -> std::io::Result<Self> {
        Self::launch_with_policy(path, None, false, true, Some(proxy), None, true)
    }

    fn launch_with_policy(
        path: &Path,
        saved: Option<&Path>,
        restore: bool,
        cdp: bool,
        proxy: Option<&str>,
        display: Option<(&str, &Path)>,
        restricted: bool,
    ) -> std::io::Result<Self> {
        let mut directory = tempfile::Builder::new();
        directory.prefix("gpt-browser-");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            directory.permissions(std::fs::Permissions::from_mode(0o700));
        }
        let profile = if saved.is_some() {
            None
        } else if needs_service_account() {
            Some(directory.tempdir_in("/tmp")?)
        } else {
            Some(directory.tempdir()?)
        };
        let mut cmd = Command::new(path);
        if cdp {
            cmd.args([
                "--headless",
                "--remote-debugging-address=127.0.0.1",
                "--remote-debugging-port=0",
            ]);
        } else if display.is_some() {
            cmd.args([
                "--ozone-platform=x11",
                "--window-position=0,0",
                "--disable-session-crashed-bubble",
            ]);
        }
        #[cfg(windows)]
        if !cdp {
            cmd.args([
                "--disable-gpu",
                "--disable-features=CalculateNativeWinOcclusion",
            ]);
        }
        if restricted {
            // The guest browser must not resolve names or implicitly skip the egress filter.
            cmd.args([
                "--proxy-bypass-list=<-loopback>",
                "--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1",
                "--force-webrtc-ip-handling-policy=disable_non_proxied_udp",
                "--disable-quic",
                "--disable-background-timer-throttling",
            ]);
        }
        if let Some(server) = proxy {
            cmd.arg(format!("--proxy-server={server}"));
        } else {
            cmd.arg("--no-proxy-server");
        }
        cmd.args([
            "--no-first-run",
            "--no-default-browser-check",
            "--disable-background-networking",
            "--disable-extensions",
            "--disable-sync",
            "--disable-default-apps",
            "--disable-dev-shm-usage",
            "--mute-audio",
            "--window-size=1280,800",
        ])
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
        // Do not pass the service's database URL, tokens or other secrets to Chromium.
        cmd.env_clear();
        for key in [
            "PATH",
            "HOME",
            "USER",
            "LOGNAME",
            "LANG",
            "LC_ALL",
            "TZ",
            "TMP",
            "TEMP",
            "TMPDIR",
            "SystemRoot",
            "SystemDrive",
            "WINDIR",
            "USERPROFILE",
            "LOCALAPPDATA",
            "APPDATA",
            "PROGRAMFILES",
            "PROGRAMFILES(X86)",
            "PROGRAMDATA",
            "XDG_RUNTIME_DIR",
        ] {
            if let Some(value) = env::var_os(key) {
                cmd.env(key, value);
            }
        }
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            cmd.as_std_mut().process_group(0);
        }
        let home = saved
            .or_else(|| profile.as_ref().map(TempDir::path))
            .ok_or(std::io::ErrorKind::NotFound)?
            .to_path_buf();
        if restore {
            cmd.arg("--restore-last-session");
        }
        #[cfg(target_os = "linux")]
        let (home, runtime) = super::linux::configure(cmd.as_std_mut(), &home)?;
        if let Some((name, auth)) = display {
            cmd.env("DISPLAY", name).env("XAUTHORITY", auth);
        }
        if saved.is_some() {
            // Never connect to the endpoint from a previous process.
            match std::fs::remove_file(home.join("DevToolsActivePort")) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        }
        let mut profile_arg = std::ffi::OsString::from("--user-data-dir=");
        profile_arg.push(&home);
        cmd.arg(&profile_arg);
        if !restore {
            cmd.arg("about:blank");
        }
        #[cfg(windows)]
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        #[cfg(target_os = "linux")]
        cmd.stderr(Stdio::piped());
        let child = cmd.spawn()?;
        #[cfg(target_os = "linux")]
        let (child, startup) = {
            let mut child = child;
            let startup = super::startup::StartupLog::capture(child.stderr.take());
            (child, startup)
        };
        let tracked = child_processes::track(&child);
        Ok(Self {
            child,
            _tracked: Some(tracked),
            #[cfg(windows)]
            executable: path.to_owned(),
            #[cfg(windows)]
            profile_arg,
            #[cfg(windows)]
            relaunched: None,
            #[cfg(target_os = "linux")]
            _runtime: runtime,
            #[cfg(target_os = "linux")]
            startup,
            port_file: home.join("DevToolsActivePort"),
            profile,
        })
    }

    pub(super) async fn check_startup(&mut self) -> anyhow::Result<()> {
        use super::Failure;
        #[cfg(windows)]
        if let Some(browser) = &self.relaunched {
            if let Some(code) = browser.exit_code()? {
                return Err(Failure::Exited(Some(code)).into());
            }
            return Ok(());
        }

        #[cfg(windows)]
        let launcher = self.child.id();
        let Some(status) = self.child.try_wait()? else {
            return Ok(());
        };
        self._tracked.take();
        #[cfg(windows)]
        if let Some(pid) = launcher {
            // Chrome creates the lower-integrity process before the launcher
            // returns. Keep the profile intact until that browser is ready.
            let exe = self.executable.clone();
            let profile = self.profile_arg.clone();
            let next = tokio::task::spawn_blocking(move || {
                super::windows::Relaunched::find(pid, &exe, &profile)
            })
            .await??;
            if let Some(browser) = next {
                self.relaunched = Some(browser);
                return Ok(());
            }
        }
        let error = anyhow::Error::new(Failure::Exited(status.code()));
        #[cfg(target_os = "linux")]
        let error = error.context(self.startup.details(status).await);
        Err(error)
    }

    #[cfg(any(windows, target_os = "macos"))]
    pub(super) fn window_pid(&self) -> Option<u32> {
        #[cfg(windows)]
        if let Some(browser) = &self.relaunched {
            return Some(browser.pid);
        }
        self.child.id()
    }

    pub(super) async fn endpoint(&mut self) -> anyhow::Result<String> {
        loop {
            self.check_startup().await?;
            if let Ok(text) = read_port_file(&self.port_file).await {
                if let Some(endpoint) = parse_endpoint(&text) {
                    return Ok(endpoint);
                }
            }
            sleep(Duration::from_millis(60)).await;
        }
    }

    #[cfg(target_os = "linux")]
    pub(super) fn request_close(&mut self) {
        if let Some(pid) = self.child.id() {
            // SAFETY: the child is owned here and has not yet been reaped.
            unsafe {
                libc::kill(pid as libc::pid_t, libc::SIGTERM);
            }
        }
    }

    pub(super) async fn finish(mut self) {
        #[cfg(windows)]
        if let Some(browser) = &self.relaunched {
            browser.finish().await;
        }
        // CDP Browser.close was requested first. Allow Chromium to release profile locks.
        if timeout(Duration::from_secs(2), self.child.wait())
            .await
            .is_err()
        {
            if let Some(pid) = self.child.id() {
                let _ = child_processes::kill_tree(pid).await;
            }
            let _ = self.child.kill().await;
        }
        let Some(profile) = self.profile else { return };
        let _ = tokio::task::spawn_blocking(move || {
            if let Err(err) = profile.close() {
                tracing::warn!(reason=%err.kind(),"cannot remove temporary browser profile");
            }
        })
        .await;
    }
}

async fn read_port_file(path: &Path) -> std::io::Result<String> {
    use tokio::io::AsyncReadExt;
    let mut options = tokio::fs::OpenOptions::new();
    options.read(true);
    // A privileged process must not follow a browser-created symlink or block on a FIFO.
    #[cfg(target_os = "linux")]
    options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_NOCTTY);
    let file = options.open(path).await?;
    if !file.metadata().await?.is_file() {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    let mut text = String::new();
    file.take(256).read_to_string(&mut text).await?;
    Ok(text)
}

fn parse_endpoint(text: &str) -> Option<String> {
    let mut lines = text.lines();
    let port = lines.next()?.parse::<u16>().ok().filter(|p| *p != 0)?;
    let path = lines.next()?;
    let id = path.strip_prefix("/devtools/browser/")?;
    uuid::Uuid::parse_str(id).ok()?;
    Some(format!("ws://127.0.0.1:{port}{path}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_local_browser_endpoint_is_used() {
        let value = "51234\r\n/devtools/browser/4e7d46a5-3cde-40ce-ab1c-cf75727990c8\r\n";
        assert!(parse_endpoint(value)
            .unwrap()
            .starts_with("ws://127.0.0.1:51234/"));
        for invalid in [
            "0\n/devtools/browser/bad",
            "99999\n/path",
            "80\nws://other",
            "80\n/devtools/page/123",
        ] {
            assert!(parse_endpoint(invalid).is_none());
        }
    }
}
