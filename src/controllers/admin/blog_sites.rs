//! Site management changes network listeners and is limited to administrators.
use super::{authorize, require_reauth, SessionExt};
use crate::{
    errors::{ApiError, ApiResult},
    journal::{
        config::Mode,
        sites::{self, Row, SiteConfig},
    },
    models::rbac,
    responses::{self, ApiResponse, EmptyData},
};
use loco_rs::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in=Query)]
pub struct SiteQuery {
    /// 内容所属博客 ID，省略时仅访问默认站点 1，绝不代表全部站点。
    pub site_id: Option<i32>,
}

impl SiteQuery {
    pub fn id(&self) -> i32 {
        self.site_id.unwrap_or(1)
    }

    pub fn with_body(self, body: Option<i32>) -> ApiResult<Self> {
        if matches!((self.site_id, body), (Some(query), Some(value)) if query != value) {
            return Err(ApiError::bad_request("请求地址与正文指定的博客站点不一致"));
        }
        let site = Self {
            site_id: self.site_id.or(body),
        };
        if site.id() <= 0 {
            return Err(ApiError::bad_request("博客站点 ID 必须为正整数"));
        }
        Ok(site)
    }
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct BlogSite {
    pub id: i32,
    pub name: String,
    pub theme: String,
    pub binding: String,
    pub port: u16,
    pub public_url: Option<String>,
    pub enabled: bool,
    /// 默认站点尚未覆盖 YAML 监听配置。
    pub inherited: bool,
    /// 独立博客进程的运行状态不由后台上报。
    pub running: Option<bool>,
    pub error: Option<String>,
}

#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SaveBlogSite {
    /// 站点名称，最多 80 字。
    #[schema(example = "技术手记", min_length = 1, max_length = 80)]
    pub name: String,
    /// 本机监听 IP，默认 127.0.0.1。外部访问可配置反向代理。
    pub binding: Option<String>,
    /// 每站独立端口，1–65535，不能与后台或其他站点重复。
    #[schema(example = 5161, minimum = 1, maximum = 65535)]
    pub port: u16,
    /// 订阅和站点地图的公开根地址，不包含路径。省略时使用 http://localhost:端口。
    pub public_url: Option<String>,
    /// 集成模式下启用会立即监听，停用会关闭本站端口并保留内容。
    pub enabled: bool,
}

fn record(config: SiteConfig, running: &sites::Registry, mode: Mode) -> BlogSite {
    let (live, error) = running.status(config.id);
    BlogSite {
        id: config.id,
        name: config.name,
        theme: config.theme,
        binding: config.address.ip().to_string(),
        port: config.address.port(),
        public_url: config.public_url,
        enabled: config.enabled,
        inherited: config.inherited,
        running: (mode == Mode::Integrated).then_some(live),
        error,
    }
}

async fn manage(ctx: &AppContext, auth: &auth::JWT, session: &SessionExt) -> ApiResult<i32> {
    let actor = authorize(ctx, auth, "system:content_article:update").await?;
    if !rbac::is_super_admin(&ctx.db, actor.id).await? {
        return Err(ApiError::forbidden("仅超级管理员可管理博客站点"));
    }
    require_reauth(ctx, session).await?;
    Ok(actor.id)
}

/// 列出可选博客及各自监听状态。将返回的 id 作为内容、评论及外观接口的 site_id。
#[utoipa::path(get,path="/api/admin/blog-sites",tag="admin-content",security(("bearer_auth"=[])),
    responses((status=200,body=ApiResponse<Vec<BlogSite>>),(status=403,description="没有内容查看权限")))]
pub async fn list(auth: auth::JWT, State(ctx): State<AppContext>) -> ApiResult<Response> {
    authorize(&ctx, &auth, "system:content_article:list").await?;
    let running = sites::lock(&ctx).await?;
    let defaults = sites::defaults(&ctx)?;
    let configs = sites::load(sites::pool(&ctx)?, &defaults).await?;
    Ok(responses::ok(
        configs
            .into_iter()
            .map(|c| record(c, &running, defaults.mode))
            .collect::<Vec<_>>(),
    ))
}

/// 新建空博客。集成模式在保存前预留监听端口，启用后立即提供服务。
#[utoipa::path(post,path="/api/admin/blog-sites",tag="admin-content",security(("bearer_auth"=[])),request_body=SaveBlogSite,
    responses((status=200,body=ApiResponse<BlogSite>),(status=400,description="地址无效或端口冲突"),(status=403,description="需要超级管理员权限或再次验证密码")))]
pub async fn create(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    session: SessionExt,
    Json(body): Json<SaveBlogSite>,
) -> ApiResult<Response> {
    let actor = manage(&ctx, &auth, &session).await?;
    save(&ctx, None, body, actor).await
}

/// 修改名称、端口或启停状态。更新默认站点会覆盖其 YAML 监听配置，不改变站点内容。
#[utoipa::path(put,path="/api/admin/blog-sites/{id}",tag="admin-content",security(("bearer_auth"=[])),params(("id"=i32,Path)),request_body=SaveBlogSite,
    responses((status=200,body=ApiResponse<BlogSite>),(status=400,description="监听失败或端口冲突"),(status=404,description="站点不存在")))]
pub async fn update(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    session: SessionExt,
    Path(id): Path<i32>,
    Json(body): Json<SaveBlogSite>,
) -> ApiResult<Response> {
    let actor = manage(&ctx, &auth, &session).await?;
    save(&ctx, Some(id), body, actor).await
}

async fn save(
    ctx: &AppContext,
    id: Option<i32>,
    input: SaveBlogSite,
    actor: i32,
) -> ApiResult<Response> {
    let mut running = sites::lock(ctx).await?;
    let defaults = sites::defaults(ctx)?;
    let db = sites::pool(ctx)?;
    let configs = sites::load(db, &defaults).await?;
    let theme = if let Some(key) = id {
        configs
            .iter()
            .find(|c| c.id == key)
            .ok_or_else(|| ApiError::not_found("站点不存在"))?
            .theme
            .clone()
    } else {
        "journal".to_owned()
    };
    let name = input.name.trim();
    if !(1..=80).contains(&name.chars().count()) || name.chars().any(char::is_control) {
        return Err(ApiError::bad_request("站点名称长度应为 1–80 字"));
    }
    if i32::from(input.port) == ctx.config.server.port
        || configs
            .iter()
            .any(|c| Some(c.id) != id && c.address.port() == input.port)
    {
        return Err(ApiError::bad_request("端口已分配给后台或其他博客站点"));
    }
    let binding = input
        .binding
        .as_deref()
        .unwrap_or("127.0.0.1")
        .trim()
        .to_owned();
    let mut site = Row {
        id: id.unwrap_or(0),
        name: name.into(),
        binding: Some(binding.clone()),
        theme,
        public_url: input
            .public_url
            .map(|url| url.trim().to_owned())
            .filter(|s| !s.is_empty()),
        port: Some(i32::from(input.port)),
        enabled: Some(input.enabled),
    }
    .resolve(&defaults)?;
    let socket = if defaults.mode == Mode::Integrated {
        running.reserve(&site).await?
    } else {
        None
    };
    let sql = if id.is_some() {
        "UPDATE blog_sites SET name=$1,binding=$2,port=$3,public_url=$4,enabled=$5 WHERE id=$6 RETURNING id"
    } else {
        "INSERT INTO blog_sites(name,binding,port,public_url,enabled) VALUES ($1,$2,$3,$4,$5) RETURNING id"
    };
    let mut query = sqlx::query_scalar(sql)
        .bind(name)
        .bind(binding)
        .bind(i32::from(input.port))
        .bind(&site.public_url)
        .bind(input.enabled);
    if let Some(key) = id {
        query = query.bind(key);
    }
    site.id = query.fetch_one(db).await.map_err(sites::database_error)?;
    if defaults.mode == Mode::Integrated {
        running.apply(db, site.clone(), socket).await;
    }
    tracing::info!(
        actor,
        site_id = site.id,
        port = input.port,
        enabled = input.enabled,
        "blog site saved"
    );
    Ok(responses::ok(record(site, &running, defaults.mode)))
}

/// 删除空站点并释放端口。禁止删除默认站点或含栏目、文章的站点。
#[utoipa::path(delete,path="/api/admin/blog-sites/{id}",tag="admin-content",security(("bearer_auth"=[])),params(("id"=i32,Path)),
    responses((status=200,body=ApiResponse<EmptyData>),(status=400,description="默认站点或仍有内容"),(status=404,description="站点不存在")))]
pub async fn delete(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    session: SessionExt,
    Path(id): Path<i32>,
) -> ApiResult<Response> {
    let actor = manage(&ctx, &auth, &session).await?;
    if id == 1 {
        return Err(ApiError::bad_request("默认站点不能删除，可选择停用"));
    }
    let mut running = sites::lock(&ctx).await?;
    let result = sqlx::query("DELETE FROM blog_sites WHERE id=$1")
        .bind(id)
        .execute(sites::pool(&ctx)?)
        .await
        .map_err(sites::database_error)?;
    if result.rows_affected() == 0 {
        return Err(ApiError::not_found("站点不存在"));
    }
    running.stop(id).await;
    tracing::info!(actor, site_id = id, "empty blog site deleted");
    Ok(responses::empty())
}
