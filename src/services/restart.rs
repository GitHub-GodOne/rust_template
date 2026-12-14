//! Restart only the same server binary with its original arguments.
use std::{
    env, io,
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
};
use tokio::sync::Notify;

static REQUESTED: AtomicBool = AtomicBool::new(false);
static SIGNAL: Notify = Notify::const_new();

pub fn pending() -> bool {
    REQUESTED.load(Ordering::Acquire)
}

pub fn schedule() {
    if !REQUESTED.swap(true, Ordering::AcqRel) {
        tokio::spawn(async {
            // Let the HTTP response reach the browser before dropping sockets.
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            SIGNAL.notify_one();
        });
    }
}

pub(crate) async fn wait() {
    SIGNAL.notified().await;
}

/// Called from main only after the old runtime has released its listeners.
pub fn relaunch() -> io::Result<()> {
    let mut command = Command::new(env::current_exe()?);
    command.args(env::args_os().skip(1));
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        Err(command.exec())
    }
    #[cfg(not(unix))]
    {
        command.spawn().map(|_| ())
    }
}
