//! The URL is a storage-relative name, never an authorization token. Recheck
//! publication on each read and keep dedicated ports bound to their own target.
use super::*;
use crate::{
    controllers::admin::{file_manager as fm, uploads},
    models::{
        _entities::{managed_file_access_rules as rules, upload_files},
        admin_logs,
    },
};
use axum::{
    http::{header, HeaderMap, HeaderValue},
    Extension,
};
use sea_orm::{
    sea_query::Expr, ColumnTrait, ConnectionTrait, EntityTrait, QueryFilter, QuerySelect,
    TransactionTrait,
};

pub(crate) fn link_path(kind: &str, target: &str, path: &str) -> String {
    let encoded = path
        .split('/')
        .map(fm::percent_encode_segment)
        .collect::<Vec<_>>()
        .join("/");
    format!(
        "/public/content/{kind}/{}/{encoded}",
        fm::percent_encode_segment(target)
    )
}

fn valid_path(path: &str) -> bool {
    path.len() <= 4096
        && path.split('/').all(|part| {
            !matches!(part, "" | "." | "..")
                && !part.contains('\\')
                && !part.chars().any(char::is_control)
        })
}

#[utoipa::path(get, path="/public/content/{kind}/{target}/{path}", tag="public-spaces",
    params(("kind"=String,Path,description="library 或 files"),("target"=String,Path,description="存储桶 ID 或文件根目录标识"),("path"=String,Path,description="按路径段编码的相对路径和文件名")),
    responses((status=200,description="读取公开文件，支持 Range。独立端口只允许访问该入口绑定的存储"),(status=404,description="文件不存在、未公开或受密码保护")))]
pub async fn content(
    State(ctx): State<AppContext>,
    bound: Option<Extension<ports::Bound>>,
    Path((kind, target, path)): Path<(String, String, String)>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    if !valid_path(&path) {
        return Err(missing());
    }
    if let Some(Extension(port)) = bound {
        let fingerprint = sqlx::query_scalar::<_,String>(
            "SELECT fingerprint FROM public_spaces WHERE id=$1 AND port=$2 AND enabled AND kind=$3 AND target=$4")
            .bind(port.id).bind(port.port).bind(&kind).bind(&target)
            .fetch_optional(pool(&ctx)?).await.map_err(db_error)?.ok_or_else(missing)?;
        if files::fingerprint(&ctx, &kind, &target)
            .await
            .map_err(|_| missing())?
            != fingerprint
        {
            return Err(missing());
        }
    }
    let mut response = match kind.as_str() {
        "files" => {
            let _rule = rules::Entity::find()
                .filter(rules::Column::RootKey.eq(&target))
                .filter(rules::Column::Path.eq(&path))
                .filter(rules::Column::Visibility.eq("public"))
                .filter(rules::Column::Enabled.eq(true))
                .filter(rules::Column::PasswordHash.is_null())
                .one(&ctx.db)
                .await?
                .ok_or_else(missing)?;
            let root = fm::find_root(&ctx, &target).await.map_err(|_| missing())?;
            fm::raw_file_response(&root, &path, &headers, fm::FileDisposition::Inline, true).await?
        }
        "library" => {
            let bucket = target.parse::<i32>().map_err(|_| missing())?;
            let file = upload_files::Entity::find()
                .filter(upload_files::Column::StorageBucketId.eq(bucket))
                .filter(upload_files::Column::ObjectKey.eq(&path))
                .filter(upload_files::Column::Status.eq("active"))
                .filter(upload_files::Column::Visibility.eq("public"))
                .one(&ctx.db)
                .await?
                .ok_or_else(missing)?;
            uploads::serve_public(&ctx, &headers, file).await?
        }
        _ => return Err(missing()),
    };
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("default-src 'none'; sandbox"),
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(response)
}

#[derive(Deserialize, utoipa::ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Publish {
    Library {
        bucket_id: i32,
        ids: Vec<i32>,
    },
    Files {
        root_key: String,
        paths: Vec<String>,
    },
}

fn check_count(count: usize) -> ApiResult<()> {
    if !(1..=200).contains(&count) {
        return Err(ApiError::bad_request("请选择 1 至 200 个文件"));
    }
    Ok(())
}

// With no operator the caller must be creating a new file. Never replace
// an existing access rule on the public upload path.
pub(in crate::controllers::admin) async fn publish_file(
    db: &impl ConnectionTrait,
    root: &str,
    path: &str,
    actor: Option<i32>,
) -> ApiResult<()> {
    let result = db.execute(sea_orm::Statement::from_sql_and_values(sea_orm::DbBackend::Postgres,
        "INSERT INTO managed_file_access_rules (root_key,path,visibility,enabled,public_token,created_by,updated_by)
        VALUES($1,$2,'public',TRUE,$3,$4,$4)
        ON CONFLICT(root_key,path) DO UPDATE SET visibility='public',enabled=TRUE,
        public_token=coalesce(managed_file_access_rules.public_token, excluded.public_token),
        updated_by=excluded.updated_by,updated_at=now()
        WHERE excluded.updated_by IS NOT NULL AND managed_file_access_rules.password_hash IS NULL",
        [root.into(),path.into(),uuid::Uuid::new_v4().to_string().into(),actor.into()])).await?;
    if result.rows_affected() != 1 {
        return Err(ApiError::bad_request(
            "目标已设置访问规则或密码，请单独处理",
        ));
    }
    Ok(())
}

#[utoipa::path(post,path="/api/admin/public-links/publish",tag="public-spaces",security(("bearer_auth"=[])),
    request_body=Publish, responses((status=200,description="批量开放所选文件并返回链接，最多 200 条。校验存储范围，不解除密码，不公开目录，任一失败整批回滚")))]
pub async fn publish(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Json(input): Json<Publish>,
) -> ApiResult<Response> {
    let (module, actor, links) = match input {
        Publish::Library { bucket_id, ids } => {
            let actor = authorize(&ctx, &auth, "system:upload:update").await?;
            check_count(ids.len())?;
            let visible = uploads::visible_files(&ctx, &actor).await?;
            let tx = ctx.db.begin().await?;
            let rows = visible
                .filter(upload_files::Column::StorageBucketId.eq(bucket_id))
                .filter(upload_files::Column::Status.eq("active"))
                .filter(upload_files::Column::Id.is_in(ids.clone()))
                .lock_exclusive()
                .all(&tx)
                .await?;
            if rows.len() != ids.len() {
                return Err(ApiError::bad_request("素材不可用或不在当前存储范围内"));
            }
            let links = rows
                .iter()
                .map(|row| link_path("library", &bucket_id.to_string(), &row.object_key))
                .collect::<Vec<_>>();
            upload_files::Entity::update_many()
                .col_expr(upload_files::Column::Visibility, Expr::value("public"))
                .col_expr(
                    upload_files::Column::UpdatedAt,
                    Expr::current_timestamp().into(),
                )
                .filter(upload_files::Column::Id.is_in(ids))
                .exec(&tx)
                .await?;
            tx.commit().await?;
            ("uploads", actor, links)
        }
        Publish::Files {
            root_key,
            mut paths,
        } => {
            let actor = authorize(&ctx, &auth, "system:file:update").await?;
            check_count(paths.len())?;
            let root = fm::find_root(&ctx, &root_key).await?;
            paths.sort_unstable();
            paths.dedup();
            let tx = ctx.db.begin().await?;
            let mut links = Vec::new();
            for path in paths {
                if !valid_path(&path) || !fm::resolve_existing_path(&root, &path)?.is_file() {
                    return Err(ApiError::bad_request("仅支持公开有效文件"));
                }
                publish_file(&tx, &root.key, &path, Some(actor.id)).await?;
                links.push(link_path("files", &root.key, &path));
            }
            tx.commit().await?;
            ("files", actor, links)
        }
    };
    let message = format!("批量开放 {} 个文件的公共链接", links.len());
    admin_logs::record(
        &ctx.db,
        admin_logs::LogInput {
            log_type: "operation",
            level: "info",
            module,
            action: "publish_links",
            message: &message,
            user_id: Some(actor.id),
            operator: Some(actor.email),
            method: None,
            path: None,
            status: Some(200),
            error_message: None,
        },
    )
    .await;
    Ok(responses::ok(serde_json::json!({"links":links})))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paths_preserve_hierarchy_and_encode_each_segment() {
        assert_eq!(
            link_path("files", "one", "doc/中 #?.txt"),
            "/public/content/files/one/doc/%E4%B8%AD%20%23%3F.txt"
        );
        for path in ["", "a//b", "../b", "a/./b", "a\\b", "a\0b"] {
            assert!(!valid_path(path));
        }
    }
}
