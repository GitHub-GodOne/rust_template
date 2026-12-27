//! Chrome started by an elevated Windows server can spawn a medium-integrity
//! browser and exit before that browser publishes DevToolsActivePort.
//! Follow only our own direct child with the original per-session profile.
use crate::services::child_processes::{self, Tracked};
use std::{
    ffi::{OsStr, OsString},
    io,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    path::Path,
    time::Duration,
};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
use windows_sys::Win32::{
    Foundation::{WAIT_OBJECT_0, WAIT_TIMEOUT},
    System::Threading::{
        GetExitCodeProcess, OpenProcess, TerminateProcess, WaitForSingleObject,
        PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA, PROCESS_SYNCHRONIZE,
        PROCESS_TERMINATE,
    },
};

fn matches_browser(cmd: &[OsString], profile: &OsStr) -> bool {
    cmd.iter().any(|arg| arg == profile)
        && (cmd
            .iter()
            .any(|arg| arg == "--disable-features=CalculateNativeWinOcclusion")
            || (cmd
                .iter()
                .any(|arg| arg == "--remote-debugging-address=127.0.0.1")
                && cmd.iter().any(|arg| arg == "--remote-debugging-port=0")))
        && cmd.iter().any(|arg| arg == "--do-not-de-elevate")
        && !cmd
            .iter()
            .any(|arg| arg.as_encoded_bytes().starts_with(b"--type="))
}

pub(super) struct Relaunched {
    pub(super) pid: u32,
    handle: OwnedHandle,
    _tracked: Tracked,
}

impl Relaunched {
    pub(super) fn find(
        launcher: u32,
        executable: &Path,
        profile: &OsStr,
    ) -> io::Result<Option<Self>> {
        let parent = Pid::from_u32(launcher);
        let mut system = System::new();
        system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing(),
        );
        // Read command lines only for the launcher's immediate children. Never
        // select a browser by name alone or use a PID supplied by a web page.
        let candidates: Vec<_> = system
            .processes()
            .values()
            .filter(|process| process.parent() == Some(parent))
            .map(sysinfo::Process::pid)
            .collect();
        for pid in candidates {
            // Keep a handle while validating the process and until cleanup.
            let access = PROCESS_QUERY_LIMITED_INFORMATION
                | PROCESS_SYNCHRONIZE
                | PROCESS_SET_QUOTA
                | PROCESS_TERMINATE;
            // SAFETY: OpenProcess returns either NULL or a new, non-inheritable handle.
            let raw = unsafe { OpenProcess(access, 0, pid.as_u32()) };
            if raw.is_null() {
                continue;
            }
            // SAFETY: the new handle was checked above, ownership is transferred once.
            let handle = unsafe { OwnedHandle::from_raw_handle(raw) };
            system.refresh_processes_specifics(
                ProcessesToUpdate::Some(&[pid]),
                true,
                ProcessRefreshKind::nothing()
                    .with_exe(UpdateKind::Always)
                    .with_cmd(UpdateKind::Always),
            );
            let Some(process) = system.process(pid) else {
                continue;
            };
            if process.parent() != Some(parent)
                || !process.exe().is_some_and(|path| {
                    path.as_os_str()
                        .eq_ignore_ascii_case(executable.as_os_str())
                })
                || !matches_browser(process.cmd(), profile)
            {
                continue;
            }
            let tracked = child_processes::track_relaunched(pid.as_u32(), &handle);
            let browser = Self {
                pid: pid.as_u32(),
                handle,
                _tracked: tracked,
            };
            if browser.exit_code()?.is_none() {
                return Ok(Some(browser));
            }
        }
        Ok(None)
    }

    pub(super) fn exit_code(&self) -> io::Result<Option<i32>> {
        let mut code = 0;
        let handle = self.handle.as_raw_handle();
        // SAFETY: the handle is owned, has query and synchronize rights, and
        // the code points to writable storage during the call.
        unsafe {
            match WaitForSingleObject(handle, 0) {
                WAIT_TIMEOUT => Ok(None),
                WAIT_OBJECT_0 if GetExitCodeProcess(handle, &raw mut code) != 0 => {
                    Ok(Some(i32::from_ne_bytes(code.to_ne_bytes())))
                }
                _ => Err(io::Error::last_os_error()),
            }
        }
    }

    pub(super) async fn finish(&self) {
        // Browser.close normally shuts down all processes before this expires.
        for _ in 0..40 {
            if !matches!(self.exit_code(), Ok(None)) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        // SAFETY: only terminate the verified process through its owned handle.
        unsafe { TerminateProcess(self.handle.as_raw_handle(), 1) };
        for _ in 0..20 {
            if !matches!(self.exit_code(), Ok(None)) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_follows_the_exact_relaunched_browser() {
        let profile = OsStr::new("--user-data-dir=private-one");
        let mut args = vec![
            OsString::from("--remote-debugging-address=127.0.0.1"),
            OsString::from("--remote-debugging-port=0"),
            profile.to_owned(),
            OsString::from("--do-not-de-elevate"),
        ];
        assert!(matches_browser(&args, profile));
        assert!(!matches_browser(
            &args,
            OsStr::new("--user-data-dir=private")
        ));
        args.push(OsString::from("--type=renderer"));
        assert!(!matches_browser(&args, profile));
        args.truncate(3);
        assert!(!matches_browser(&args, profile));
    }
}
