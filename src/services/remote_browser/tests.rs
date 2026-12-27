use super::{process, DevTools, STANDARD};
use anyhow::{ensure, Context, Result};
use axum::{response::Html, routing::get, Router};
use base64::Engine;
use serde_json::json;
use std::time::Duration;
use tokio::{net::TcpListener, time::timeout};

#[tokio::test]
#[ignore = "Requires an installed Chromium-based browser and a non-root Linux account"]
async fn headless_browser_smoke() -> Result<()> {
    ensure!(
        !process::needs_service_account(),
        "run as a non-root service user"
    );
    let exe = process::executable().context("install Chromium or set REMOTE_BROWSER_BIN")?;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}/", listener.local_addr()?);
    let site = Router::new().route("/", get(|| async {
        Html("<!doctype html><title>Remote test</title><body style='background:#657ed4'>Hello</body>")
    }));
    let server = tokio::spawn(async move { axum::serve(listener, site).await });
    let mut browser = process::Browser::launch(&exe)?;
    let result = timeout(Duration::from_secs(30), async {
        let endpoint = timeout(Duration::from_secs(15), browser.endpoint())
            .await
            .context("missing DevTools endpoint")??;
        let mut cdp = timeout(Duration::from_secs(5), DevTools::open(&endpoint))
            .await
            .context("initializing tab")??;
        // Match the viewer sequence. Chromium can send an initial blank frame
        // before navigation. Acknowledge it too, or the stream can stall.
        cdp.start_frames().await?;
        cdp.send(
            "Emulation.setDeviceMetricsOverride",
            super::metrics(960, 680),
        )
        .await?;
        cdp.send("Page.navigate", json!({"url":url})).await?;
        let mut navigated = false;
        loop {
            let event = timeout(Duration::from_secs(8), cdp.receive())
                .await
                .with_context(|| format!("waiting for frame, navigated={navigated}"))??;
            ensure!(event.get("error").is_none(), "browser rejected a command");
            if event["method"] == "Page.frameNavigated" && event["params"]["frame"]["url"] == url {
                navigated = true;
            }
            if event["method"] == "Page.screencastFrame" {
                let frame = &event["params"];
                let jpeg = STANDARD.decode(frame["data"].as_str().context("missing frame")?)?;
                ensure!(
                    jpeg.starts_with(&[0xff, 0xd8]) && jpeg.ends_with(&[0xff, 0xd9]),
                    "expected JPEG"
                );
                cdp.send(
                    "Page.screencastFrameAck",
                    json!({"sessionId":frame["sessionId"]}),
                )
                .await?;
                if navigated {
                    break;
                }
            }
        }
        cdp.send("Browser.close", json!({})).await?;
        Ok(())
    })
    .await;
    server.abort();
    browser.finish().await;
    result.context("headless browser did not return a frame")?
}

#[test]
fn diagnostic_reports_exit_codes_without_recording_protocol_details() {
    use super::{diagnostic, Failure};

    let err = anyhow::Error::new(Failure::Exited(Some(17)));
    let (failure, reason) = diagnostic(&err);
    assert_eq!(failure.code(), "exited");
    assert!(reason.contains("17"));
    let err = anyhow::anyhow!("private URL and page content").context(Failure::Handshake);
    let (failure, reason) = diagnostic(&err);
    assert_eq!(failure.code(), "handshake");
    assert!(!reason.contains("private"));
    let err = anyhow::Error::new(std::io::Error::from_raw_os_error(5)).context(Failure::Launch);
    let (failure, reason) = diagnostic(&err);
    assert_eq!(failure.code(), "launch");
    assert!(reason.contains('5'));
}

// A separate test process stands in for the browser after Windows relaunch.
// Arguments after "--" are filters to libtest, not commands for a browser.
#[cfg(windows)]
#[test]
#[ignore = "Child process for follows_only_its_private_child"]
fn handoff_child() {
    if std::env::var_os("GPT_TEST_HANDOFF_CHILD").is_some() {
        std::thread::sleep(Duration::from_secs(15));
    }
}

#[cfg(windows)]
#[tokio::test]
async fn follows_only_its_private_child() -> Result<()> {
    use super::windows::Relaunched;
    use std::{ffi::OsStr, process::Stdio};

    let exe = std::env::current_exe()?;
    let profile = format!("--user-data-dir=test-{}", uuid::Uuid::new_v4());
    let mut child = tokio::process::Command::new(&exe)
        .args([
            "--ignored",
            "--exact",
            concat!(module_path!(), "::handoff_child")
                .split_once("::")
                .unwrap()
                .1,
            "--",
            "--headless",
            "--remote-debugging-address=127.0.0.1",
            "--remote-debugging-port=0",
            "--do-not-de-elevate",
            &profile,
        ])
        .env("GPT_TEST_HANDOFF_CHILD", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()?;
    let parent = std::process::id();
    assert!(Relaunched::find(parent, &exe, OsStr::new("--user-data-dir=other"))?.is_none());
    let found = Relaunched::find(parent, &exe, OsStr::new(&profile))?
        .context("did not find the replacement process")?;
    assert_eq!(found.exit_code()?, None);
    child.kill().await?;
    assert!(found.exit_code()?.is_some());
    Ok(())
}

#[tokio::test]
#[ignore = "Requires installed Chromium and a non-root Linux account"]
async fn tabs_survive_a_viewer_disconnect() -> Result<()> {
    ensure!(!process::needs_service_account(), "run as non-root");
    let exe = process::executable().context("missing browser")?;
    let mut browser = process::Browser::launch(&exe)?;
    let result = timeout(Duration::from_secs(20), async {
        let endpoint = browser.endpoint().await?;
        let mut cdp = DevTools::open(&endpoint).await?;
        let original = cdp.target.clone();
        let other = cdp.new_page().await?;
        cdp.activate(&other).await?;
        assert_ne!(other, original);
        assert!(cdp.activate("another-browser").await.is_err());
        assert_eq!(cdp.target, other);
        drop(cdp);
        let mut resumed = DevTools::resume(&endpoint, Some(&other)).await?;
        assert_eq!(resumed.tabs.len(), 2);
        assert_eq!(resumed.target, other);
        resumed.activate(&original).await?;
        assert_eq!(resumed.target, original);
        resumed.send("Browser.close", json!({})).await?;
        Ok::<(), anyhow::Error>(())
    })
    .await;
    browser.finish().await;
    result?
}
