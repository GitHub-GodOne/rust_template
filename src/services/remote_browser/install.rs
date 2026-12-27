//! Server-selected packages only. A status probe never creates a user or starts a package manager.
use anyhow::{ensure, Context, Result};
#[cfg(target_os = "linux")]
use std::path::Path;
#[cfg(any(windows, target_os = "macos"))]
use std::path::PathBuf;
use std::{
    process::{Command, Stdio},
    sync::Mutex,
};

#[derive(Clone, Default)]
pub(crate) struct State {
    pub running: bool,
    pub failure: Option<String>,
}

static JOB: Mutex<State> = Mutex::new(State {
    running: false,
    failure: None,
});

pub(crate) fn state() -> State {
    JOB.lock().unwrap_or_else(|err| err.into_inner()).clone()
}

/// Acquire before spawning, so simultaneous browser tabs join a single installation.
pub(crate) fn begin() -> bool {
    let mut job = JOB.lock().unwrap_or_else(|err| err.into_inner());
    if job.running {
        return false;
    }
    *job = State {
        running: true,
        failure: None,
    };
    true
}

pub(crate) fn finish(failure: Option<String>) {
    *JOB.lock().unwrap_or_else(|err| err.into_inner()) = State {
        running: false,
        failure,
    };
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Plan {
    #[cfg(any(target_os = "linux", test))]
    Apt {
        ubuntu: bool,
        chrome_arch: Option<&'static str>,
    },
    #[cfg(any(target_os = "linux", test))]
    Dnf,
    #[cfg(any(target_os = "linux", test))]
    Apk,
    #[cfg(windows)]
    WinGet(PathBuf),
    #[cfg(target_os = "macos")]
    Brew(PathBuf),
}

pub(crate) fn display_ready() -> bool {
    #[cfg(target_os = "linux")]
    return ["/usr/bin/Xvfb", "/usr/bin/x11vnc", "/usr/bin/xdotool"]
        .iter()
        .all(|p| Path::new(p).is_file());
    #[cfg(not(target_os = "linux"))]
    true
}

pub(crate) fn can_install_display() -> bool {
    !display_ready() && for_mode(true).is_some()
}

pub(crate) fn for_mode(graphical: bool) -> Option<Plan> {
    if super::executable().is_none() {
        return detect();
    }
    if !graphical || display_ready() {
        return None;
    }
    #[cfg(target_os = "linux")]
    if super::linux::is_root() {
        let os = std::fs::read_to_string("/etc/os-release").ok()?;
        return linux_plan(&os, std::env::consts::ARCH, |path| {
            Path::new(path).is_file()
        });
    }
    None
}

impl Plan {
    pub(crate) fn name(&self) -> &'static str {
        match self {
            #[cfg(any(target_os = "linux", test))]
            Self::Apt {
                ubuntu: true,
                chrome_arch: Some(_),
            } => "Google Chrome",
            #[cfg(any(target_os = "linux", test))]
            Self::Apt { .. } | Self::Dnf | Self::Apk => "Chromium",
            #[cfg(windows)]
            Self::WinGet(_) => "Google Chrome",
            #[cfg(target_os = "macos")]
            Self::Brew(_) => "Google Chrome",
        }
    }

    pub(crate) fn run_for(self, graphical: bool) -> Result<()> {
        if graphical && !display_ready() {
            #[cfg(target_os = "linux")]
            match &self {
                Self::Apt { .. } => {
                    run(system(APT).arg("update"), "apt-get update")?;
                    apt_install(
                        &["xvfb", "x11vnc", "xdotool"],
                        "apt-get install xvfb x11vnc xdotool",
                    )?;
                }
                Self::Dnf => run(
                    system("/usr/bin/dnf").args([
                        "-y",
                        "install",
                        "xorg-x11-server-Xvfb",
                        "x11vnc",
                        "xdotool",
                    ]),
                    "dnf install xorg-x11-server-Xvfb x11vnc xdotool",
                )?,
                Self::Apk => run(
                    system("/sbin/apk").args(["add", "--no-cache", "xvfb", "x11vnc", "xdotool"]),
                    "apk add xvfb x11vnc xdotool",
                )?,
            }
            ensure!(display_ready(), "请检查 Xvfb、x11vnc 和 xdotool 安装位置");
        }
        if super::executable().is_some() {
            return Ok(());
        }
        self.run()
    }

    fn run(self) -> Result<()> {
        ensure!(super::configured().is_none(), "请先检查 REMOTE_BROWSER_BIN");
        if super::executable().is_some() {
            return Ok(());
        }
        match self {
            #[cfg(any(target_os = "linux", test))]
            Self::Apt {
                ubuntu,
                chrome_arch,
            } => apt(ubuntu, chrome_arch)?,
            #[cfg(any(target_os = "linux", test))]
            Self::Dnf => {
                run(
                    system("/usr/bin/dnf").args(["-y", "install", "chromium"]),
                    "dnf install chromium",
                )?;
            }
            #[cfg(any(target_os = "linux", test))]
            Self::Apk => {
                run(
                    system("/sbin/apk").args(["add", "--no-cache", "chromium"]),
                    "apk add chromium",
                )?;
            }
            #[cfg(windows)]
            Self::WinGet(exe) => {
                use std::os::windows::process::CommandExt;
                run(
                    Command::new(exe).creation_flags(0x0800_0000).args([
                        "install",
                        "--id",
                        "Google.Chrome",
                        "--exact",
                        "--source",
                        "winget",
                        "--silent",
                        "--disable-interactivity",
                    ]),
                    "winget install Google.Chrome",
                )?;
            }
            #[cfg(target_os = "macos")]
            Self::Brew(exe) => {
                run(
                    Command::new(exe).env("HOMEBREW_NO_AUTO_UPDATE", "1").args([
                        "install",
                        "--cask",
                        "google-chrome",
                    ]),
                    "brew install --cask google-chrome",
                )?;
            }
        }
        ensure!(
            super::executable().is_some(),
            "安装完成后未检测到浏览器，请检查安装位置或 REMOTE_BROWSER_BIN"
        );
        Ok(())
    }
}

pub(crate) fn detect() -> Option<Plan> {
    if super::configured().is_some() || super::executable().is_some() {
        return None;
    }
    #[cfg(target_os = "linux")]
    if super::linux::is_root() {
        let os = std::fs::read_to_string("/etc/os-release").ok()?;
        return linux_plan(&os, std::env::consts::ARCH, |path| {
            Path::new(path).is_file()
        });
    }
    #[cfg(windows)]
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let exe = PathBuf::from(local).join(r"Microsoft\WindowsApps\winget.exe");
        return (exe.is_absolute() && exe.is_file()).then_some(Plan::WinGet(exe));
    }
    #[cfg(target_os = "macos")]
    // SAFETY: geteuid has no preconditions. Homebrew must not run as root.
    if unsafe { libc::geteuid() } != 0 {
        return ["/opt/homebrew/bin/brew", "/usr/local/bin/brew"]
            .into_iter()
            .map(PathBuf::from)
            .find(|p| p.is_file())
            .map(Plan::Brew);
    }
    None
}

fn run(cmd: &mut Command, step: &str) -> Result<()> {
    let status = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .with_context(|| format!("无法运行 {step}，请检查系统工具和权限"))?;
    ensure!(
        status.success(),
        "{step} 失败（{status}），请检查网络、软件源和软件包管理器锁"
    );
    Ok(())
}

#[cfg(any(target_os = "linux", test))]
fn linux_plan(os: &str, cpu: &str, has: impl Fn(&str) -> bool) -> Option<Plan> {
    let field = |key: &str| {
        os.lines()
            .filter_map(|s| s.split_once('='))
            .find(|(k, _)| *k == key)
            .map(|(_, v)| v.trim().trim_matches(['"', '\'']))
            .unwrap_or("")
    };
    let id = field("ID");
    let family = |name| id == name || field("ID_LIKE").split_whitespace().any(|v| v == name);
    if (family("ubuntu") || family("debian")) && has("/usr/bin/apt-get") {
        let chrome_arch = match cpu {
            "x86_64" => Some("amd64"),
            "aarch64" => Some("arm64"),
            _ => None,
        };
        if family("ubuntu") && chrome_arch.is_none() {
            return None;
        }
        Some(Plan::Apt {
            ubuntu: family("ubuntu"),
            chrome_arch,
        })
    } else if (family("fedora") || family("rhel") || family("centos")) && has("/usr/bin/dnf") {
        Some(Plan::Dnf)
    } else if family("alpine") && has("/sbin/apk") {
        Some(Plan::Apk)
    } else {
        None
    }
}

#[cfg(any(target_os = "linux", test))]
fn system(path: &str) -> Command {
    let mut cmd = Command::new(path);
    cmd.env_clear()
        .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
        .env("HOME", "/root")
        .env("LC_ALL", "C")
        .env("DEBIAN_FRONTEND", "noninteractive")
        .current_dir("/");
    cmd
}

#[cfg(any(target_os = "linux", test))]
const APT: &str = "/usr/bin/apt-get";

#[cfg(any(target_os = "linux", test))]
fn apt_install(names: &[&str], step: &str) -> Result<()> {
    run(
        system(APT)
            .args([
                "-o",
                "DPkg::Lock::Timeout=60",
                "--no-remove",
                "--no-install-recommends",
                "-y",
                "install",
            ])
            .args(names),
        step,
    )
}

#[cfg(any(target_os = "linux", test))]
fn candidate(name: &str) -> Result<bool> {
    let result = system("/usr/bin/apt-cache")
        .args(["policy", name])
        .output()?;
    ensure!(result.status.success(), "apt-cache policy 失败");
    Ok(String::from_utf8_lossy(&result.stdout)
        .lines()
        .filter_map(|line| line.trim().strip_prefix("Candidate:"))
        .any(|candidate| !matches!(candidate.trim(), "" | "(none)")))
}

#[cfg(any(target_os = "linux", test))]
fn apt(ubuntu: bool, chrome_arch: Option<&str>) -> Result<()> {
    run(system(APT).arg("update"), "apt-get update")?;
    if !ubuntu && candidate("chromium")? {
        let mut packages = vec!["chromium", "fonts-noto-cjk"];
        if candidate("chromium-sandbox")? {
            packages.push("chromium-sandbox");
        }
        return apt_install(&packages, "apt-get install chromium fonts-noto-cjk");
    }
    if candidate("google-chrome-stable")? {
        return apt_install(
            &["google-chrome-stable", "fonts-noto-cjk"],
            "apt-get install google-chrome-stable fonts-noto-cjk",
        );
    }
    let arch = chrome_arch.context("当前架构的软件源没有 Chromium，请手动安装浏览器")?;
    apt_install(
        &["ca-certificates", "curl", "fonts-noto-cjk"],
        "安装 HTTPS 工具与中文字体",
    )?;
    google_apt(arch)
}

/// Read Google's signed index in isolation. Pin the active primary signing key,
/// limit the repository to a single package download, then use distro dependencies.
#[cfg(any(target_os = "linux", test))]
fn google_apt(arch: &str) -> Result<()> {
    const FINGERPRINT: &str = "EB4C1BFD4F042F6DDDCCEC917721F63BD38B4796";
    let dir = tempfile::Builder::new()
        .prefix("gpt-chrome-")
        .tempdir_in("/tmp")?;
    let work = dir.path();
    let key = work.join("google.asc");
    let source = work.join("browser.list");
    run(
        system("/usr/bin/curl")
            .args([
                "--fail",
                "--silent",
                "--max-time",
                "60",
                "--proto",
                "=https",
                "https://dl.google.com/linux/linux_signing_key.pub",
                "--output",
            ])
            .arg(&key),
        "获取 Google 签名公钥",
    )?;
    std::fs::write(&source,format!("deb [arch={arch} signed-by={},{FINGERPRINT}] https://dl.google.com/linux/chrome/deb/ stable main\n", key.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // APT's _apt user must be able to read the key and the temporary list.
        std::fs::set_permissions(work, std::fs::Permissions::from_mode(0o755))?;
        for file in [source.as_path(), key.as_path()] {
            std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o644))?;
        }
    }
    let isolated = || {
        let mut cmd = system(APT);
        cmd.current_dir(work)
            .arg("-o")
            .arg(format!("Dir::Etc::sourcelist={}", source.display()))
            .args([
                "-o",
                "Dir::Etc::sourceparts=-",
                "-o",
                "APT::Get::List-Cleanup=0",
                "-o",
                "Acquire::AllowInsecureRepositories=false",
                "-o",
                "APT::Get::AllowUnauthenticated=false",
            ]);
        cmd
    };
    run(isolated().arg("update"), "验证 Google 软件源签名")?;
    run(
        isolated().args(["download", "google-chrome-stable"]),
        "下载当前架构的 Google Chrome",
    )?;
    let deb = std::fs::read_dir(work)?
        .filter_map(Result::ok)
        .map(|file| file.path())
        .find(|path| {
            path.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                n.starts_with("google-chrome-stable_") && n.ends_with(&format!("_{arch}.deb"))
            })
        })
        .context("未找到匹配当前架构的 Chrome 软件包")?;
    apt_install(
        &[deb.to_str().context("安装路径无效")?],
        "安装 Google Chrome",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chooses_only_supported_native_packages() {
        let detect = |os, arch| linux_plan(os, arch, |_| true);
        assert_eq!(
            detect("ID=ubuntu\nID_LIKE=debian", "x86_64"),
            Some(Plan::Apt {
                ubuntu: true,
                chrome_arch: Some("amd64")
            })
        );
        assert_eq!(
            detect("ID=mint\nID_LIKE=\"ubuntu debian\"", "aarch64"),
            Some(Plan::Apt {
                ubuntu: true,
                chrome_arch: Some("arm64")
            })
        );
        assert_eq!(
            detect("ID=debian", "aarch64"),
            Some(Plan::Apt {
                ubuntu: false,
                chrome_arch: Some("arm64")
            })
        );
        assert_eq!(detect("ID=fedora", "x86_64"), Some(Plan::Dnf));
        assert_eq!(detect("ID=alpine", "x86_64"), Some(Plan::Apk));
        assert!(detect("ID=ubuntu", "arm").is_none());
        assert!(detect("ID=unknown", "x86_64").is_none());
        assert!(linux_plan("ID=debian", "x86_64", |_| false).is_none());
    }

    #[test]
    fn installation_has_a_single_owner_and_can_retry_after_failure() {
        assert!(begin());
        assert!(!begin());
        finish(Some("failed".into()));
        assert!(state().failure.is_some());
        assert!(begin());
        assert!(state().failure.is_none());
        finish(None);
        assert!(!state().running);
    }
}
