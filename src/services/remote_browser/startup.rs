//! Linux launcher diagnostics. Never forward Chrome's stderr (it can contain URLs).
use std::{fmt, os::unix::process::ExitStatusExt, process::ExitStatus, time::Duration};
use tokio::{
    io::{AsyncRead, AsyncReadExt},
    process::ChildStderr,
    sync::oneshot,
    task::JoinHandle,
};

#[derive(Debug)]
pub(super) struct ExitDetails {
    signal: Option<i32>,
    cause: Option<&'static str>,
}

impl fmt::Display for ExitDetails {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(signal) = self.signal {
            write!(f, "，信号 {signal}")?;
        }
        if let Some(cause) = self.cause {
            write!(f, "，{cause}")?;
        }
        Ok(())
    }
}

fn classify(message: &str) -> Option<&'static str> {
    let message = message.to_ascii_lowercase();
    [
        ("socket path too long", "Chrome 临时套接字路径过长"),
        ("no usable sandbox", "没有可用的 Chrome 沙箱"),
        (
            "failed to move to new namespace",
            "系统拒绝创建沙箱命名空间",
        ),
        (
            "the suid sandbox helper binary was found",
            "Chrome 沙箱辅助程序权限异常",
        ),
        ("running as root without", "浏览器未切换到低权限账号"),
        ("error while loading shared libraries", "缺少浏览器运行库"),
        ("no space left on device", "磁盘空间或文件节点不足"),
        ("cannot allocate memory", "内存分配失败"),
        ("profile appears to be in use", "浏览器配置已被占用"),
        (
            "failed to create a processsingleton",
            "无法建立浏览器实例锁",
        ),
        (
            "chrome_crashpad_handler: --database is required",
            "无法初始化 Chrome 崩溃报告目录",
        ),
    ]
    .into_iter()
    .find_map(|(key, reason)| message.contains(key).then_some(reason))
}

async fn read_startup(reader: &mut (impl AsyncRead + Unpin)) -> Option<&'static str> {
    // Scan at most 64 KiB. Carry only a small overlap for split messages.
    let mut buffer = [0_u8; 4096];
    let mut carry = 0;
    let mut remaining = 65536;
    while remaining > 0 {
        let end = (carry + remaining).min(buffer.len());
        let count = reader.read(&mut buffer[carry..end]).await.ok()?;
        if count == 0 {
            break;
        }
        remaining -= count;
        let used = carry + count;
        let message = String::from_utf8_lossy(&buffer[..used]);
        if let Some(reason) = classify(&message) {
            return Some(reason);
        }
        if message.contains("DevTools listening on") {
            break;
        }
        carry = used.min(96);
        buffer.copy_within(used - carry..used, 0);
    }
    None
}

pub(super) struct StartupLog {
    result: Option<oneshot::Receiver<Option<&'static str>>>,
    drain: JoinHandle<()>,
}

impl StartupLog {
    pub(super) fn capture(stderr: Option<ChildStderr>) -> Self {
        let (tx, result) = oneshot::channel();
        let drain = tokio::spawn(async move {
            if let Some(mut stderr) = stderr {
                let _ = tx.send(read_startup(&mut stderr).await);
                // Draining the pipe prevents a verbose browser from blocking.
                let _ = tokio::io::copy(&mut stderr, &mut tokio::io::sink()).await;
            }
        });
        Self {
            result: Some(result),
            drain,
        }
    }

    pub(super) async fn details(&mut self, status: ExitStatus) -> ExitDetails {
        // The live viewer and the detached lifecycle check can both observe exit.
        let cause = if let Some(result) = self.result.take() {
            tokio::time::timeout(Duration::from_millis(150), result)
                .await
                .ok()
                .and_then(Result::ok)
                .flatten()
        } else {
            None
        };
        ExitDetails {
            signal: status.signal(),
            cause,
        }
    }
}

impl Drop for StartupLog {
    fn drop(&mut self) {
        self.drain.abort();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn reports_only_fixed_categories_and_signal() {
        let sample = format!("{}Socket path too long: /private/data", " ".repeat(4090));
        let cause = read_startup(&mut sample.as_bytes()).await;
        let details = ExitDetails {
            signal: Some(5),
            cause,
        };
        assert_eq!(details.to_string(), "，信号 5，Chrome 临时套接字路径过长");
        assert_eq!(classify("https://private.example/token"), None);
        assert_eq!(
            classify("No usable sandbox!"),
            Some("没有可用的 Chrome 沙箱")
        );
    }
}
