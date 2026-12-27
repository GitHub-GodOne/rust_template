//! Only the browser child changes identity. Never change the service process's credentials.
use std::{
    fs, io,
    os::unix::{
        fs::{chown, DirBuilderExt, PermissionsExt},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Mutex,
};

pub(super) const USER: &str = "gpt-browser";
const COMMENT: &str = "GPT Images remote browser";
const HOME: &str = "/nonexistent";
const PATH: &str = "/usr/sbin:/usr/bin:/sbin:/bin";
static CREATE: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Identity {
    uid: u32,
    gid: u32,
}

pub(super) fn is_root() -> bool {
    // SAFETY: geteuid takes no pointers and has no preconditions.
    unsafe { libc::geteuid() == 0 }
}

fn conflict() -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        "gpt-browser 账号或用户组已存在且不符合隔离要求，请检查系统账号",
    )
}

fn record<'a>(text: &'a str, name: &str) -> Option<Vec<&'a str>> {
    text.lines()
        .find(|line| line.split(':').next() == Some(name))
        .map(|line| line.split(':').collect())
}

fn validate(passwd: &str, groups: &str, shadow: &str) -> io::Result<Identity> {
    let fields = record(passwd, USER).ok_or_else(conflict)?;
    let group = record(groups, USER).ok_or_else(conflict)?;
    let locked =
        record(shadow, USER).is_some_and(|r| r.get(1).is_some_and(|p| p.starts_with(['!', '*'])));
    if fields.len() != 7
        || group.len() != 4
        || !locked
        || fields[4] != COMMENT
        || fields[5] != HOME
        || !matches!(
            fields[6],
            "/usr/sbin/nologin" | "/sbin/nologin" | "/bin/false"
        )
        || fields[3] != group[2]
        || !matches!(group[3], "" | USER)
    {
        return Err(conflict());
    }
    let uid = fields[2].parse().map_err(|_| conflict())?;
    let gid = fields[3].parse().map_err(|_| conflict())?;
    if uid == 0
        || gid == 0
        || uid == u32::MAX
        || gid == u32::MAX
        || passwd
            .lines()
            .filter(|line| line.split(':').nth(2) == Some(fields[2]))
            .count()
            != 1
        || groups
            .lines()
            .filter(|line| line.split(':').nth(2) == Some(fields[3]))
            .count()
            != 1
    {
        return Err(conflict());
    }
    Ok(Identity { uid, gid })
}

fn lookup() -> io::Result<Option<Identity>> {
    let passwd = fs::read_to_string("/etc/passwd")?;
    if record(&passwd, USER).is_none() {
        return Ok(None);
    }
    validate(
        &passwd,
        &fs::read_to_string("/etc/group")?,
        &fs::read_to_string("/etc/shadow")?,
    )
    .map(Some)
}

fn account_tool(binary: &str, args: &[&str]) -> io::Result<()> {
    let status = Command::new(binary)
        .args(args)
        .env_clear()
        .env("PATH", PATH)
        .env("LANG", "C")
        .current_dir("/")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    if !status.success() {
        return Err(io::Error::other(
            "创建 gpt-browser 失败，请检查系统账号管理工具及 /etc 写入权限",
        ));
    }
    Ok(())
}

/// Called only on an authenticated connection request, never from a status probe.
pub(super) fn provision() -> io::Result<()> {
    if !is_root() {
        return Ok(());
    }
    let _guard = CREATE
        .lock()
        .map_err(|_| io::Error::other("账号初始化失败"))?;
    if lookup()?.is_some() {
        return Ok(());
    }
    if record(&fs::read_to_string("/etc/group")?, USER).is_some() {
        return Err(conflict());
    }
    let shell = ["/usr/sbin/nologin", "/sbin/nologin", "/bin/false"]
        .into_iter()
        .find(|s| Path::new(s).is_file())
        .ok_or_else(|| io::Error::other("缺少 nologin 或 false"))?;
    if Path::new("/usr/sbin/useradd").is_file() {
        account_tool(
            "/usr/sbin/useradd",
            &[
                "--system",
                "--user-group",
                "--no-create-home",
                "--home-dir",
                HOME,
                "--shell",
                shell,
                "--comment",
                COMMENT,
                USER,
            ],
        )?;
    } else if Path::new("/etc/alpine-release").is_file() {
        account_tool("/usr/sbin/addgroup", &["-S", USER])?;
        account_tool(
            "/usr/sbin/adduser",
            &[
                "-S", "-D", "-H", "-h", HOME, "-s", shell, "-g", COMMENT, "-G", USER, USER,
            ],
        )?;
    } else {
        return Err(io::Error::other(
            "缺少 /usr/sbin/useradd，请先安装系统账号管理工具",
        ));
    }
    lookup()?.ok_or_else(conflict)?;
    Ok(())
}

/// A root-owned parent prevents replacement of the unprivileged profile directory.
/// Rust's CommandExt::uid also drops the parent's supplementary groups.
fn private_directory(
    parent: &Path,
    name: &str,
    Identity { uid, gid }: Identity,
) -> io::Result<PathBuf> {
    let home = parent.join(name);
    match fs::DirBuilder::new().mode(0o700).create(&home) {
        Ok(()) => chown(&home, Some(uid), Some(gid))?,
        Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {
            use std::os::unix::fs::MetadataExt;
            let meta = fs::symlink_metadata(&home)?;
            if !meta.is_dir() || meta.uid() != uid || meta.gid() != gid || meta.mode() & 0o077 != 0
            {
                return Err(conflict());
            }
        }
        Err(err) => return Err(err),
    }
    fs::set_permissions(parent, fs::Permissions::from_mode(0o711))?;
    Ok(home)
}

/// Keep the short-lived sockets separate from the long, persistent profile.
/// Chromium appends its own random directory and SingletonSocket to TMPDIR.
pub(super) fn configure(
    cmd: &mut Command,
    parent: &Path,
) -> io::Result<(PathBuf, tempfile::TempDir)> {
    let identity = if is_root() {
        Some(lookup()?.ok_or_else(conflict)?)
    } else {
        None
    };
    configure_as(cmd, parent, identity)
}

fn configure_as(
    cmd: &mut Command,
    parent: &Path,
    identity: Option<Identity>,
) -> io::Result<(PathBuf, tempfile::TempDir)> {
    let runtime = tempfile::Builder::new()
        .prefix("gbr-")
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir_in("/tmp")?;
    let (home, temp) = if let Some(identity) = identity {
        let home = private_directory(parent, "home", identity)?;
        let temp = private_directory(runtime.path(), "run", identity)?;
        restrict(cmd, &home, identity);
        (home, temp)
    } else {
        (parent.to_owned(), runtime.path().to_owned())
    };
    cmd.env("TMPDIR", &temp).env("XDG_RUNTIME_DIR", &temp);
    Ok((home, runtime))
}

/// Run the display helpers as the same unprivileged user as Chromium.
pub(super) fn helper(cmd: &mut Command, parent: &Path, tmp: &Path) -> io::Result<PathBuf> {
    let home = if is_root() {
        let identity = lookup()?.ok_or_else(conflict)?;
        let home = private_directory(parent, "home", identity)?;
        restrict(cmd, &home, identity);
        home
    } else {
        cmd.env_clear()
            .env("PATH", PATH)
            .env("HOME", parent)
            .current_dir(parent);
        parent.to_owned()
    };
    cmd.env("TMPDIR", tmp).env("XDG_RUNTIME_DIR", tmp);
    Ok(home)
}

pub(super) fn share_authority(file: &fs::File) -> io::Result<()> {
    if is_root() {
        let Identity { uid, gid } = lookup()?.ok_or_else(conflict)?;
        std::os::unix::fs::fchown(file, Some(uid), Some(gid))?;
    }
    Ok(())
}

fn restrict(cmd: &mut Command, home: &Path, Identity { uid, gid }: Identity) {
    cmd.env_clear()
        .env("PATH", PATH)
        .env("LANG", "C.UTF-8")
        .env("HOME", home)
        .env("USER", USER)
        .env("LOGNAME", USER)
        .current_dir(home)
        .gid(gid)
        .uid(uid);
    // SAFETY: only async-signal-safe identity checks run between fork and exec.
    // Refuse to start if a restricted container could not clear inherited groups.
    unsafe {
        cmd.pre_exec(move || {
            if libc::getuid() != uid
                || libc::geteuid() != uid
                || libc::getgid() != gid
                || libc::getegid() != gid
                || libc::getgroups(0, std::ptr::null_mut()) != 0
            {
                return Err(io::Error::from_raw_os_error(libc::EPERM));
            }
            Ok(())
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chrome_sockets_fit_and_runtime_cleanup_preserves_profile() -> io::Result<()> {
        use std::os::unix::net::UnixListener;

        let profile = tempfile::tempdir_in("/tmp")?;
        let id = "33333333-3333-3333-3333-333333333333";
        let parent = profile
            .path()
            .join("gpt-images/remote-browser")
            .join(id)
            .join(id);
        fs::create_dir_all(&parent)?;
        let mut cmd = Command::new("/bin/true");
        // SAFETY: these calls only query this test process's identity.
        let identity = unsafe {
            Identity {
                uid: libc::geteuid(),
                gid: libc::getegid(),
            }
        };
        let (home, runtime) = configure_as(&mut cmd, &parent, Some(identity))?;
        assert_eq!(parent.join("home"), home);
        let tmp = cmd
            .get_envs()
            .find(|(key, _)| *key == "TMPDIR")
            .and_then(|(_, value)| value)
            .map(PathBuf::from)
            .unwrap();
        let socket = ".com.google.Chrome.123456/SingletonSocket";
        fs::create_dir(home.join(".com.google.Chrome.123456"))?;
        let old = UnixListener::bind(home.join(socket)).unwrap_err();
        assert_eq!(old.kind(), io::ErrorKind::InvalidInput);
        assert_eq!(fs::metadata(&tmp)?.permissions().mode() & 0o777, 0o700);
        fs::create_dir(tmp.join(".com.google.Chrome.123456"))?;
        let listener = UnixListener::bind(tmp.join(socket))?;
        drop(listener);
        drop(runtime);
        assert!(!tmp.exists());
        assert!(home.is_dir());
        Ok(())
    }

    #[test]
    fn reject_colliding_privileged_or_login_accounts() {
        let passwd = format!("{USER}:x:997:996:{COMMENT}:{HOME}:/usr/sbin/nologin");
        let group = format!("{USER}:x:996:");
        let shadow = format!("{USER}:!:19000::::::");
        assert_eq!(
            validate(&passwd, &group, &shadow).unwrap(),
            Identity { uid: 997, gid: 996 }
        );
        for bad in [
            passwd.replace("997", "0"),
            passwd.replace(COMMENT, "different"),
            passwd.replace("/usr/sbin/nologin", "/bin/sh"),
            format!("{passwd}\nother:x:997:12:x:/:/bin/false"),
        ] {
            assert!(validate(&bad, &group, &shadow).is_err());
        }
        assert!(validate(&passwd, "root:x:0:", &shadow).is_err());
        assert!(validate(&passwd, &group, &shadow.replace('!', "")).is_err());
    }
}
