use super::*;
use crate::services::recycle_bin::{self, Deletion};
use axum::extract::Multipart;
use sea_orm::TransactionTrait;
use std::io::Write;

#[derive(Deserialize, utoipa::ToSchema, Debug, Clone, Copy)]
#[serde(rename_all = "snake_case")]
enum Action {
    Create,
    Folder,
    Rename,
    Read,
    Edit,
    Delete,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct Change {
    action: Action,
    #[serde(default)]
    path: String,
    #[serde(default)]
    name: String,
    content: Option<String>,
}

impl Change {
    fn allowed(&self, p: Permissions) -> bool {
        match self.action {
            Action::Create | Action::Folder => p.create,
            Action::Read => true, // Same visible files as download, limited to small UTF-8 text.
            Action::Edit => p.edit,
            Action::Rename => p.rename,
            Action::Delete => p.delete,
        }
    }
}

#[utoipa::path(post,path="/public/spaces/{slug}/change",tag="public-spaces",params(("slug"=String,Path)),request_body=Change,
responses((status=200,description="按入口授权新建、读取或编辑文本、重命名、移至回收站。path 来自列表"),(status=403,description="未授权")))]
pub async fn change(
    State(ctx): State<AppContext>,
    bound: Option<Extension<ports::Bound>>,
    Path(slug): Path<String>,
    headers: HeaderMap,
    Json(data): Json<Change>,
) -> ApiResult<Response> {
    let (source, space, guest) = grant(&ctx, &slug, bound, &headers).await?;
    require(data.allowed(space.permissions))?;
    execute(&ctx, source, &space, guest, data, None).await
}

#[utoipa::path(post,path="/public/spaces/{slug}/upload",tag="public-spaces",params(("slug"=String,Path),("X-Public-Space"=String,Header,description="1"),FileQuery),
request_body(content=String,content_type="multipart/form-data",description="file，单文件上限为系统设置与 64 MiB 的较小值"),
responses((status=200,description="仅上传到本入口可访问的位置，不覆盖同名文件")))]
pub async fn upload(
    State(ctx): State<AppContext>,
    bound: Option<Extension<ports::Bound>>,
    Path(slug): Path<String>,
    headers: HeaderMap,
    Query(q): Query<FileQuery>,
    form: Multipart,
) -> ApiResult<Response> {
    let (source, space, guest) = grant(&ctx, &slug, bound, &headers).await?;
    require(space.permissions.upload)?;
    let _slot = attachments::upload_slot()?;
    let (name, bytes) = attachments::receive(&ctx, &headers, form, 64 * 1024 * 1024).await?;
    let data = Change {
        action: Action::Create,
        path: q.path,
        name,
        content: None,
    };
    let publish = space.permissions.auto_publish == Some(true) && q.publish.unwrap_or(true);
    execute(
        &ctx,
        source,
        &space,
        guest,
        data,
        Some(Upload { bytes, publish }),
    )
    .await
}

struct Upload {
    bytes: Vec<u8>,
    publish: bool,
}

async fn execute(
    ctx: &AppContext,
    source: Source,
    space: &Space,
    guest: i32,
    data: Change,
    upload: Option<Upload>,
) -> ApiResult<Response> {
    if data.path.len() > 4096 || data.path.contains('\0') {
        return Err(missing());
    }
    if matches!(
        data.action,
        Action::Create | Action::Folder | Action::Rename
    ) {
        uploads::validate_local_filename(&data.name)?;
        if !safe_name(&data.name) {
            return Err(ApiError::bad_request("文件名无效"));
        }
        if matches!(data.action, Action::Create) && upload.is_none() {
            uploads::ensure_allowed_extension(
                &ctx.db,
                uploads::file_extension(&data.name).as_deref(),
            )
            .await?;
        }
    }
    if matches!(data.action, Action::Edit) {
        fm::validate_editable_content(
            data.content
                .as_deref()
                .ok_or_else(|| ApiError::bad_request("缺少文本内容"))?,
        )?;
    }
    // Serialize mutations on the same storage and recheck the grant after streaming an upload.
    // Use one transaction for the grant and its data, including in single-connection pools.
    let tx = ctx.db.begin().await?;
    let acquired: bool = tx
        .query_one(statement(
            "SELECT pg_try_advisory_xact_lock(hashtextextended($1,0)) AS acquired",
            [space.fingerprint.clone().into()],
        ))
        .await?
        .ok_or_else(missing)?
        .try_get("", "acquired")?;
    if !acquired {
        return Err(ApiError::bad_request(
            "当前存储正在处理其他操作，请稍后重试",
        ));
    }
    tx.query_one(statement(
        "SELECT id FROM public_spaces WHERE id=$1 AND enabled AND revision=$2 FOR SHARE",
        [space.id.into(), space.revision.into()],
    ))
    .await?
    .ok_or_else(missing)?;
    let actor = format!("公共入口 {} · 访客 {guest}", space.slug);
    let publish = upload.as_ref().is_some_and(|upload| upload.publish);
    let bytes = upload.map(|upload| upload.bytes);
    let public_url = publish.then(|| {
        let path = if data.path.is_empty() {
            data.name.clone()
        } else {
            format!("{}/{}", data.path, data.name)
        };
        links::link_path(&space.kind, &space.target, &path)
    });
    let audit = if bytes.is_some() {
        "Upload".to_string()
    } else {
        format!("{:?}", data.action)
    };
    let op = Operation {
        ctx,
        space,
        actor: &actor,
        publish,
        tx,
    };
    let content = match source {
        Source::Bucket(pair) => op.bucket(*pair, data, bytes).await?,
        Source::Root(root, base) => {
            let content = op.files(&root, &base, data, bytes).await?;
            op.tx.commit().await?;
            content
        }
    };
    tracing::info!(
        space = space.id,
        guest,
        action = audit,
        "public storage operation"
    );
    Ok(access::private(responses::ok(
        json!({"content":content,"public_url":public_url}),
    )))
}

struct Operation<'a> {
    ctx: &'a AppContext,
    space: &'a Space,
    actor: &'a str,
    publish: bool,
    tx: sea_orm::DatabaseTransaction,
}

impl Operation<'_> {
    async fn track(&self, path: &str, dir: bool, stamp: &str) -> ApiResult<()> {
        self.tx.execute(statement(
            "INSERT INTO public_space_entries(space_id,fingerprint,path,directory,identity) VALUES($1,$2,$3,$4,$5)
             ON CONFLICT(space_id,fingerprint,path) DO UPDATE SET directory=excluded.directory,identity=excluded.identity",
            [self.space.id.into(),self.space.fingerprint.clone().into(),path.into(),dir.into(),stamp.into()]
        )).await?;
        Ok(())
    }

    async fn bucket(
        self,
        (profile, bucket): (storage_profiles::Model, storage_buckets::Model),
        data: Change,
        bytes: Option<Vec<u8>>,
    ) -> ApiResult<Option<String>> {
        let ctx = self.ctx;
        if matches!(data.action, Action::Create) && data.path.is_empty() {
            let id = uploads::store_shared(
                &self.tx,
                profile,
                bucket,
                data.name,
                bytes.unwrap_or_default(),
                self.publish,
            )
            .await?;
            self.track(&id.to_string(), false, "").await?;
            self.tx.commit().await?;
            return Ok(None);
        }
        let id = data.path.parse::<i32>().map_err(|_| missing())?;
        let txn = self.tx;
        let file = library(&bucket, self.space)
            .filter(upload_files::Column::Id.eq(id))
            .lock_exclusive()
            .one(&txn)
            .await?
            .ok_or_else(missing)?;
        match data.action {
            Action::Read => {
                uploads::ensure_editable_upload(&file)?;
                return Ok(Some(
                    uploads::read_editable_upload_text(&profile, &bucket, &file)
                        .await?
                        .0,
                ));
            }
            Action::Rename => {
                uploads::ensure_allowed_extension(
                    &txn,
                    uploads::file_extension(&data.name).as_deref(),
                )
                .await?;
                uploads::rename_stored(ctx, (txn, file, profile, bucket), &data.name).await?;
            }
            Action::Edit => {
                uploads::edit_stored(
                    ctx,
                    (txn, file, profile, bucket),
                    data.content.unwrap_or_default(),
                )
                .await?;
            }
            Action::Delete => {
                let deletion = Deletion::guest("uploads", id, &file.original_name, self.actor);
                let remote = (profile.provider == "s3_compatible").then_some((profile, bucket));
                recycle_bin::delete_locked_upload(txn, file, deletion, remote.as_ref()).await?;
            }
            _ => return Err(missing()),
        }
        Ok(None)
    }

    async fn destination(
        &self,
        root: &fm::FileRootRecord,
        dir: &str,
        name: &str,
    ) -> ApiResult<String> {
        let path = if dir.is_empty() {
            name.to_owned()
        } else {
            format!("{dir}/{name}")
        };
        if path.len() > 4096 {
            return Err(missing());
        }
        let reserved:bool=self.tx.query_one(statement(
            "SELECT EXISTS(SELECT 1 FROM managed_file_access_rules WHERE root_key=$1 AND lower(path)=lower($2)) AS reserved",
            [root.key.clone().into(),path.as_str().into()]
        )).await?.ok_or_else(missing)?.try_get("","reserved")?;
        if reserved {
            return Err(conflict());
        }
        Ok(path)
    }

    async fn files(
        &self,
        root: &fm::FileRootRecord,
        base: &std::path::Path,
        data: Change,
        bytes: Option<Vec<u8>>,
    ) -> ApiResult<Option<String>> {
        let rules = Rules::load(&self.tx, &root.key, self.space).await?;
        let path = &data.path;
        let target = rules.checked(root, base, path)?;
        let meta = fs::symlink_metadata(&target).map_err(|_| missing())?;
        if matches!(data.action, Action::Create | Action::Folder) {
            if !meta.is_dir() {
                return Err(missing());
            }
            let next = self.destination(root, path, &data.name).await?;
            if self.publish {
                links::publish_file(&self.tx, &root.key, &next, None).await?;
            }
            let new = target.join(data.name);
            if matches!(data.action, Action::Folder) {
                fs::create_dir(&new).map_err(|_| conflict())?;
            } else {
                let bytes = bytes.unwrap_or_default();
                let new = new.clone();
                tokio::task::spawn_blocking(move || write_file(&new, &bytes, false))
                    .await
                    .map_err(|_| missing())??;
            }
            let meta = fs::symlink_metadata(new).map_err(|_| missing())?;
            self.track(&next, meta.is_dir(), &identity(&meta)).await?;
            return Ok(None);
        }
        if path.is_empty()
            || !rules.allowed(path, meta.is_dir())
            || !(meta.is_file() || meta.is_dir())
        {
            return Err(missing());
        }
        if meta.is_dir()
            && fs::read_dir(&target)
                .map_err(|_| missing())?
                .next()
                .is_some()
        {
            return Err(ApiError::bad_request("仅允许操作空文件夹"));
        }
        match data.action {
            Action::Read | Action::Edit if meta.is_file() => {
                let old = fm::read_editable_text_file(&target, &meta)?;
                if matches!(data.action, Action::Read) {
                    return Ok(Some(old));
                }
                write_file(
                    &target,
                    data.content.as_deref().unwrap_or_default().as_bytes(),
                    true,
                )?;
                let stamp = identity(&fs::metadata(&target).map_err(|_| missing())?);
                self.tx.execute(statement(
                    "UPDATE public_space_entries SET identity=$1 WHERE fingerprint=$2 AND path=$3 AND identity=$4",
                    [stamp.into(), self.space.fingerprint.clone().into(), path.as_str().into(), identity(&meta).into()],
                )).await?;
            }
            Action::Rename => {
                if meta.is_file() {
                    uploads::ensure_allowed_extension(
                        &self.tx,
                        uploads::file_extension(&data.name).as_deref(),
                    )
                    .await?;
                }
                let parent = path.rsplit_once('/').map_or("", |(p, _)| p);
                let next = self.destination(root, parent, &data.name).await?;
                let new = target.with_file_name(&data.name);
                if fs::symlink_metadata(&new).is_ok() {
                    return Err(conflict());
                }
                self.tx.execute(statement(
                    "UPDATE managed_file_access_rules SET path=$3,updated_by=NULL WHERE root_key=$1 AND path=$2 AND password_hash IS NULL",
                    [root.key.clone().into(), path.as_str().into(), next.as_str().into()],
                )).await?;
                self.tx.execute(statement(
                    "UPDATE public_space_entries SET path=$1 WHERE fingerprint=$2 AND path=$3 AND identity=$4",
                    [next.into(), self.space.fingerprint.clone().into(), path.as_str().into(), identity(&meta).into()],
                )).await?;
                fs::rename(target, new).map_err(|_| conflict())?;
            }
            Action::Delete => {
                let deletion =
                    Deletion::guest("files", format!("{}:{path}", root.key), path, self.actor);
                self.tx.execute(statement(
                    "DELETE FROM managed_file_access_rules WHERE root_key=$1 AND path=$2 AND password_hash IS NULL",
                    [root.key.clone().into(), path.as_str().into()],
                )).await?;
                self.tx
                    .execute(statement(
                        "DELETE FROM public_space_entries WHERE fingerprint=$1 AND path=$2",
                        [self.space.fingerprint.clone().into(), path.as_str().into()],
                    ))
                    .await?;
                recycle_bin::stage_files(&self.tx, deletion, &[target]).await?;
            }
            _ => return Err(missing()),
        }
        Ok(None)
    }
}

fn conflict() -> ApiError {
    ApiError::bad_request("目标已存在或不可写")
}
fn write_file(path: &std::path::Path, bytes: &[u8], replace: bool) -> ApiResult<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().ok_or_else(missing)?)
        .map_err(|_| conflict())?;
    tmp.write_all(bytes).map_err(|_| conflict())?;
    if replace {
        tmp.persist(path).map_err(|_| conflict())?;
    } else {
        tmp.persist_noclobber(path).map_err(|_| conflict())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy_entries_are_read_only_and_actions_require_individual_grants() {
        let legacy: Permissions = serde_json::from_str("{}").unwrap();
        let cases = [
            ("create", "create"),
            ("folder", "create"),
            ("edit", "edit"),
            ("rename", "rename"),
            ("delete", "delete"),
        ];
        let preview: Change = serde_json::from_value(json!({"action":"read"})).unwrap();
        assert!(preview.allowed(legacy));
        for (action, permission) in cases {
            let data: Change = serde_json::from_value(json!({"action":action})).unwrap();
            assert!(!data.allowed(legacy));
            for grant in [
                "upload",
                "create",
                "edit",
                "rename",
                "delete",
                "chat_files",
                "chat_images",
            ] {
                let p = serde_json::from_value(json!({(grant):true})).unwrap();
                assert_eq!(
                    data.allowed(p),
                    grant == permission,
                    "{action} with {grant}"
                );
            }
        }
    }

    #[test]
    fn new_file_cannot_replace_an_existing_or_private_path() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("notes.txt");
        write_file(&path, b"original", false).unwrap();
        assert!(write_file(&path, b"overwrite", false).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"original");
        write_file(&path, b"edit", true).unwrap();
        assert_eq!(fs::read(path).unwrap(), b"edit");
    }
}
