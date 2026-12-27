//! A read-only, short-lived remote browser. No interactive browser profile,
//! cookies, downloads, operator tabs or model-supplied scripts are reused.
mod egress;
pub(crate) use egress::public as is_public_address;
use super::{
    devtools::{self, DevTools},
    process,
};
use anyhow::{bail, ensure, Context, Result};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use serde_json::{json, Value};
use std::time::Duration;
use tokio::{
    sync::Semaphore,
    time::{sleep, timeout},
};
use url::Url;

static SLOTS: Semaphore = Semaphore::const_new(2);

pub(crate) async fn read(
    address: &str,
    results: Option<usize>,
    trust_fake_ip: bool,
) -> Result<String> {
    let url = egress::checked(address)?;
    let _slot = timeout(Duration::from_secs(3), SLOTS.acquire())
        .await
        .context("浏览器繁忙，请稍后再试")??;
    let path = process::executable().context("未找到 Chromium 浏览器，请先完成远程浏览器安装")?;
    super::prepare_account()
        .await
        .context("无法初始化浏览器低权限账号")?;
    let filter = egress::Filter::start(trust_fake_ip)
        .await
        .context("无法创建浏览器网络通道")?;
    let mut browser =
        process::Browser::reader(&path, &filter.url).context("无法启动临时远程浏览器")?;
    let result = timeout(Duration::from_secs(30), async {
        let endpoint = browser.endpoint().await.context("远程浏览器启动失败")?;
        let snapshot = visit(&endpoint, &url, results).await;
        let _ = devtools::close_browser(&endpoint).await;
        if snapshot.is_err() && filter.blocked_fake_ip() {
            bail!("服务器 DNS 返回了保留地址。仅在服务器使用可信 Fake-IP 代理时，在系统设置 → Claurst 启用兼容模式。");
        }
        snapshot
    })
    .await;
    browser.finish().await;
    result.context("读取网页超时，请检查服务器网络")?
}

async fn visit(endpoint: &str, url: &Url, results: Option<usize>) -> Result<String> {
    let mut client = DevTools::resume(endpoint, None)
        .await
        .context("连接远程浏览器失败")?;
    client.call("Network.setBlockedURLs",json!({"urls":["file:*","chrome:*","edge:*","devtools:*","ftp:*","http:*","ws:*","wss:*"]})).await?;
    let nav = client
        .call("Page.navigate", json!({"url":url.as_str()}))
        .await?;
    if let Some(code) = nav["errorText"].as_str() {
        bail!("网页无法打开（{code}），请检查地址、证书或服务器网络");
    }
    let mut page = Value::Null;
    for _ in 0..30 {
        sleep(Duration::from_millis(300)).await;
        let result=client.call("Runtime.evaluate",json!({
            "expression":include_str!("reading/extract.js"),"returnByValue":true,"awaitPromise":false
        })).await?;
        let current = &result["result"]["value"];
        if current["url"] == "about:blank" || !current["url"].is_string() {
            continue;
        }
        egress::checked(current["url"].as_str().unwrap_or_default())?;
        let ready = current["ready"] == true
            && if results.is_some() {
                current["links"].as_array().is_some_and(|links| {
                    links.iter().any(|link| {
                        link["title"]
                            .as_str()
                            .is_some_and(|title| !title.trim().is_empty())
                    })
                })
            } else {
                current["body"]
                    .as_str()
                    .is_some_and(|v| !v.trim().is_empty())
            };
        page = current.clone();
        if ready {
            break;
        }
    }
    if let Some(count) = results {
        #[cfg(test)]
        eprintln!(
            "Search page {:?}, {} links",
            page["title"],
            page["links"].as_array().map_or(0, Vec::len)
        );
        return extract_results(&page, count);
    }
    let body = page["body"].as_str().unwrap_or_default().trim();
    ensure!(!body.is_empty(), "网页无可读正文，可能需要登录或验证");
    Ok(format!(
        "{}\n{}\n{}",
        page["title"].as_str().unwrap_or_default(),
        page["url"].as_str().unwrap_or_default(),
        body
    ))
}

fn link(raw: &str) -> Option<Url> {
    let url = egress::checked(raw).ok()?;
    let domain = url.domain()?;
    let param = |key: &str| {
        url.query_pairs()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.into_owned())
    };
    if domain.ends_with(".bing.com") && url.path() == "/ck/a" {
        // Some locales return opaque redirect ids instead of an encoded URL.
        if let Some(encoded) = param("u") {
            if let Some(value) = encoded.strip_prefix("a1") {
                let raw = URL_SAFE_NO_PAD.decode(value.trim_end_matches('=')).ok()?;
                return egress::checked(std::str::from_utf8(&raw).ok()?).ok();
            }
            if encoded.starts_with("https://") {
                return egress::checked(&encoded).ok();
            }
        }
    }
    if (domain == "duckduckgo.com" || domain.ends_with(".duckduckgo.com"))
        && url.path().starts_with("/l/")
    {
        return egress::checked(&param("uddg")?).ok();
    }
    Some(url)
}

fn extract_results(page: &Value, count: usize) -> Result<String> {
    let mut seen = std::collections::HashSet::new();
    let mut items = Vec::new();
    for item in page["links"].as_array().into_iter().flatten() {
        let Some(url) = item["url"].as_str().and_then(link) else {
            continue;
        };
        let title = item["title"].as_str().unwrap_or_default().trim();
        if title.is_empty() || !seen.insert(url.to_string()) {
            continue;
        }
        items.push(format!(
            "{}\n{}\n{}",
            title,
            url,
            item["summary"].as_str().unwrap_or_default()
        ));
        if items.len() >= count.clamp(1, 10) {
            break;
        }
    }
    if items.is_empty() {
        bail!("搜索页面没有返回可用结果，可能遇到访问验证。可在系统设置中更换搜索引擎。");
    }
    Ok(items.join("\n\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn extract_only_unique_web_links() {
        let encoded = URL_SAFE_NO_PAD.encode("https://rust-lang.org/");
        assert_eq!(
            link(&format!("https://www.bing.com/ck/a?!&&u=a1{encoded}"))
                .unwrap()
                .as_str(),
            "https://rust-lang.org/"
        );
        let data = json!({"links":[{"url":"javascript:alert(1)","title":"invalid"},{"url":"https://duckduckgo.com/l/?uddg=https%3A%2F%2Frust-lang.org%2F","title":"Rust"},{"url":"https://rust-lang.org/","title":"duplicate"}]});
        assert_eq!(
            extract_results(&data, 5).unwrap(),
            "Rust\nhttps://rust-lang.org/\n"
        );
    }
    #[tokio::test]
    #[ignore = "Requires an installed browser and public Internet access"]
    async fn public_browser_smoke() {
        smoke(false).await;
    }
    #[tokio::test]
    #[ignore = "Requires a trusted Fake-IP proxy and public Internet access"]
    async fn fake_ip_browser_smoke() {
        smoke(true).await;
    }
    async fn smoke(fake_ip: bool) {
        let text = read("https://rust-lang.org/", None, fake_ip).await.unwrap();
        assert!(text.contains("Rust"));
        for addr in [
            "https://www.bing.com/search?q=Rust+programming+language",
            "https://html.duckduckgo.com/html/?q=Rust+programming+language",
            "https://www.baidu.com/s?wd=Rust+programming+language",
        ] {
            match read(addr, Some(3), fake_ip).await {
                Ok(s) => {
                    println!("{} returned {} characters", addr, s.len());
                    if s.to_ascii_lowercase().contains("rust") {
                        return;
                    }
                }
                Err(err) => println!("{addr} {err}"),
            }
        }
        panic!("No public search engine returned usable results");
    }
}
