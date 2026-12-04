use crate::{
    store,
    views::{Filters, PageError},
    Site, DEFAULT_CSP,
};
use anyhow::{ensure, Context};
use axum::{
    body::Bytes,
    extract::{Query, State},
    http::{header, HeaderValue},
    response::{Html, IntoResponse, Response},
    Json,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

const SOURCE: &str = include_str!("../index.html");
const TAILWIND: &str = r#"<script defer src="https://cdn.tailwindcss.com/3.4.17"></script>"#;

pub(crate) struct Home {
    html: Bytes,
    policy: HeaderValue,
}

impl Home {
    pub(crate) fn new() -> anyhow::Result<Self> {
        let root = r#"<html lang="zh-CN">"#;
        ensure!(
            SOURCE.matches(root).count() == 1,
            "missing journal HTML root"
        );
        // HTML parsers normalize line endings before checking inline CSP hashes.
        let html = SOURCE
            .replace("\r\n", "\n")
            .replace('\r', "\n")
            .replace(TAILWIND, "")
            .replacen(root, r#"<html lang="zh-CN" data-live>"#, 1);
        let script = inline_hash(&html, "<script>", "</script>")?;
        let style = inline_hash(&html, "<style>", "</style>")?;
        let policy = DEFAULT_CSP
            .replace("script-src 'self'", &format!("script-src '{script}'"))
            .replace("style-src 'self'", &format!("style-src '{style}'"))
            .parse()?;
        Ok(Self {
            html: Bytes::from(html),
            policy,
        })
    }
}

fn inline_hash(html: &str, open: &str, close: &str) -> anyhow::Result<String> {
    ensure!(
        html.matches(open).count() == 1,
        "expected one inline {open}"
    );
    let (_, suffix) = html.split_once(open).context("missing inline block")?;
    let (content, _) = suffix.split_once(close).context("unclosed inline block")?;
    Ok(format!(
        "sha256-{}",
        STANDARD.encode(Sha256::digest(content))
    ))
}

pub(crate) async fn home(State(site): State<Site>) -> Response {
    (
        [(header::CONTENT_SECURITY_POLICY, site.journal.policy.clone())],
        Html(site.journal.html.clone()),
    )
        .into_response()
}

#[derive(Serialize)]
struct Category {
    slug: String,
    name: String,
    count: i64,
}

#[derive(Serialize)]
pub(crate) struct Journal {
    articles: Vec<store::JournalArticle>,
    featured: Option<store::JournalArticle>,
    categories: Vec<Category>,
    days: BTreeMap<String, i64>,
    total: i64,
    page: i64,
    pages: i64,
    article_count: i64,
    tag_count: usize,
}

pub(crate) async fn articles(
    State(site): State<Site>,
    Query(mut filters): Query<Filters>,
) -> Result<Json<Journal>, PageError> {
    filters.normalize();
    let ((mut rows, total, page, pages), categories, days) = tokio::try_join!(
        filters.listing(&site.db),
        store::categories(&site.db),
        store::days(&site.db, None)
    )?;
    if site.track_views && !rows.is_empty() {
        if let Err(error) = store::load_views(&site.db, &mut rows).await {
            tracing::warn!(%error, "could not read blog view counts");
        }
    }
    let featured = filters.featured(page, &mut rows).map(|item| item.article);
    Ok(Json(Journal {
        articles: rows.into_iter().map(|item| item.article).collect(),
        featured,
        article_count: categories.iter().map(|c| c.n).sum(),
        tag_count: categories.len(),
        categories: categories
            .into_iter()
            .map(|c| Category {
                slug: c.category_slug,
                name: c.category,
                count: c.n,
            })
            .collect(),
        days: days.into_iter().collect(),
        total,
        page,
        pages,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_home_has_page_scoped_hashes() -> anyhow::Result<()> {
        use base64::{engine::general_purpose::STANDARD, Engine};
        use sha2::{Digest, Sha256};

        let home = Home::new()?;
        let html = std::str::from_utf8(&home.html)?;
        assert!(html.contains(r#"<html lang="zh-CN" data-live>"#));
        assert!(!html.contains("cdn.tailwindcss.com/3.4.17"));
        let source = include_str!("../index.html");
        assert!(source.contains(r#"<html lang="zh-CN">"#));
        let policy = home.policy.to_str()?;
        for tag in ["style", "script"] {
            let (_, inline) = html.split_once(&format!("<{tag}>")).unwrap();
            let (body, _) = inline.split_once(&format!("</{tag}>")).unwrap();
            let digest = STANDARD.encode(Sha256::digest(body.as_bytes()));
            assert!(policy.contains(&format!("{tag}-src 'sha256-{digest}'")));
        }
        assert!(!policy.contains("unsafe-inline"));
        Ok(())
    }
}
