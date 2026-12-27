//! Personal bookmarks use the same per-user record as other UI preferences.
//! The optional title lookup is limited to public HTTP pages.
use crate::{
    errors::{ApiError, ApiResult},
    models::users,
    responses,
    services::remote_browser::reading::is_public_address,
};
use loco_rs::prelude::*;
use reqwest::{header, redirect::Policy, Client};
use scraper::{Html, Selector};
use serde::Deserialize;
use std::{collections::HashSet, net::SocketAddr, time::Duration};
use tokio::{net::lookup_host, sync::Semaphore, time::timeout};
use url::Url;

pub(super) const KEY: &str = "site_bookmarks";
const MAX_HEAD: usize = 256 * 1024;
static READERS: Semaphore = Semaphore::const_new(8);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Bookmark {
    id: String,
    title: String,
    url: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Collection {
    items: Vec<Bookmark>,
}

fn web_url(raw: &str) -> Option<Url> {
    if raw.len() > 4096 || raw.chars().any(char::is_control) {
        return None;
    }
    let url = Url::parse(raw).ok()?;
    (matches!(url.scheme(), "http" | "https")
        && url.has_host()
        && url.username().is_empty()
        && url.password().is_none())
    .then_some(url)
}

pub(super) fn validate(value: &serde_json::Value) -> ApiResult<()> {
    let records: Collection = serde_json::from_value(value.clone())
        .map_err(|_| ApiError::bad_request("网址收藏格式错误"))?;
    if records.items.len() > 500 {
        return Err(ApiError::bad_request("最多收藏 500 个网址"));
    }
    let mut ids = HashSet::new();
    let mut urls = HashSet::new();
    for row in records.items {
        let url =
            web_url(&row.url).ok_or_else(|| ApiError::bad_request("仅支持 HTTP 或 HTTPS 网址"))?;
        if row.id.is_empty()
            || row.id.len() > 100
            || row.title.trim().is_empty()
            || row.title.chars().any(char::is_control)
            || row.title.chars().count() > 200
        {
            return Err(ApiError::bad_request("请检查收藏名称和标识"));
        }
        if !ids.insert(row.id) || !urls.insert(url) {
            return Err(ApiError::bad_request("网址已收藏"));
        }
    }
    Ok(())
}

fn parse_title(bytes: &[u8], content_type: &str) -> Option<String> {
    let header = content_type.split(';').skip(1).find_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        key.trim()
            .eq_ignore_ascii_case("charset")
            .then(|| value.trim().trim_matches(['\'', '"']))
    });
    let encoding = header
        .and_then(|s| encoding_rs::Encoding::for_label(s.as_bytes()))
        .unwrap_or(encoding_rs::UTF_8);
    let (text, _, _) = encoding.decode(bytes);
    let document = Html::parse_document(&text);
    let selector = Selector::parse("head title").ok()?;
    let title = document
        .select(&selector)
        .next()?
        .text()
        .collect::<String>();
    let clean = title.split_whitespace().collect::<Vec<_>>().join(" ");
    (!clean.is_empty()).then(|| clean.chars().take(200).collect())
}

async fn fetch_title(mut url: Url) -> Option<String> {
    url.set_fragment(None);
    for _ in 0..=4 {
        // Resolve every redirect independently, pin the approved addresses,
        // and never forward operator cookies, proxy settings or credentials.
        if url.port().is_some() {
            return None;
        }
        let name = url.domain()?.trim_end_matches('.');
        if !name.contains('.')
            || [".local", ".internal", ".localhost", ".home.arpa", ".onion"]
                .iter()
                .any(|suffix| name.ends_with(suffix))
        {
            return None;
        }
        let addresses: Vec<SocketAddr> = lookup_host((url.domain()?, url.port_or_known_default()?))
            .await
            .ok()?
            .collect();
        if addresses.is_empty() || addresses.iter().any(|a| !is_public_address(a.ip())) {
            return None;
        }
        let client = Client::builder()
            .redirect(Policy::none())
            .no_proxy()
            .resolve_to_addrs(url.domain()?, &addresses)
            .connect_timeout(Duration::from_secs(3))
            .build()
            .ok()?;
        let mut res = client
            .get(url.clone())
            .header(header::ACCEPT, "text/html,application/xhtml+xml")
            .header(header::ACCEPT_ENCODING, "identity")
            .header(header::USER_AGENT, "BookmarkTitle/1.0")
            .send()
            .await
            .ok()?;
        if res.status().is_redirection() {
            let next = url
                .join(res.headers().get(header::LOCATION)?.to_str().ok()?)
                .ok()?;
            url = web_url(next.as_str())?;
            continue;
        }
        if !res.status().is_success() {
            return None;
        }
        let mime = res
            .headers()
            .get(header::CONTENT_TYPE)?
            .to_str()
            .ok()?
            .to_ascii_lowercase();
        if !matches!(
            mime.split(';').next()?.trim(),
            "text/html" | "application/xhtml+xml"
        ) {
            return None;
        }
        let mut head = Vec::new();
        while let Some(chunk) = res.chunk().await.ok()? {
            let start = head.len().saturating_sub(8);
            head.extend_from_slice(&chunk[..chunk.len().min(MAX_HEAD - head.len())]);
            if head.len() >= MAX_HEAD
                || head[start..]
                    .windows(8)
                    .any(|w| w.eq_ignore_ascii_case(b"</title>"))
            {
                break;
            }
        }
        return parse_title(&head, &mime);
    }
    None
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct TitleRequest {
    url: String,
}

/// Read the HTML title of a public website without loading subresources.
///
/// # Errors
/// Invalid addresses and unauthenticated requests are rejected.
#[utoipa::path(post,path="/api/user/bookmarks/title",tag="user-preferences",security(("bearer_auth"=[])),
request_body=TitleRequest,responses((status=200,description="返回网页标题 title。页面不可达、非公开或无标题时为 null，可手动填写。收藏列表通过 /api/user/preferences/site_bookmarks 按账户读写。")))]
#[debug_handler]
pub async fn title(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Json(input): Json<TitleRequest>,
) -> ApiResult<Response> {
    users::Model::find_by_pid(&ctx.db, &auth.claims.pid).await?;
    let url = web_url(&input.url).ok_or_else(|| ApiError::bad_request("网址无效"))?;
    let title = if let Ok(_permit) = READERS.try_acquire() {
        timeout(Duration::from_secs(6), fetch_title(url))
            .await
            .ok()
            .flatten()
    } else {
        None
    };
    Ok(responses::ok(serde_json::json!({"title":title})))
}

pub fn routes() -> Routes {
    Routes::new()
        .prefix("/api/user/bookmarks")
        .add("/title", axum::routing::post(title))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn extracts_text_not_markup() {
        assert_eq!(
            parse_title(
                b"<!-- <title>ignored</title> --><title> Site &amp;   News\n </title>",
                "text/html"
            )
            .as_deref(),
            Some("Site & News")
        );
        assert_eq!(parse_title(b"<p>untitled</p>", "text/html"), None);
    }
    #[test]
    fn bookmarks_validate_scheme_credentials_and_unique_destinations() {
        for bad in [
            "javascript:alert(1)",
            "https://a:b@example.org",
            "data:text/html,x",
            "file:///x",
        ] {
            assert!(web_url(bad).is_none());
        }
        assert!(validate(&json!({"items":[{"id":"a","title":"a","url":"https://example.org"},{"id":"b","title":"b","url":"https://EXAMPLE.org/"}]})).is_err());
        assert!(validate(
            &json!({"items":[{"id":"ok","title":"Local","url":"http://localhost:5155/"}]})
        )
        .is_ok());
    }
    #[tokio::test]
    async fn local_urls_can_be_saved_without_fetching_them() {
        for url in [
            "http://localhost/",
            "http://127.0.0.1/",
            "http://[::1]/",
            "https://example.org:8090/",
        ] {
            assert!(fetch_title(web_url(url).unwrap()).await.is_none());
        }
    }
}
