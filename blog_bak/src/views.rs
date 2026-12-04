use crate::{comments, markdown, store, Site};
use axum::{
    extract::{Path, Query, State},
    http::{header, Method, StatusCode},
    response::{Html, IntoResponse, Response},
};
use chrono::{Datelike, Days, Duration, Months, NaiveDate, Utc};
use serde::Deserialize;
use serde_json::{json, Value};
use tera::{Context, Tera};
use url::{form_urlencoded, Url};

pub struct PageError(anyhow::Error);
impl<E: Into<anyhow::Error>> From<E> for PageError {
    fn from(value: E) -> Self {
        Self(value.into())
    }
}
impl IntoResponse for PageError {
    fn into_response(self) -> Response {
        let reference = uuid::Uuid::new_v4();
        tracing::error!(%reference,error=?self.0,"blog request failed");
        (
            StatusCode::SERVICE_UNAVAILABLE,
            format!("暂时无法打开，请求编号 {reference}"),
        )
            .into_response()
    }
}
type Result<T> = std::result::Result<T, PageError>;
pub fn templates() -> tera::Result<Tera> {
    let mut views = Tera::default();
    macro_rules! template {
        ($file:literal) => {
            ($file, include_str!(concat!("../templates/", $file)))
        };
    }
    // The embedded legacy templates predate the independent no-JS browse route.
    let base = template!("base.html")
        .1
        .replace(r#"action="/""#, r#"action="/browse""#);
    let browse = template!("home.html")
        .1
        .replace(r#"href="/?"#, r#"href="/browse?"#)
        .replace(r#"href="/""#, r#"href="/browse""#);
    views.add_raw_templates([
        ("base.html", base.as_str()),
        template!("clock.html"),
        ("home.html", browse.as_str()),
        template!("article.html"),
        template!("archive.html"),
        template!("error.html"),
        template!("rss.xml"),
        template!("sitemap.xml"),
    ])?;
    Ok(views)
}
fn render(site: &Site, file: &str, data: Value) -> tera::Result<String> {
    site.templates.render(file, &Context::from_serialize(data)?)
}
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Filters {
    q: String,
    category: String,
    date: String,
    calendar: String,
    page: Option<i64>,
}
impl Filters {
    pub(crate) fn normalize(&mut self) {
        self.q = self.q.trim().chars().take(160).collect();
        if month_start(&self.date).is_none()
            && !(self.date.len() == 10 && NaiveDate::parse_from_str(&self.date, "%Y-%m-%d").is_ok())
        {
            self.date.clear();
        }
    }
    fn selected(&self) -> bool {
        !self.q.is_empty() || !self.category.is_empty() || !self.date.is_empty()
    }
    pub(crate) async fn listing(
        &self,
        db: &sqlx::PgPool,
    ) -> sqlx::Result<(Vec<store::ListItem>, i64, i64, i64)> {
        store::listing(
            db,
            &self.q,
            &self.category,
            &self.date,
            self.page.unwrap_or(1),
        )
        .await
    }
    pub(crate) fn featured<T>(&self, page: i64, rows: &mut Vec<T>) -> Option<T> {
        (!self.selected() && page == 1 && !rows.is_empty()).then(|| rows.remove(0))
    }
    fn link(&self, page: i64, month: &str) -> String {
        let mut search = form_urlencoded::Serializer::new(String::new());
        for (key, value) in [
            ("q", self.q.as_str()),
            ("category", &self.category),
            ("date", &self.date),
            ("calendar", month),
        ] {
            if !value.is_empty() {
                search.append_pair(key, value);
            }
        }
        if page > 1 {
            search.append_pair("page", &page.to_string());
        }
        format!("/browse?{}", search.finish())
    }
}
fn month_start(value: &str) -> Option<NaiveDate> {
    let date = NaiveDate::parse_from_str(&format!("{value}-01"), "%Y-%m-%d").ok()?;
    (value.len() == 7 && (1..=9998).contains(&date.year())).then_some(date)
}
pub async fn home(State(site): State<Site>, Query(mut f): Query<Filters>) -> Result<Html<String>> {
    f.normalize();
    let ((mut rows, total, page, pages), categories) =
        tokio::try_join!(f.listing(&site.db), store::categories(&site.db))?;
    let today = (Utc::now() + Duration::hours(8)).date_naive();
    let month = if let Some(date) =
        month_start(&f.calendar).or_else(|| f.date.get(..7).and_then(month_start))
    {
        date
    } else {
        store::latest_month(&site.db)
            .await?
            .as_deref()
            .and_then(month_start)
            .unwrap_or(today.with_day(1).expect("valid day"))
    };
    let ym = month.format("%Y-%m").to_string();
    let prev = month - Months::new(1);
    let next = month + Months::new(1);
    let counts = store::days(&site.db, Some(&ym))
        .await?
        .into_iter()
        .collect::<std::collections::HashMap<_, _>>();
    let days: Vec<_> = (0..(next - month).num_days())
        .map(|i| {
            let date = month + Days::new(i as u64);
            let key = date.to_string();
            json!({"day":date.day(),"date":key,"n":counts.get(&key).copied().unwrap_or(0)})
        })
        .collect();
    let selected = f.selected();
    let spotlight = f.featured(page, &mut rows);
    let heading = if !f.q.is_empty() {
        format!("“{}”的搜索结果", f.q)
    } else {
        categories
            .iter()
            .find(|c| c.category_slug == f.category)
            .map(|c| c.category.as_str())
            .unwrap_or(if f.date.is_empty() { "文章" } else { &f.date })
            .to_owned()
    };
    Ok(Html(render(
        &site,
        "home.html",
        json!({"title":if selected{"文章检索"}else{"时序手记"},"active":"home","q":f.q,
        "heading":heading,"intro":spotlight.is_some(),"spotlight":spotlight,"articles":rows,"total":total,"categories":categories,"selected":selected,
        "calendar":ym,"year":month.year(),"month":month.month(),"offset":month.weekday().num_days_from_monday(),"days":days,"today":today.to_string(),
        "chosen":f.date,"prev_month":f.link(page,&prev.format("%Y-%m").to_string()),"next_month":f.link(page,&next.format("%Y-%m").to_string()),
        "page":page,"pages":pages,"previous":(page>1).then(||f.link(page-1,&f.calendar)),"next":(page<pages).then(||f.link(page+1,&f.calendar))}),
    )?))
}
pub async fn archive(State(site): State<Site>) -> Result<Html<String>> {
    let rows = store::archive(&site.db, false).await?;
    let groups = rows
        .chunk_by(|a, b| a.day.get(..7) == b.day.get(..7))
        .map(|g| json!({"month":g[0].day.get(..7),"items":g}))
        .collect::<Vec<_>>();
    Ok(Html(render(
        &site,
        "archive.html",
        json!({"title":"文章归档","active":"archive","total":rows.len(),"groups":groups}),
    )?))
}
pub async fn missing(State(site): State<Site>) -> Result<Response> {
    Ok((
        StatusCode::NOT_FOUND,
        Html(render(
            &site,
            "error.html",
            json!({"title":"文章不存在","active":""}),
        )?),
    )
        .into_response())
}
#[derive(Deserialize)]
pub struct ReadQuery {
    submitted: Option<String>,
}
pub async fn detail(
    State(site): State<Site>,
    Path(slug): Path<String>,
    Query(query): Query<ReadQuery>,
    method: Method,
) -> Result<Response> {
    let Some(a) = store::article(&site.db, &slug).await? else {
        return missing(State(site)).await;
    };
    let (older, newer) = tokio::try_join!(
        store::neighbor(&site.db, a.id, true),
        store::neighbor(&site.db, a.id, false)
    )?;
    let comments = if site.comments {
        comments::approved(&site.db, a.id).await?
    } else {
        vec![]
    };
    let cover = a
        .cover_image_url
        .as_deref()
        .and_then(|s| Url::parse(s).ok())
        .filter(|u| {
            matches!(u.scheme(), "https" | "http")
                && u.username().is_empty()
                && u.password().is_none()
        });
    let (body, toc) = markdown::render(&a.content);
    let data = json!({"title":a.seo_title.as_ref().unwrap_or(&a.info.title),"active":"","description":a.seo_description.as_ref().or(a.info.summary.as_ref()).map_or("时序手记",String::as_str),
        "canonical":format!("{}/articles/{slug}",site.origin),"a":a.info,"body":body,"toc":toc,"minutes":a.content.chars().count().div_ceil(480).max(1),
        "cover":cover.as_ref().map(Url::as_str),"older":older,"newer":newer,"comments_enabled":site.comments,"comments":comments,"submitted":query.submitted.as_deref()==Some("1")});
    let html = Html(render(&site, "article.html", data)?);
    if method == Method::GET && site.track_views {
        if let Err(error) = store::record_view(&site.db, a.id).await {
            tracing::warn!(%error, article_id = a.id, "could not record blog view");
        }
    }
    Ok(html.into_response())
}
pub async fn rss(State(site): State<Site>) -> Result<Response> {
    let rows=store::archive(&site.db,true).await?.into_iter().map(|a|json!({"title":a.title,"slug":a.slug,"category":a.category,"date":a.released.to_rfc2822(),"description":a.summary.as_ref().unwrap_or(&a.title)})).collect::<Vec<_>>();
    Ok((
        [(header::CONTENT_TYPE, "application/rss+xml; charset=utf-8")],
        render(
            &site,
            "rss.xml",
            json!({"origin":site.origin,"articles":rows}),
        )?,
    )
        .into_response())
}
pub async fn sitemap(State(site): State<Site>) -> Result<Response> {
    Ok((
        [(header::CONTENT_TYPE, "application/xml; charset=utf-8")],
        render(
            &site,
            "sitemap.xml",
            json!({"origin":site.origin,"articles":store::archive(&site.db,false).await?}),
        )?,
    )
        .into_response())
}
