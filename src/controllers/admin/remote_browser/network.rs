//! Network checks are explicit and scoped to a signed-in browser operator.
//! Never forward the viewer URL, browser cookies, response body or proxy credentials.
use super::*;
use reqwest::{redirect::Policy, Client};
use std::time::Instant;
use tokio::sync::Semaphore;

static RUNNING: Semaphore = Semaphore::const_new(4);

pub(super) fn proxy(raw: Option<&str>) -> ApiResult<Option<String>> {
    let Some(raw) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let invalid = || {
        ApiError::bad_request(
            "代理请填写 http、https 或 socks5 地址和端口，不要包含账号、密码或路径",
        )
    };
    if raw.len() > 320
        || raw.chars().any(|c| c.is_whitespace() || c.is_control())
        || raw.contains(['@', '\\', ',', ';', '?', '#', '%'])
    {
        return Err(invalid());
    }
    let (scheme, authority) = raw.split_once("://").ok_or_else(invalid)?;
    let authority = authority.strip_suffix('/').unwrap_or(authority);
    let (host, port) = authority.rsplit_once(':').ok_or_else(invalid)?;
    if host.is_empty()
        || host.contains('/')
        || !matches!(scheme, "http" | "https" | "socks5")
        || !port.bytes().all(|b| b.is_ascii_digit())
    {
        return Err(invalid());
    }
    let port = port
        .parse::<u16>()
        .ok()
        .filter(|p| *p != 0)
        .ok_or_else(invalid)?;
    let parsed = url::Url::parse(&format!("http://{host}:{port}")).map_err(|_| invalid())?;
    let host = parsed.host_str().ok_or_else(invalid)?;
    if !host.starts_with('[')
        && !host.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
    {
        return Err(invalid());
    }
    Ok(Some(format!("{scheme}://{host}:{port}")))
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Report {
    pub proxied: bool,
    pub checked_at: String,
    pub checks: Vec<Diagnostic>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Diagnostic {
    pub host: String,
    pub elapsed_ms: u64,
    pub http_status: Option<u16>,
    /// http、timeout、dns、tls、proxy 或 connect。HTTP 仅表示已收到站点响应。
    pub result: String,
}

fn category(error: &reqwest::Error) -> &'static str {
    if error.is_timeout() {
        return "timeout";
    }
    let mut source = std::error::Error::source(error);
    while let Some(cause) = source {
        let msg = cause.to_string().to_ascii_lowercase();
        if msg.contains("dns") || msg.contains("lookup address") {
            return "dns";
        }
        if msg.contains("certificate") || msg.contains("tls") {
            return "tls";
        }
        if msg.contains("proxy") || msg.contains("tunnel") || msg.contains("socks") {
            return "proxy";
        }
        source = cause.source();
    }
    "connect"
}

async fn probe(client: &Client, host: &str) -> Diagnostic {
    let start = Instant::now();
    let response = client.head(format!("https://{host}/")).send().await;
    let (status, kind) = match response {
        Ok(resp) => (Some(resp.status().as_u16()), "http"),
        Err(e) => (None, category(&e)),
    };
    Diagnostic {
        host: host.to_owned(),
        elapsed_ms: start.elapsed().as_millis().try_into().unwrap_or(u64::MAX),
        http_status: status,
        result: kind.into(),
    }
}

/// 使用本人已保存的代理设置探测固定 HTTPS 站点。不接受自定义目标，不跟随跳转，不发送浏览器登录信息。
#[utoipa::path(post,path="/api/admin/remote-browser/diagnostics",tag="admin-remote-browser",security(("bearer_auth"=[])),
responses((status=200,body=ApiResponse<Report>),(status=403,description="需要远程浏览器使用权限和有效网页登录")))]
pub async fn diagnostics(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    session: SessionExt,
) -> ApiResult<Response> {
    let user = authorize(&ctx, &auth, CONNECT).await?;
    rbac::assert_permission(&ctx.db, user.id, VIEW).await?;
    instances::check_session(&ctx, &session, user.id).await?;
    let _permit = RUNNING
        .try_acquire()
        .map_err(|_| ApiError::bad_request("网络诊断繁忙，请稍后重试"))?;
    let config = instances::settings(&ctx, user.id).await?;
    let mut builder = Client::builder()
        .no_proxy()
        .redirect(Policy::none())
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(8));
    if let Some(address) = &config.proxy {
        // Chromium resolves SOCKS5 target names at the proxy.
        let url = address.replacen("socks5://", "socks5h://", 1);
        builder = builder
            .proxy(reqwest::Proxy::all(url).map_err(|_| ApiError::bad_request("无效的代理配置"))?);
    }
    let client = builder
        .build()
        .map_err(|_| ApiError::internal("无法初始化网络诊断"))?;
    let (a, b, c, d) = tokio::join!(
        probe(&client, "www.cloudflare.com"),
        probe(&client, "dev.meta.ai"),
        probe(&client, "auth.meta.com"),
        probe(&client, "api.meta.ai")
    );
    audit(&ctx, user.id, "diagnostics", "执行远程浏览器网络诊断").await;
    Ok(responses::ok(Report {
        proxied: config.proxy.is_some(),
        checked_at: Utc::now().to_rfc3339(),
        checks: vec![a, b, c, d],
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn proxy_is_a_single_server_without_secrets_or_flags() {
        assert_eq!(proxy(None).unwrap(), None);
        assert_eq!(proxy(Some(" ")).unwrap(), None);
        for (input, want) in [
            ("http://LOCALHOST:80/", "http://localhost:80"),
            ("https://proxy.example:443", "https://proxy.example:443"),
            ("socks5://[::1]:7890", "socks5://[::1]:7890"),
        ] {
            assert_eq!(proxy(Some(input)).unwrap().as_deref(), Some(want));
        }
        for invalid in [
            "http://user:p@host:8080",
            "socks5://host:0",
            "http://host",
            "http://x:80,path",
            "https://x:80?key=1",
            "file:///etc:80",
            "--arg",
            "http://a:80;direct://",
            "http://a:80\n--x",
            "http://x/a:80",
            "http://x:80/../",
        ] {
            assert!(proxy(Some(invalid)).is_err(), "{invalid}");
        }
    }
}
