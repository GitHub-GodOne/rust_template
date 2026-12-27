//! Model discovery uses only the configured host. Never follow a redirect or
//! provider-supplied URL with credentials. Page cursors are passed as values.
use super::{
    auth, operator, preferences, private, ApiError, ApiResult, AppContext, Response, SessionExt,
};
use axum::{extract::State, Json};
use reqwest::{Client, Url};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{collections::BTreeMap, time::Duration};

#[derive(Deserialize, utoipa::ToSchema)]
pub struct Query {
    api_base: String,
    #[serde(default)]
    api_key: String,
    #[serde(default)]
    provider: String,
    #[serde(default)]
    saved_bot_key: bool,
    #[serde(default)]
    saved_workbench_key: bool,
}

pub(super) fn endpoint(base: &str) -> ApiResult<Url> {
    let invalid = || ApiError::bad_request("请填写不含凭据和查询参数的 HTTP 或 HTTPS 接口地址");
    let mut url = Url::parse(base.trim()).map_err(|_| invalid())?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(invalid());
    }
    let path = url.path().trim_end_matches('/');
    let path = ["/chat/completions", "/messages", "/responses", "/models"]
        .iter()
        .find_map(|suffix| path.strip_suffix(suffix))
        .unwrap_or(path);
    let path = if path.is_empty() { "/v1" } else { path };
    url.set_path(&format!("{path}/models"));
    Ok(url)
}

fn cursor(page: &Value) -> ApiResult<Option<(&'static str, String)>> {
    if let Some(token) = page
        .get("nextPageToken")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        return Ok(Some(("pageToken", token.to_owned())));
    }
    if page.get("has_more") == Some(&Value::Bool(true)) {
        let last = page
            .get("last_id")
            .or_else(|| page.get("data")?.as_array()?.last()?.get("id"))
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| ApiError::bad_request("模型列表分页标识缺失"))?;
        return Ok(Some(("after_id", last.to_owned())));
    }
    Ok(None)
}

async fn fetch(query: &Query) -> ApiResult<Vec<Value>> {
    let url = endpoint(&query.api_base)?;
    let client = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|_| ApiError::internal("无法初始化模型请求"))?;
    let mut result = BTreeMap::new();
    let mut next = None;
    let mut remaining = 12 * 1024 * 1024usize;
    for _ in 0..100 {
        let mut req = client.get(url.clone()).header("Accept", "application/json");
        if let Some(pair) = &next {
            req = req.query(&[pair]);
        }
        let key = query.api_key.trim();
        if !key.is_empty() {
            req = match query.provider.as_str() {
                "anthropic" => req
                    .header("x-api-key", key)
                    .header("anthropic-version", "2023-06-01"),
                "google" | "gemini" => req.header("x-goog-api-key", key),
                _ => req.bearer_auth(key),
            };
        }
        let mut res = req
            .send()
            .await
            .map_err(|_| ApiError::bad_request("无法连接模型服务，请检查地址和服务器网络"))?;
        if !res.status().is_success() {
            return Err(ApiError::bad_request(format!(
                "模型服务返回 HTTP {}，请检查接口地址、提供商和密钥",
                res.status().as_u16()
            )));
        }
        let mut data = Vec::new();
        while let Some(chunk) = res
            .chunk()
            .await
            .map_err(|_| ApiError::bad_request("读取模型列表失败"))?
        {
            remaining = remaining
                .checked_sub(chunk.len())
                .ok_or_else(|| ApiError::bad_request("模型目录超过大小限制"))?;
            data.extend_from_slice(&chunk);
        }
        let invalid = || ApiError::bad_request("接口没有返回有效的模型列表");
        let page: Value = serde_json::from_slice(&data).map_err(|_| invalid())?;
        let rows = page
            .get("data")
            .or_else(|| page.get("models"))
            .unwrap_or(&page)
            .as_array()
            .ok_or_else(invalid)?;
        for row in rows {
            let Some(id) = row
                .get("id")
                .or_else(|| row.get("name"))
                .and_then(Value::as_str)
                .or_else(|| row.as_str())
                .map(|s| s.trim().trim_start_matches("models/"))
                .filter(|s| !s.is_empty())
            else {
                continue;
            };
            let label = row
                .get("display_name")
                .or_else(|| row.get("displayName"))
                .or_else(|| row.get("name"))
                .and_then(Value::as_str)
                .unwrap_or(id);
            result.insert(
                id.to_owned(),
                json!({"id":id,"provider_id":query.provider,"name":label}),
            );
        }
        let Some(token) = cursor(&page)? else {
            return if result.is_empty() {
                Err(invalid())
            } else {
                Ok(result.into_values().collect())
            };
        };
        if next.as_ref() == Some(&token) {
            break;
        }
        next = Some(token);
    }
    Err(ApiError::bad_request("无法完成模型列表分页"))
}

/// 从模型提供商拉取模型目录。API Key 仅用于本次请求。
#[utoipa::path(post,path="/api/admin/claurst/models",tag="claurst",security(("bearer_auth"=[])),
request_body=Query,responses((status=200,description="按模型 ID 去重的完整模型列表")))]
pub async fn list(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    session: SessionExt,
    Json(mut query): Json<Query>,
) -> ApiResult<Response> {
    operator(&ctx, &auth, &session).await?;
    if query.saved_workbench_key && query.api_key.is_empty() {
        let config = preferences::settings(&ctx)
            .await?
            .workbench
            .filter(|w| {
                w.api_base == query.api_base.trim().trim_end_matches('/')
                    && w.provider == query.provider
            })
            .ok_or_else(|| ApiError::bad_request("工作台连接已更改，请检查配置"))?;
        query.api_key = preferences::work_key(&ctx, &config)?;
    } else if query.saved_bot_key && query.api_key.is_empty() {
        let config = preferences::settings(&ctx).await?;
        if query.api_base.trim().trim_end_matches('/') != config.api_base
            || query.provider != config.provider
        {
            return Err(ApiError::bad_request("地址或提供商已变更，请重新输入密钥"));
        }
        query.api_key = preferences::key(&ctx, &config)?;
    }
    let result = tokio::time::timeout(Duration::from_secs(25), fetch(&query))
        .await
        .map_err(|_| ApiError::bad_request("获取模型超时，请稍后重试"))??;
    Ok(private(result))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn normalize_model_urls() {
        assert_eq!(
            endpoint("https://example.org").unwrap().path(),
            "/v1/models"
        );
        assert_eq!(
            endpoint("http://localhost:8080/proxy/v1/chat/completions/")
                .unwrap()
                .path(),
            "/proxy/v1/models"
        );
        for url in [
            "file:///tmp",
            "https://user@example.org/v1",
            "https://example.org/v1?key=abc",
        ] {
            assert!(endpoint(url).is_err());
        }
    }
    #[test]
    fn pagination_only_uses_cursor_values() {
        let p = json!({"data":[{"id":"test"}],"has_more":true,"next":"https://elsewhere.invalid"});
        assert_eq!(cursor(&p).unwrap(), Some(("after_id", "test".to_owned())));
        assert!(cursor(&json!({"has_more":true})).is_err());
    }
}
