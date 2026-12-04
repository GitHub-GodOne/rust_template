use super::{Result, Site};
use crate::models::articles;
use axum::{
    http::header,
    response::{IntoResponse, Response},
};
use std::fmt::Write;

fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn article_url(origin: &url::Url, slug: &str) -> String {
    let mut url = origin.clone();
    url.path_segments_mut()
        .expect("HTTP origin")
        .push("articles")
        .push(slug);
    escape(url.as_str())
}

pub(super) async fn robots(site: Site) -> String {
    format!(
        "User-agent: *\nAllow: /\nSitemap: {}sitemap.xml\n",
        site.origin
    )
}
pub(super) async fn rss(site: Site) -> Result<Response> {
    let mut xml = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><rss version=\"2.0\"><channel><title>时序手记</title><description>时序手记文章订阅</description><link>{}</link><language>zh-CN</language>",escape(site.origin.as_str()));
    for a in articles::archive(&site.db, true).await? {
        let url = article_url(&site.origin, &a.slug);
        write!(xml,"<item><title>{}</title><link>{url}</link><guid>{url}</guid><pubDate>{}</pubDate><category>{}</category><description>{}</description></item>",
            escape(&a.title),a.released.to_rfc2822(),escape(&a.category),escape(a.summary.as_deref().unwrap_or(&a.title))).expect("write string");
    }
    xml.push_str("</channel></rss>");
    Ok((
        [(header::CONTENT_TYPE, "application/rss+xml; charset=utf-8")],
        xml,
    )
        .into_response())
}
pub(super) async fn sitemap(site: Site) -> Result<Response> {
    let base = escape(site.origin.as_str());
    let mut xml = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\"><url><loc>{base}</loc></url><url><loc>{base}archive</loc></url>");
    for a in articles::archive(&site.db, false).await? {
        write!(
            xml,
            "<url><loc>{}</loc></url>",
            article_url(&site.origin, &a.slug)
        )
        .expect("write string");
    }
    xml.push_str("</urlset>");
    Ok((
        [(header::CONTENT_TYPE, "application/xml; charset=utf-8")],
        xml,
    )
        .into_response())
}
