use anyhow::{Context, Result, ensure};
use desktop_theme::diagnostics::{RequestFailure, new_id};
use reqwest::{
    StatusCode, Url,
    blocking::{Client, Response},
    redirect::Policy,
};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::Value;
use std::{
    error::Error as _,
    io::{ErrorKind, Read},
    time::Duration,
};

pub fn client(agent: &'static str) -> Result<Client> {
    Ok(Client::builder()
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(25))
        .redirect(Policy::none())
        .user_agent(agent)
        .build()?)
}

#[derive(Deserialize)]
struct Envelope {
    success: bool,
    #[serde(default)]
    code: String,
    #[serde(default)]
    message: String,
    data: Option<Value>,
}

#[derive(Debug)]
pub struct ReauthRequired;
impl std::fmt::Display for ReauthRequired {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("此操作需要确认当前账户密码")
    }
}
impl std::error::Error for ReauthRequired {}

pub struct TracedResponse {
    pub response: Response,
    pub request: RequestFailure,
}

fn connection_reason(error: &reqwest::Error) -> &'static str {
    if error.is_timeout() {
        return "连接或等待响应超时";
    }
    let mut cause = error.source();
    while let Some(source) = cause {
        if let Some(io) = source.downcast_ref::<std::io::Error>() {
            match io.kind() {
                ErrorKind::ConnectionRefused => return "目标端口拒绝连接",
                ErrorKind::ConnectionReset
                | ErrorKind::ConnectionAborted
                | ErrorKind::BrokenPipe => return "连接中途断开",
                ErrorKind::NetworkUnreachable | ErrorKind::HostUnreachable => {
                    return "目标网络或主机不可达";
                }
                _ => {}
            }
        }
        cause = source.source();
    }
    if error.is_connect() {
        "无法建立连接，请检查地址、DNS、代理或 TLS 配置"
    } else {
        "未收到 HTTP 响应，请检查网络及服务端日志"
    }
}

pub fn send(builder: reqwest::blocking::RequestBuilder) -> Result<TracedResponse> {
    let id = new_id();
    let (client, request) = builder.header("x-request-id", id.to_string()).build_split();
    let request = request.map_err(reqwest::Error::without_url)?;
    let origin = request.url().origin().ascii_serialization();
    let mut metadata = RequestFailure {
        id,
        code: "NETWORK_ERROR".into(),
        service: format!("{} {}", request.method(), request.url().path()),
        status: None,
        network: None,
        message: String::new(),
    };
    match client.execute(request) {
        Ok(response) => {
            metadata.status = Some(response.status().as_u16());
            if let Some(id) = response
                .headers()
                .get("x-request-id")
                .and_then(|h| h.to_str().ok())
                .and_then(|id| id.parse().ok())
            {
                metadata.id = id;
            }
            Ok(TracedResponse {
                response,
                request: metadata,
            })
        }
        Err(e) => {
            let reason = format!("{} · {}", origin, connection_reason(&e));
            metadata.message = format!("无法与服务器通信：{reason}");
            metadata.network = Some(reason);
            Err(metadata.into())
        }
    }
}
impl TracedResponse {
    pub fn unpack<T: DeserializeOwned>(self) -> Result<T> {
        self.decode(None, |value| Ok(serde_json::from_value(value)?))
    }

    pub fn sample<T>(self, parse: impl FnOnce(&Value) -> Result<T>) -> Result<T> {
        self.decode(Some(4 * 1024 * 1024), |value| parse(&value))
    }

    fn decode<T>(self, limit: Option<u64>, parse: impl FnOnce(Value) -> Result<T>) -> Result<T> {
        let Self {
            response,
            mut request,
        } = self;
        let status = response.status();
        let decoded = (|| -> Result<T> {
            let body: Envelope = if let Some(limit) = limit {
                let mut bytes = Vec::new();
                response.take(limit + 1).read_to_end(&mut bytes)?;
                ensure!(
                    bytes.len() as u64 <= limit,
                    "试查响应超过 4 MiB，请缩小查询范围"
                );
                serde_json::from_slice(&bytes).context("服务响应格式错误")?
            } else {
                response
                    .json()
                    .map_err(reqwest::Error::without_url)
                    .context("服务响应格式错误")?
            };
            if !status.is_success() || !body.success {
                request.code = if body.code.is_empty() {
                    format!("HTTP_{}", status.as_u16())
                } else {
                    body.code
                };
                anyhow::bail!(
                    "{}",
                    if body.message.is_empty() {
                        status.to_string()
                    } else {
                        body.message
                    }
                );
            }
            parse(body.data.unwrap_or(Value::Null))
        })();
        decoded.map_err(|err| {
            if request.code == "NETWORK_ERROR" {
                request.code = "RESPONSE_FORMAT".into();
            }
            request.message = format!("{err:#}");
            if status == StatusCode::FORBIDDEN && request.code == "REAUTH_REQUIRED" {
                anyhow::Error::new(request).context(ReauthRequired)
            } else {
                request.into()
            }
        })
    }
}

pub fn api_base(input: &str) -> Result<Url> {
    let mut url = Url::parse(input.trim()).context("请输入完整的服务器地址")?;
    ensure!(
        matches!(url.scheme(), "http" | "https")
            && url.host().is_some()
            && url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none(),
        "服务器地址必须是 HTTP 或 HTTPS 地址，可包含部署路径"
    );
    let path = format!("{}/api/", url.path().trim_end_matches('/'));
    url.set_path(&path);
    Ok(url)
}
