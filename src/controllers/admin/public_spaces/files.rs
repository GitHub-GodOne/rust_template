//! Storage shares use the same storage drivers as the admin site. The target,
//! visibility and allowed operations come exclusively from the grant.
mod mutations;
use super::super::{file_manager as fm, storage_profiles as profiles, uploads};
use super::*;
use crate::models::_entities::{storage_buckets, storage_profiles, upload_files};
use axum::{
    extract::Query,
    http::{header, HeaderMap, HeaderValue},
    Extension,
};
pub(crate) use mutations::{__path_change, __path_upload};
pub use mutations::{change, upload, Change};
use sea_orm::{
    ColumnTrait, ConnectionTrait, EntityTrait, FromQueryResult, QueryFilter, QueryOrder,
    QuerySelect,
};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{collections::HashSet, fs, path::PathBuf};

enum Source {
    Root(fm::FileRootRecord, PathBuf),
    Bucket(Box<(storage_profiles::Model, storage_buckets::Model)>),
}

impl Source {
    async fn load(ctx: &AppContext, kind: &str, target: &str) -> ApiResult<Self> {
        match kind {
            "files" => {
                let root = fm::find_root(ctx, target).await?;
                let dir = fm::resolve_existing_path(&root, "")?;
                Ok(Self::Root(root, dir))
            }
            "library" => {
                let bucket =
                    profiles::find_bucket(ctx, target.parse().map_err(|_| missing())?).await?;
                let profile = profiles::find_profile(ctx, bucket.storage_profile_id).await?;
                if !bucket.enabled || !profile.enabled || profile.tenant_id != bucket.tenant_id {
                    return Err(ApiError::bad_request("存储配置或存储桶已停用"));
                }
                Ok(Self::Bucket(Box::new((profile, bucket))))
            }
            _ => Err(missing()),
        }
    }
    fn digest(&self) -> String {
        let data = match self {
            Self::Root(r, dir) => json!([r.key, r.local_root, dir.to_string_lossy()]),
            Self::Bucket(pair) => {
                let (p, b) = pair.as_ref();
                json!([
                    p.tenant_id,
                    p.id,
                    p.provider,
                    p.endpoint,
                    p.region,
                    b.id,
                    b.bucket,
                    b.base_prefix,
                    b.local_root
                ])
            }
        };
        format!("{:x}", Sha256::digest(data.to_string().as_bytes()))
    }
}

pub(super) async fn fingerprint(ctx: &AppContext, kind: &str, target: &str) -> ApiResult<String> {
    if kind == "chat" {
        return Ok(String::new());
    }
    Ok(Source::load(ctx, kind, target).await?.digest())
}

async fn grant(
    ctx: &AppContext,
    slug: &str,
    bound: Option<Extension<ports::Bound>>,
    headers: &HeaderMap,
) -> ApiResult<(Source, Space, i32)> {
    let space = access::resolve(ctx, slug, bound).await?;
    let guest = access::current(ctx, &space, headers, false)?;
    let source = Source::load(ctx, &space.kind, &space.target)
        .await
        .map_err(|_| missing())?;
    if source.digest() != space.fingerprint {
        return Err(missing());
    }
    Ok((source, space, guest.id))
}

fn library(
    bucket: &storage_buckets::Model,
    space: &Space,
) -> sea_orm::Select<upload_files::Entity> {
    use upload_files::Column as C;
    let mut q = upload_files::Entity::find()
        .filter(C::StorageBucketId.eq(bucket.id))
        .filter(C::StorageProfileId.eq(bucket.storage_profile_id))
        .filter(C::Status.eq("active"));
    if !space.include_private {
        q = q.filter(sea_orm::Condition::any().add(C::Visibility.eq("public"))
            .add(sea_orm::sea_query::Expr::cust_with_values(
                "CAST(upload_files.id AS text) IN (SELECT path FROM public_space_entries WHERE space_id=$1 AND fingerprint=$2)",
                [sea_orm::Value::from(space.id),space.fingerprint.clone().into()])));
    }
    q
}

#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in=Query)]
pub struct FileQuery {
    #[serde(default)]
    path: String,
    #[serde(default)]
    offset: u32,
    #[serde(default)]
    keyword: String,
    /// Visitors may opt out when automatic publication is enabled.
    publish: Option<bool>,
}
#[derive(Serialize)]
struct Item {
    public_url: Option<String>,
    name: String,
    path: String,
    dir: bool,
    size: u64,
    modified: Option<String>,
}

const PAGE: usize = 100;
#[utoipa::path(
    get,
    path = "/public/spaces/{slug}/files",
    tag = "public-spaces",
    params(("slug"=String, Path),FileQuery),
    responses((status = 200, description = "访客列表，按指定存储过滤，每次最多 100 条。文件管理按相对目录浏览，素材库按名称搜索"))
)]
pub async fn browse(
    State(ctx): State<AppContext>,
    bound: Option<Extension<ports::Bound>>,
    Path(slug): Path<String>,
    headers: HeaderMap,
    Query(q): Query<FileQuery>,
) -> ApiResult<Response> {
    let (source, space, _) = grant(&ctx, &slug, bound, &headers).await?;
    if q.keyword.len() > 512 || q.path.len() > 4096 {
        return Err(missing());
    }
    let mut items = match source {
        Source::Bucket(pair) => {
            use upload_files::Column as C;
            let mut query = library(&pair.1, &space);
            if !q.keyword.is_empty() {
                query = query.filter(C::OriginalName.contains(&q.keyword))
            }
            query
                .order_by_desc(C::Id)
                .limit((PAGE + 1) as u64)
                .offset(u64::from(q.offset))
                .all(&ctx.db)
                .await?
                .into_iter()
                .map(|file| Item {
                    public_url: uploads::named_public_url(&file),
                    name: file.original_name,
                    path: file.id.to_string(),
                    dir: false,
                    size: file.size_bytes.unsigned_abs(),
                    modified: Some(file.updated_at.to_rfc3339()),
                })
                .collect::<Vec<_>>()
        }
        Source::Root(root, base) => {
            let rules = Rules::load(&ctx.db, &root.key, &space).await?;
            tokio::task::spawn_blocking(move || rules.list(&root, &base, &q))
                .await
                .map_err(|_| missing())??
        }
    };
    let more = items.len() > PAGE;
    items.truncate(PAGE);
    Ok(access::private(responses::ok(
        json!({"items":items,"more":more}),
    )))
}

#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in=Query)]
pub struct DownloadQuery {
    path: String,
}

#[utoipa::path(
    get,
    path = "/public/spaces/{slug}/download",
    tag = "public-spaces",
    params(("slug"=String, Path),DownloadQuery),
    responses((status = 200, description = "访客下载，仅接受当前入口列表中的 path，支持 Range 请求"))
)]
pub async fn download(
    State(ctx): State<AppContext>,
    bound: Option<Extension<ports::Bound>>,
    Path(slug): Path<String>,
    headers: HeaderMap,
    Query(q): Query<DownloadQuery>,
) -> ApiResult<Response> {
    let (source, space, _) = grant(&ctx, &slug, bound, &headers).await?;
    if q.path.is_empty() || q.path.len() > 4096 {
        return Err(missing());
    }
    let mut result = match source {
        Source::Bucket(pair) => {
            let (profile, bucket) = pair.as_ref();
            let id = q.path.parse::<i32>().map_err(|_| missing())?;
            let file = library(bucket, &space)
                .filter(upload_files::Column::Id.eq(id))
                .one(&ctx.db)
                .await?
                .ok_or_else(missing)?;
            uploads::shared_download(profile, bucket, &headers, &file).await
        }
        Source::Root(root, base) => {
            let rules = Rules::load(&ctx.db, &root.key, &space).await?;
            let path = rules.checked(&root, &base, &q.path)?;
            if !path.is_file() || !rules.allowed(&q.path, false) {
                return Err(missing());
            }
            fm::raw_file_response(
                &root,
                &q.path,
                &headers,
                fm::FileDisposition::Attachment,
                true,
            )
            .await
        }
    }
    .map_err(|_| missing())?;
    result.headers_mut().insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("default-src 'none'; sandbox"),
    );
    Ok(access::private(result))
}

fn statement(sql: &str, values: impl IntoIterator<Item = sea_orm::Value>) -> sea_orm::Statement {
    sea_orm::Statement::from_sql_and_values(sea_orm::DbBackend::Postgres, sql, values)
}

#[derive(FromQueryResult)]
struct EntryRecord {
    path: String,
    directory: bool,
    identity: String,
}

#[derive(FromQueryResult)]
struct Rule {
    path: String,
    published: bool,
    locked: bool,
}
struct Rules {
    private: bool,
    published: HashSet<String>,
    directories: HashSet<String>,
    locked: HashSet<String>,
    owned: std::collections::HashMap<String, String>,
}

fn identity(meta: &fs::Metadata) -> String {
    if meta.is_dir() {
        format!("dir:{:?}", meta.created().ok())
    } else {
        format!(
            "{}:{:?}:{:?}",
            meta.len(),
            meta.created().ok(),
            meta.modified().ok()
        )
    }
}
fn safe_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && !name.ends_with(['.', ' '])
        && !name.contains(['\\', ':', '/'])
        && !name.chars().any(char::is_control)
}

// A differently cased name may still refer to a protected file on these systems.
fn lock_key(path: &str) -> String {
    if cfg!(any(windows, target_os = "macos")) {
        path.to_lowercase()
    } else {
        path.to_owned()
    }
}

fn linked(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    meta.is_symlink()
}

impl Rules {
    async fn load(db: &impl ConnectionTrait, key: &str, space: &Space) -> ApiResult<Self> {
        let private = space.include_private;
        let rows = Rule::find_by_statement(statement(
            "SELECT path, enabled AND visibility = 'public' AS published,
                    password_hash IS NOT NULL AS locked
             FROM managed_file_access_rules
             WHERE root_key = $1 AND (password_hash IS NOT NULL
                    OR (enabled AND visibility = 'public'))",
            [key.into()],
        ))
        .all(db)
        .await?;
        let mut index = Self::index(rows, private);
        if !private {
            // Items without an explicit access rule remain local to this grant.
            let entries = EntryRecord::find_by_statement(statement(
                "SELECT path,directory,identity FROM public_space_entries e WHERE space_id=$1 AND fingerprint=$2
                 AND NOT EXISTS (SELECT 1 FROM managed_file_access_rules r WHERE r.root_key=$3 AND r.path=e.path)",
                [space.id.into(),space.fingerprint.clone().into(),key.into()]
            )).all(db).await?;
            for EntryRecord {
                path,
                directory: dir,
                identity,
            } in entries
            {
                for (i, _) in path.match_indices('/') {
                    index.directories.insert(path[..i].to_owned());
                }
                if dir {
                    index.directories.insert(path.clone());
                } else {
                    index.published.insert(path.clone());
                }
                index.owned.insert(path, identity);
            }
        }
        Ok(index)
    }

    fn index(rows: Vec<Rule>, private: bool) -> Self {
        let mut published = HashSet::new();
        let mut directories = HashSet::new();
        let mut locked = HashSet::new();
        for rule in rows {
            if rule.locked {
                locked.insert(lock_key(&rule.path));
            } else if rule.published && rule.path.split('/').all(safe_name) {
                for (i, _) in rule.path.match_indices('/') {
                    directories.insert(rule.path[..i].to_owned());
                }
                published.insert(rule.path);
            }
        }
        Self {
            private,
            published,
            directories,
            locked,
            owned: Default::default(),
        }
    }

    fn allowed(&self, path: &str, dir: bool) -> bool {
        if !self.locked.is_empty() && self.locked.contains(&lock_key(path)) {
            return false;
        }
        self.private
            || if dir {
                self.directories.contains(path)
            } else {
                self.published.contains(path)
            }
    }

    fn same_item(&self, path: &str, meta: &fs::Metadata) -> bool {
        self.owned
            .get(path)
            .is_none_or(|stamp| *stamp == identity(meta))
    }
    fn checked(
        &self,
        root: &fm::FileRootRecord,
        base: &std::path::Path,
        path: &str,
    ) -> ApiResult<PathBuf> {
        if path.is_empty() {
            return Ok(base.to_owned());
        }
        let mut target = base.to_owned();
        for part in path.split('/') {
            if !safe_name(part) {
                return Err(missing());
            }
            target.push(part);
            let meta = fs::symlink_metadata(&target).map_err(|_| missing())?;
            let relative = target
                .strip_prefix(base)
                .map_err(|_| missing())?
                .to_string_lossy()
                .replace('\\', "/");
            if linked(&meta) || !self.same_item(&relative, &meta) {
                return Err(missing());
            }
            if meta.is_dir() {
                if !self.allowed(&relative, true) {
                    return Err(missing());
                }
            }
        }
        // Exact comparison also rejects Windows short names and case aliases.
        let canonical = fm::resolve_existing_path(root, path).map_err(|_| missing())?;
        if canonical.as_os_str() != target.as_os_str() {
            return Err(missing());
        }
        Ok(canonical)
    }
    fn list(
        &self,
        root: &fm::FileRootRecord,
        base: &std::path::Path,
        q: &FileQuery,
    ) -> ApiResult<Vec<Item>> {
        let target = self.checked(root, base, &q.path)?;
        let needle = q.keyword.to_lowercase();
        let mut items = Vec::new();
        for entry in fs::read_dir(target).map_err(|_| missing())?.flatten() {
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            if !safe_name(&name) || !name.to_lowercase().contains(&needle) {
                continue;
            }
            let Ok(meta) = fs::symlink_metadata(entry.path()) else {
                continue;
            };
            if linked(&meta) || (!meta.is_file() && !meta.is_dir()) {
                continue;
            }
            let path = if q.path.is_empty() {
                name.clone()
            } else {
                format!("{}/{name}", q.path)
            };
            if self.allowed(&path, meta.is_dir()) && self.same_item(&path, &meta) {
                items.push(Item {
                    public_url: (!meta.is_dir()
                        && self.published.contains(&path)
                        && !self.owned.contains_key(&path))
                    .then(|| links::link_path("files", &root.key, &path)),
                    name,
                    path,
                    dir: meta.is_dir(),
                    size: meta.len(),
                    modified: meta
                        .modified()
                        .ok()
                        .map(|t| chrono::DateTime::<chrono::Utc>::from(t).to_rfc3339()),
                });
            }
        }
        items.sort_unstable_by(|a, b| b.dir.cmp(&a.dir).then_with(|| a.name.cmp(&b.name)));
        Ok(items
            .into_iter()
            .skip(q.offset as usize)
            .take(PAGE + 1)
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_paths_and_aliases_stay_private() {
        for part in [
            "", "..", ".git", ".env", "x/y", r"x\y", "x:secret", "a.", "a ", "\0",
        ] {
            assert!(!safe_name(part));
        }
        assert!(safe_name("公开 文档.7z"));
    }

    #[test]
    fn directory_visibility_and_file_locks_are_independent() {
        for private in [true, false] {
            let rules = Rules::index(
                vec![
                    Rule {
                        path: "photos/2026/file.txt".into(),
                        published: true,
                        locked: false,
                    },
                    Rule {
                        path: "locked/doc".into(),
                        published: true,
                        locked: true,
                    },
                    Rule {
                        path: "empty/.hidden".into(),
                        published: true,
                        locked: false,
                    },
                ],
                private,
            );
            assert!(rules.allowed("photos", true));
            assert!(rules.allowed("photos/2026", true));
            assert!(rules.allowed("photos/2026/file.txt", false));
            assert_eq!(rules.allowed("photo", true), private);
            assert_eq!(rules.allowed("photos/private", false), private);
            assert_eq!(rules.allowed("locked", true), private);
            assert_eq!(rules.allowed("empty", true), private);
            assert!(!rules.allowed("locked/doc", false));
            if cfg!(any(windows, target_os = "macos")) {
                assert!(!rules.allowed("LOCKED/DOC", false));
            }
        }
    }
}
