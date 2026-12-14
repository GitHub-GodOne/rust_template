use std::time::Duration;

use loco_rs::{app::AppContext, mailer::Email};
use serde::{Deserialize, Serialize};
use validator::ValidateEmail;

use crate::errors::{ApiError, ApiResult};

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum MailProvider {
    #[default]
    Smtp,
    Resend,
}

impl MailProvider {
    pub(crate) fn configured(ctx: &AppContext) -> ApiResult<Self> {
        match ctx
            .config
            .settings
            .as_ref()
            .and_then(|s| s.get("mail_provider"))
            .cloned()
            .or_else(|| {
                std::env::var("MAIL_PROVIDER")
                    .ok()
                    .map(serde_json::Value::String)
            }) {
            None => Ok(Self::Smtp),
            Some(value) => serde_json::from_value(value).map_err(|_| {
                ApiError::bad_request("settings.mail_provider 仅支持 smtp 或 resend")
                    .with_code("MAIL_PROVIDER_INVALID")
            }),
        }
    }
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct DeliveryReceipt {
    pub provider: MailProvider,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_id: Option<String>,
}

pub(crate) async fn submit(
    ctx: &AppContext,
    provider: MailProvider,
    email: &Email,
) -> ApiResult<DeliveryReceipt> {
    let message_id = match provider {
        MailProvider::Smtp => {
            let smtp = ctx
                .config
                .mailer
                .as_ref()
                .filter(|m| !m.stub)
                .and_then(|m| m.smtp.as_ref())
                .filter(|s| s.enable);
            let (Some(smtp), Some(sender)) = (smtp, &ctx.mailer) else {
                return Err(ApiError::bad_request(
                    "请在当前环境的配置文件中启用 mailer.smtp，并关闭 mailer.stub",
                )
                .with_code("SMTP_NOT_CONFIGURED"));
            };
            let from = super::auth::AuthMailer::configured_sender(ctx)
                .filter(|s| s.validate_email())
                .ok_or_else(|| {
                    ApiError::bad_request("请在 settings.mail_from 填写服务商允许的发件邮箱")
                        .with_code("SMTP_FROM_REQUIRED")
                })?;
            let mut email = email.clone();
            email.from = Some(from.to_owned());
            sender.mail(&email).await.map_err(|err| {
                tracing::warn!(smtp_host = %smtp.host, smtp_port = smtp.port,
                    trace_id = ?crate::middleware::access_log::request_id(), error = %err, "SMTP submission failed");
                ApiError::internal(format!("SMTP 投递失败（{}:{}），请检查连接、STARTTLS、SMTP 授权码和发件人权限", smtp.host, smtp.port))
                    .with_code("SMTP_DELIVERY_FAILED")
            })?;
            None
        }
        MailProvider::Resend => {
            if ctx.config.mailer.as_ref().is_some_and(|m| m.stub) {
                return Err(
                    ApiError::bad_request("当前环境启用了 mailer.stub，无法对外投递")
                        .with_code("MAIL_STUB_ENABLED"),
                );
            }
            let token = std::env::var("RESEND_API_KEY")
                .ok()
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| {
                    ApiError::bad_request("请为后台进程设置 RESEND_API_KEY")
                        .with_code("RESEND_NOT_CONFIGURED")
                })?;
            let from = std::env::var("RESEND_FROM").ok().filter(|s| !s.trim().is_empty())
                .or_else(|| ctx.config.settings.as_ref()?.get("mail_from")?.as_str().map(str::to_owned))
                .filter(|s| s.trim().validate_email()).ok_or_else(|| ApiError::bad_request(
                    "请在 RESEND_FROM 或 settings.mail_from 填写已在 Resend 验证域名下的发件邮箱").with_code("RESEND_FROM_REQUIRED"))?;
            Some(
                send_resend(
                    "https://api.resend.com/emails",
                    token.trim(),
                    from.trim(),
                    email,
                )
                .await?,
            )
        }
    };
    Ok(DeliveryReceipt {
        provider,
        message_id,
    })
}

async fn send_resend(endpoint: &str, token: &str, from: &str, email: &Email) -> ApiResult<String> {
    #[derive(Deserialize)]
    struct Accepted {
        id: uuid::Uuid,
    }

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!(
            env!("CARGO_PKG_NAME"),
            "/",
            env!("CARGO_PKG_VERSION")
        ))
        .build()
        .map_err(|_| ApiError::internal("Resend HTTP 客户端初始化失败"))?;
    let response = client.post(endpoint).bearer_auth(token).json(&serde_json::json!({
        "from": from, "to": [&email.to], "subject": &email.subject, "text": &email.text, "html": &email.html,
    })).send().await.map_err(|_| ApiError::internal("未收到 Resend 响应，请在 Resend 的 Emails 记录中核对投递状态").with_code("RESEND_NETWORK_ERROR"))?;
    let status = response.status();
    if !status.is_success() {
        let hint = match status.as_u16() {
            401 | 403 => "请检查 API Key、发送权限和已验证的发件域名",
            422 => "请检查收发件邮箱及邮件内容",
            429 => "请检查发送频率和额度",
            _ => "请检查 Resend 的请求日志",
        };
        return Err(
            ApiError::internal(format!("Resend 返回 HTTP {}，{hint}", status.as_u16()))
                .with_code("RESEND_DELIVERY_FAILED"),
        );
    }
    let accepted = response.json::<Accepted>().await.map_err(|_| {
        ApiError::internal("Resend 未返回有效的邮件 ID，请在 Resend 的 Emails 记录中核对投递状态")
            .with_code("RESEND_INVALID_RECEIPT")
    })?;
    Ok(accepted.id.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{http::HeaderMap, routing::post, Json, Router};
    use serde_json::{json, Value};

    #[tokio::test]
    async fn resend_reports_provider_acceptance_only_with_a_receipt() {
        let router = Router::new()
            .route(
                "/emails",
                post(|headers: HeaderMap, Json(body): Json<Value>| async move {
                    assert_eq!(headers["authorization"], "Bearer fixture");
                    assert_eq!(
                        body,
                        json!({"from":"mail@example.test","to":["to@example.test"],
                    "subject":"Welcome Alice","html":"<b>Alice</b>","text":"Alice"})
                    );
                    Json(json!({"id":"8b89115a-2516-45f5-bd80-79b5cdc9e101"}))
                }),
            )
            .route(
                "/refused",
                post(|| async { axum::http::StatusCode::FORBIDDEN }),
            )
            .route("/incomplete", post(|| async { Json(json!({})) }));
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", socket.local_addr().unwrap());
        let server = tokio::spawn(async move { axum::serve(socket, router).await.unwrap() });
        let email = Email {
            to: "to@example.test".into(),
            subject: "Welcome Alice".into(),
            html: "<b>Alice</b>".into(),
            text: "Alice".into(),
            ..Default::default()
        };
        let call = |path| send_resend(path, "fixture", "mail@example.test", &email);
        let endpoint = format!("{base}/emails");
        assert_eq!(
            call(&endpoint).await.unwrap(),
            "8b89115a-2516-45f5-bd80-79b5cdc9e101"
        );
        let refused = format!("{base}/refused");
        assert_eq!(
            call(&refused).await.unwrap_err().code(),
            "RESEND_DELIVERY_FAILED"
        );
        let incomplete = format!("{base}/incomplete");
        assert_eq!(
            call(&incomplete).await.unwrap_err().code(),
            "RESEND_INVALID_RECEIPT"
        );
        server.abort();
    }
}
