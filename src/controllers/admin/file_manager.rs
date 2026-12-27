#![allow(clippy::missing_errors_doc)]

use std::{
    fmt::Write as _,
    fs,
    path::{Component, Path as FsPath, PathBuf},
};

use axum::{
    extract::{multipart::Field, Multipart},
    http::{header, HeaderMap, HeaderName, HeaderValue},
    response::IntoResponse,
    Form,
};
use loco_rs::{hash, prelude::*};
use sea_orm::{ActiveModelTrait, ColumnTrait, EntityTrait, IntoActiveModel, QueryFilter, Set};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    controllers::admin::{authorize, SessionExt},
    errors::{ApiError, ApiResult},
    models::{_entities::managed_file_access_rules, admin_logs, system_settings},
    responses::{self, ApiResponse, EmptyData},
    services::{file_stream, storage},
};

pub(super) const ROOTS_SETTING_KEY: &str = "file_manager.roots";
const VISIBILITY_PRIVATE: &str = "private";
const VISIBILITY_PUBLIC: &str = "public";
const MAX_EDITABLE_FILE_BYTES: u64 = 1024 * 1024;

#[derive(Debug, Clone, Deserialize, Serialize, utoipa::ToSchema)]
pub struct FileRootRecord {
    pub key: String,
    pub name: String,
    pub url_path: String,
    pub local_root: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize, utoipa::ToSchema)]
pub struct ManagedFileRecord {
    pub name: String,
    pub path: String,
    pub url: String,
    pub public_url: Option<String>,
    pub visibility: String,
    pub requires_password: bool,
    pub is_dir: bool,
    pub extension: Option<String>,
    pub mime_type: Option<String>,
    pub size_bytes: i64,
    pub updated_at: Option<String>,
}

#[derive(Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct FileBrowserRecord {
    pub root: FileRootRecord,
    pub path: String,
    pub directories: Vec<ManagedFileRecord>,
    pub files: Vec<ManagedFileRecord>,
}

#[derive(Debug, Deserialize, Serialize, utoipa::IntoParams, utoipa::ToSchema)]
#[into_params(parameter_in = Query)]
pub struct FileBrowserParams {
    pub root_key: String,
    pub path: Option<String>,
}

#[derive(Debug, Deserialize, Serialize, utoipa::IntoParams, utoipa::ToSchema)]
#[into_params(parameter_in = Query)]
pub struct FilePathParams {
    pub root_key: String,
    pub path: String,
}

#[derive(Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct ManagedFileContentRecord {
    pub content: String,
    pub size_bytes: i64,
    pub updated_at: Option<String>,
}

#[derive(Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct UpdateFileContentParams {
    /// Last modified time returned by read_content. Reject stale saves.
    #[serde(default)]
    pub expected_updated_at: Option<String>,
    pub root_key: String,
    pub path: String,
    pub content: String,
}

#[derive(Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct CreateFileFolderParams {
    pub root_key: String,
    pub path: String,
}

#[derive(Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct CreateManagedFileParams {
    pub root_key: String,
    pub path: String,
    #[serde(default)]
    pub content: String,
}

#[derive(Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct RenameFileParams {
    pub root_key: String,
    pub path: String,
    pub name: String,
}

#[derive(Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct UpdateFileAccessParams {
    pub root_key: String,
    pub path: String,
    pub visibility: String,
    pub password: Option<String>,
    pub clear_password: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct PublicFilePasswordParams {
    #[serde(default)]
    pub password: String,
    pub access: Option<String>,
}

#[utoipa::path(
    get,
    path = "/api/admin/files/roots",
    tag = "admin-files",
    security(("bearer_auth" = [])),
    responses((status = 200, body = ApiResponse<Vec<FileRootRecord>>))
)]
#[debug_handler]
pub async fn roots(auth: auth::JWT, State(ctx): State<AppContext>) -> ApiResult<Response> {
    authorize(&ctx, &auth, "system:file:list").await?;
    Ok(responses::ok(file_roots(&ctx).await?))
}

#[utoipa::path(
    get,
    path = "/api/admin/files/browser",
    tag = "admin-files",
    security(("bearer_auth" = [])),
    params(FileBrowserParams),
    responses((status = 200, body = ApiResponse<FileBrowserRecord>))
)]
#[debug_handler]
pub async fn browser(
    auth: auth::JWT,
    session: SessionExt,
    State(ctx): State<AppContext>,
    Query(params): Query<FileBrowserParams>,
) -> ApiResult<Response> {
    authorize(&ctx, &auth, "system:file:list").await?;
    let root = interactive_root(&ctx, &auth, &session, &params.root_key).await?;
    let relative = normalize_relative_path(params.path.as_deref())?;
    let directory = resolve_existing_path(&root, &relative)?;
    if !directory.is_dir() {
        return Err(ApiError::bad_request("path is not a directory"));
    }

    let mut directories = Vec::new();
    let mut file_entries = Vec::new();
    for entry in fs::read_dir(directory).map_err(|_| ApiError::internal("failed to list files"))? {
        let entry = entry.map_err(|_| ApiError::internal("failed to list files"))?;
        let metadata = entry
            .metadata()
            .map_err(|_| ApiError::internal("failed to read file metadata"))?;
        let name = entry.file_name().to_string_lossy().to_string();
        let item_path = join_relative_path(&relative, &name);
        if metadata.is_dir() {
            directories.push(file_record(&root, &item_path, &name, &metadata, None));
        } else if metadata.is_file() {
            file_entries.push((item_path, name, metadata));
        }
    }
    let rules = access_rules_for_paths(
        &ctx,
        &root.key,
        file_entries
            .iter()
            .map(|(path, _, _)| path.as_str())
            .collect::<Vec<_>>(),
    )
    .await?;
    let mut files = file_entries
        .iter()
        .map(|(path, name, metadata)| {
            let rule = rules.iter().find(|rule| rule.path == *path);
            file_record(&root, path, name, metadata, rule)
        })
        .collect::<Vec<_>>();
    directories.sort_by(|left, right| left.name.cmp(&right.name));
    files.sort_by(|left, right| left.name.cmp(&right.name));

    Ok(responses::ok(FileBrowserRecord {
        root,
        path: relative,
        directories,
        files,
    }))
}

#[utoipa::path(
    post,
    path = "/api/admin/files/folders",
    tag = "admin-files",
    security(("bearer_auth" = [])),
    request_body = CreateFileFolderParams,
    responses((status = 200, body = ApiResponse<ManagedFileRecord>))
)]
#[debug_handler]
pub async fn create_folder(
    auth: auth::JWT,
    session: SessionExt,
    State(ctx): State<AppContext>,
    Json(params): Json<CreateFileFolderParams>,
) -> ApiResult<Response> {
    let user = authorize(&ctx, &auth, "system:file:create").await?;
    let root = interactive_root(&ctx, &auth, &session, &params.root_key).await?;
    let relative = normalize_required_path(&params.path)?;
    let target = resolve_new_path(&root, &relative)?;
    if target.exists() {
        return Err(ApiError::bad_request("target path already exists"));
    }
    fs::create_dir(&target).map_err(|_| ApiError::internal("failed to create folder"))?;
    let metadata =
        fs::metadata(&target).map_err(|_| ApiError::internal("failed to read folder"))?;
    let name = file_name(&relative)?;
    record_file_log(
        &ctx,
        &user,
        "create_folder",
        format!("创建文件目录：{relative}"),
        Some(200),
        None,
    )
    .await;
    Ok(responses::ok(file_record(
        &root, &relative, &name, &metadata, None,
    )))
}

#[utoipa::path(
    post,
    path = "/api/admin/files",
    tag = "admin-files",
    security(("bearer_auth" = [])),
    request_body = CreateManagedFileParams,
    responses((status = 200, body = ApiResponse<ManagedFileRecord>))
)]
#[debug_handler]
pub async fn create_file(
    auth: auth::JWT,
    session: SessionExt,
    State(ctx): State<AppContext>,
    Json(params): Json<CreateManagedFileParams>,
) -> ApiResult<Response> {
    let user = authorize(&ctx, &auth, "system:file:create").await?;
    let root = interactive_root(&ctx, &auth, &session, &params.root_key).await?;
    let relative = normalize_required_path(&params.path)?;
    let target = resolve_new_path(&root, &relative)?;
    if target.exists() {
        return Err(ApiError::bad_request("target path already exists"));
    }
    validate_editable_content(&params.content)?;
    fs::write(&target, params.content.as_bytes())
        .map_err(|_| ApiError::internal("failed to create file"))?;
    let metadata = fs::metadata(&target).map_err(|_| ApiError::internal("failed to read file"))?;
    let name = file_name(&relative)?;
    record_file_log(
        &ctx,
        &user,
        "create_file",
        format!("新建文件：{relative}"),
        Some(200),
        None,
    )
    .await;
    Ok(responses::ok(file_record(
        &root, &relative, &name, &metadata, None,
    )))
}

#[utoipa::path(
    post,
    path = "/api/admin/files/upload",
    tag = "admin-files",
    security(("bearer_auth" = [])),
    request_body(content = String, content_type = "multipart/form-data",description="root_key、path 和 file，可选 publish=1 同时公开文件，必须有文件修改权限，不支持工作区附件"),
    responses((status = 200, body = ApiResponse<ManagedFileRecord>))
)]
#[debug_handler]
pub async fn upload(
    auth: auth::JWT,
    session: SessionExt,
    State(ctx): State<AppContext>,
    mut multipart: Multipart,
) -> ApiResult<Response> {
    let user = authorize(&ctx, &auth, "system:file:create").await?;
    let max_bytes = system_settings::upload_limit_bytes(&ctx.db).await?;
    let mut root_key = None;
    let mut directory = String::new();
    let mut uploaded = None;
    let mut attachment = false;
    let mut publish = false;

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|_| ApiError::bad_request("invalid multipart payload"))?
    {
        let name = field.name().unwrap_or_default().to_string();
        match name.as_str() {
            "file" => {
                let original_name = field.file_name().unwrap_or("upload.bin").to_string();
                let bytes = read_file_field(field, max_bytes).await?;
                uploaded = Some((sanitize_filename(&original_name), bytes));
            }
            "publish" => {
                publish = field.text().await.is_ok_and(|v| v == "1");
            }
            "attachment" => {
                attachment = field.text().await.is_ok_and(|v| v == "1");
            }
            "root_key" => {
                root_key = Some(
                    field
                        .text()
                        .await
                        .map_err(|_| ApiError::bad_request("failed to read root_key"))?,
                );
            }
            "path" => {
                directory = field
                    .text()
                    .await
                    .map_err(|_| ApiError::bad_request("failed to read path"))?;
            }
            _ => {}
        }
    }

    let root_key = root_key.ok_or_else(|| ApiError::bad_request("root_key is required"))?;
    let (filename, bytes) = uploaded.ok_or_else(|| ApiError::bad_request("file is required"))?;
    let root = interactive_root(&ctx, &auth, &session, &root_key).await?;
    if publish {
        if attachment || root.key.starts_with("claurst.") {
            return Err(ApiError::forbidden("工作区文件不能公开"));
        }
        authorize(&ctx, &auth, "system:file:update").await?;
    }
    let directory = normalize_relative_path(Some(&directory))?;
    let relative = if attachment {
        if !root.key.starts_with("claurst.") || !directory.is_empty() {
            return Err(ApiError::bad_request("附件必须保存到当前工作目录"));
        }
        let folder = "claurst-attachments";
        let parent = resolve_new_path(&root, folder)?;
        if let Err(error) = fs::create_dir(&parent) {
            if error.kind() != std::io::ErrorKind::AlreadyExists {
                return Err(ApiError::internal("无法创建附件目录"));
            }
        }
        let _ = resolve_existing_path(&root, folder)?;
        format!("{folder}/{}-{filename}", Uuid::new_v4().simple())
    } else {
        join_relative_path(&directory, &filename)
    };
    let target = resolve_new_path(&root, &relative)?;
    if target.exists() {
        return Err(ApiError::bad_request("target file already exists"));
    }
    let access = if publish {
        use sea_orm::TransactionTrait;
        let tx = ctx.db.begin().await?;
        super::public_spaces::publish_file(&tx, &root.key, &relative, Some(user.id)).await?;
        Some(tx)
    } else {
        None
    };
    {
        use std::io::Write;
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
            .map_err(|_| ApiError::bad_request("无法创建文件，请检查同名文件和目录权限"))?;
        if file.write_all(&bytes).is_err() {
            drop(file);
            let _ = fs::remove_file(&target);
            return Err(ApiError::internal("failed to save file"));
        }
    }
    let metadata = fs::metadata(&target).map_err(|_| ApiError::internal("failed to read file"))?;
    let rule = if let Some(tx) = access {
        tx.commit().await?;
        access_rule_for_path(&ctx, &root.key, &relative).await?
    } else {
        None
    };
    record_file_log(
        &ctx,
        &user,
        "upload",
        format!("上传文件：{relative}"),
        Some(200),
        None,
    )
    .await;
    Ok(responses::ok(file_record(
        &root,
        &relative,
        &filename,
        &metadata,
        rule.as_ref(),
    )))
}

#[utoipa::path(
    put,
    path = "/api/admin/files/rename",
    tag = "admin-files",
    security(("bearer_auth" = [])),
    request_body = RenameFileParams,
    responses((status = 200, body = ApiResponse<ManagedFileRecord>))
)]
#[debug_handler]
pub async fn rename(
    auth: auth::JWT,
    session: SessionExt,
    State(ctx): State<AppContext>,
    Json(params): Json<RenameFileParams>,
) -> ApiResult<Response> {
    let user = authorize(&ctx, &auth, "system:file:update").await?;
    let root = interactive_root(&ctx, &auth, &session, &params.root_key).await?;
    let relative = normalize_required_path(&params.path)?;
    let source = resolve_existing_path(&root, &relative)?;
    let name = sanitize_filename(&params.name);
    let parent = parent_relative_path(&relative);
    let target_relative = join_relative_path(parent.as_deref().unwrap_or_default(), &name);
    let target = resolve_new_path(&root, &target_relative)?;
    if target.exists() {
        return Err(ApiError::bad_request("target path already exists"));
    }
    fs::rename(&source, &target).map_err(|_| ApiError::internal("failed to rename file"))?;
    update_access_rule_path(&ctx, &root.key, &relative, &target_relative, user.id).await?;
    let metadata = fs::metadata(&target).map_err(|_| ApiError::internal("failed to read file"))?;
    record_file_log(
        &ctx,
        &user,
        "rename",
        format!("重命名文件：{relative} -> {target_relative}"),
        Some(200),
        None,
    )
    .await;
    let rule = access_rule_for_path(&ctx, &root.key, &target_relative).await?;
    Ok(responses::ok(file_record(
        &root,
        &target_relative,
        &name,
        &metadata,
        rule.as_ref(),
    )))
}

#[utoipa::path(
    delete,
    path = "/api/admin/files",
    tag = "admin-files",
    security(("bearer_auth" = [])),
    params(FilePathParams),
    responses((status = 200, body = ApiResponse<EmptyData>))
)]
#[debug_handler]
pub async fn delete(
    auth: auth::JWT,
    session: SessionExt,
    State(ctx): State<AppContext>,
    Query(params): Query<FilePathParams>,
) -> ApiResult<Response> {
    let user = authorize(&ctx, &auth, "system:file:delete").await?;
    let root = interactive_root(&ctx, &auth, &session, &params.root_key).await?;
    let relative = normalize_required_path(&params.path)?;
    let target = resolve_existing_path(&root, &relative)?;
    if target.is_dir()
        && fs::read_dir(&target)
            .map_err(|_| ApiError::internal("failed to read folder"))?
            .next()
            .is_some()
    {
        return Err(ApiError::bad_request("folder is not empty"));
    }
    let is_file = target.is_file();
    crate::services::recycle_bin::delete_files(
        &ctx.db,
        crate::services::recycle_bin::Deletion::new(
            "files",
            format!("{}:{relative}", root.key),
            &relative,
            &user,
        ),
        &[target],
    )
    .await?;
    if is_file {
        delete_access_rule(&ctx, &root.key, &relative).await?;
    }
    record_file_log(
        &ctx,
        &user,
        "delete",
        format!("删除文件：{relative}"),
        Some(200),
        None,
    )
    .await;
    Ok(responses::empty())
}

#[utoipa::path(
    put,
    path = "/api/admin/files/access",
    tag = "admin-files",
    security(("bearer_auth" = [])),
    request_body = UpdateFileAccessParams,
    responses((status = 200, body = ApiResponse<ManagedFileRecord>))
)]
#[debug_handler]
pub async fn update_access(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Json(params): Json<UpdateFileAccessParams>,
) -> ApiResult<Response> {
    let user = authorize(&ctx, &auth, "system:file:update").await?;
    let root = find_root(&ctx, &params.root_key).await?;
    let relative = normalize_required_path(&params.path)?;
    let target = resolve_existing_path(&root, &relative)?;
    if !target.is_file() {
        return Err(ApiError::bad_request("path is not a file"));
    }
    let rule = save_access_rule(&ctx, &root.key, &relative, &params, user.id).await?;
    let metadata = fs::metadata(&target).map_err(|_| ApiError::internal("failed to read file"))?;
    let name = file_name(&relative)?;
    record_file_log(
        &ctx,
        &user,
        "access",
        format!("更新文件访问设置：{relative} -> {}", rule.visibility),
        Some(200),
        None,
    )
    .await;
    Ok(responses::ok(file_record(
        &root,
        &relative,
        &name,
        &metadata,
        Some(&rule),
    )))
}

#[utoipa::path(
    get,
    path = "/api/admin/files/content",
    tag = "admin-files",
    security(("bearer_auth" = [])),
    params(FilePathParams),
    responses((status = 200, body = ApiResponse<ManagedFileContentRecord>))
)]
#[debug_handler]
pub async fn read_content(
    auth: auth::JWT,
    session: SessionExt,
    State(ctx): State<AppContext>,
    Query(params): Query<FilePathParams>,
) -> ApiResult<Response> {
    authorize(&ctx, &auth, "system:file:update").await?;
    let root = interactive_root(&ctx, &auth, &session, &params.root_key).await?;
    let relative = normalize_required_path(&params.path)?;
    let target = resolve_existing_path(&root, &relative)?;
    let metadata = fs::metadata(&target).map_err(|_| ApiError::internal("读取文件信息失败"))?;
    if !metadata.is_file() {
        return Err(ApiError::bad_request("只能编辑普通文件"));
    }
    let content = read_editable_text_file(&target, &metadata)?;

    Ok(responses::ok(ManagedFileContentRecord {
        content,
        size_bytes: i64::try_from(metadata.len()).unwrap_or(i64::MAX),
        updated_at: modified_at(&metadata),
    }))
}

#[utoipa::path(
    put,
    path = "/api/admin/files/content",
    tag = "admin-files",
    security(("bearer_auth" = [])),
    request_body = UpdateFileContentParams,
    responses((status = 200, body = ApiResponse<ManagedFileRecord>))
)]
#[debug_handler]
pub async fn update_content(
    auth: auth::JWT,
    session: SessionExt,
    State(ctx): State<AppContext>,
    Json(params): Json<UpdateFileContentParams>,
) -> ApiResult<Response> {
    let user = authorize(&ctx, &auth, "system:file:update").await?;
    let root = interactive_root(&ctx, &auth, &session, &params.root_key).await?;
    let relative = normalize_required_path(&params.path)?;
    let target = resolve_existing_path(&root, &relative)?;
    let current_metadata =
        fs::metadata(&target).map_err(|_| ApiError::internal("读取文件信息失败"))?;
    if !current_metadata.is_file() {
        return Err(ApiError::bad_request("只能编辑普通文件"));
    }

    if let Some(expected) = params.expected_updated_at.as_deref() {
        if modified_at(&current_metadata).as_deref() != Some(expected) {
            return Err(ApiError::bad_request(
                "文件已被其他操作修改，请保留本地更改并重新打开文件",
            ));
        }
    }
    // Validate the existing file before replacing it so binary files cannot be
    // accidentally converted by opening them through the text editor.
    read_editable_text_file(&target, &current_metadata)?;
    validate_editable_content(&params.content)?;
    fs::write(&target, params.content.as_bytes())
        .map_err(|_| ApiError::internal("保存文件内容失败"))?;

    let metadata = fs::metadata(&target).map_err(|_| ApiError::internal("读取文件信息失败"))?;
    let name = file_name(&relative)?;
    let rule = access_rule_for_path(&ctx, &root.key, &relative).await?;
    record_file_log(
        &ctx,
        &user,
        "edit_content",
        format!("编辑文件内容：{relative}"),
        Some(200),
        None,
    )
    .await;

    Ok(responses::ok(file_record(
        &root,
        &relative,
        &name,
        &metadata,
        rule.as_ref(),
    )))
}

#[utoipa::path(
    get,
    path = "/api/admin/files/preview",
    tag = "admin-files",
    security(("bearer_auth" = [])),
    params(FilePathParams),
    responses((status = 200, description = "Preview managed file inline"))
)]
#[debug_handler]
pub async fn preview(
    auth: auth::JWT,
    session: SessionExt,
    State(ctx): State<AppContext>,
    headers: HeaderMap,
    Query(params): Query<FilePathParams>,
) -> ApiResult<Response> {
    let user = authorize(&ctx, &auth, "system:file:download").await?;
    let response = file_response(
        &ctx,
        &auth,
        &session,
        &user,
        &headers,
        &params,
        FileDisposition::Inline,
    )
    .await?;
    Ok(response)
}

#[utoipa::path(
    get,
    path = "/api/admin/files/download",
    tag = "admin-files",
    security(("bearer_auth" = [])),
    params(FilePathParams),
    responses((status = 200, description = "Download managed file"))
)]
#[debug_handler]
pub async fn download(
    auth: auth::JWT,
    session: SessionExt,
    State(ctx): State<AppContext>,
    headers: HeaderMap,
    Query(params): Query<FilePathParams>,
) -> ApiResult<Response> {
    let user = authorize(&ctx, &auth, "system:file:download").await?;
    let response = file_response(
        &ctx,
        &auth,
        &session,
        &user,
        &headers,
        &params,
        FileDisposition::Attachment,
    )
    .await?;
    Ok(response)
}

fn file_grant(
    ctx: &AppContext,
    rule: &managed_file_access_rules::Model,
) -> ApiResult<super::share_link::Grant> {
    let token = rule
        .public_token
        .as_deref()
        .ok_or_else(|| ApiError::bad_request("文件未公开"))?;
    let hash = rule
        .password_hash
        .as_deref()
        .ok_or_else(|| ApiError::bad_request("文件未设置访问密码"))?;
    super::share_link::Grant::new(
        ctx,
        format!(
            "file:{}:{}:{token}:{hash}",
            rule.id,
            rule.updated_at.timestamp_micros()
        ),
    )
}

#[utoipa::path(post,path="/api/admin/files/invitation",tag="admin-files",security(("bearer_auth"=[])),
    request_body=FilePathParams,
    responses((status=200,description="为已公开且有访问密码的文件生成直达凭证，更新访问规则后旧凭证失效。")))]
#[debug_handler]
pub async fn invitation(
    auth: auth::JWT,
    session: SessionExt,
    State(ctx): State<AppContext>,
    Json(params): Json<FilePathParams>,
) -> ApiResult<Response> {
    authorize(&ctx, &auth, "system:file:update").await?;
    super::require_reauth(&ctx, &session).await?;
    let root = find_root(&ctx, &params.root_key).await?;
    let relative = normalize_required_path(&params.path)?;
    resolve_existing_path(&root, &relative)?;
    let rule = access_rule_for_path(&ctx, &root.key, &relative)
        .await?
        .filter(|rule| rule.visibility == VISIBILITY_PUBLIC)
        .ok_or_else(|| ApiError::bad_request("文件未公开"))?;
    Ok(file_grant(&ctx, &rule)?.issue())
}

#[debug_handler]
pub async fn public_file(
    State(ctx): State<AppContext>,
    headers: HeaderMap,
    Path(token): Path<String>,
) -> ApiResult<Response> {
    let (root, rule) = public_access_rule(&ctx, &token).await?;
    if rule.password_hash.is_some() {
        return Ok(password_form_response(&token, None));
    }
    raw_file_response(&root, &rule.path, &headers, FileDisposition::Inline, false).await
}

#[debug_handler]
pub async fn public_file_with_password(
    State(ctx): State<AppContext>,
    headers: HeaderMap,
    Path(token): Path<String>,
    Form(params): Form<PublicFilePasswordParams>,
) -> ApiResult<Response> {
    let (root, rule) = public_access_rule(&ctx, &token).await?;
    let Some(password_hash) = rule.password_hash.as_deref() else {
        return raw_file_response(&root, &rule.path, &headers, FileDisposition::Inline, false)
            .await;
    };
    let valid = if let Some(access) = params.access {
        file_grant(&ctx, &rule)?.accepts(&access)
    } else {
        hash::verify_password(&params.password, password_hash)
    };
    if !valid {
        return Ok(password_form_response(&token, Some("访问密码不正确")));
    }
    raw_file_response(&root, &rule.path, &headers, FileDisposition::Inline, true).await
}

async fn file_response(
    ctx: &AppContext,
    auth: &auth::JWT,
    session: &SessionExt,
    user: &crate::models::users::Model,
    request_headers: &HeaderMap,
    params: &FilePathParams,
    disposition: FileDisposition,
) -> ApiResult<Response> {
    let root = interactive_root(ctx, auth, session, &params.root_key).await?;
    let relative = normalize_required_path(&params.path)?;
    let response = raw_file_response(&root, &relative, request_headers, disposition, true).await?;
    record_file_log(
        ctx,
        user,
        disposition.log_action(),
        format!("{}文件：{relative}", disposition.log_name()),
        Some(200),
        None,
    )
    .await;
    Ok(response)
}

pub(super) async fn raw_file_response(
    root: &FileRootRecord,
    relative: &str,
    request_headers: &HeaderMap,
    disposition: FileDisposition,
    private_cache: bool,
) -> ApiResult<Response> {
    let target = resolve_existing_path(root, relative)?;
    if !target.is_file() {
        return Err(ApiError::bad_request("path is not a file"));
    }
    let metadata =
        fs::metadata(&target).map_err(|_| ApiError::bad_request("file content not found"))?;
    let total_size = usize::try_from(metadata.len())
        .map_err(|_| ApiError::bad_request("file is too large to stream"))?;
    let requested_range = file_stream::requested_range(request_headers, total_size)?;
    let content = storage::stream_local_path(target, requested_range.clone()).await?;
    let name = file_name(relative)?;
    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        mime_type(relative)
            .unwrap_or("application/octet-stream")
            .parse()
            .unwrap_or_else(|_| HeaderValue::from_static("application/octet-stream")),
    );
    headers.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&content_disposition(disposition, &name))
            .map_err(|_| ApiError::internal("failed to build file response"))?,
    );
    headers.insert(
        HeaderName::from_static("x-content-type-options"),
        HeaderValue::from_static("nosniff"),
    );
    if matches!(disposition, FileDisposition::Inline) || private_cache {
        headers.insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("private, no-store"),
        );
    } else {
        headers.insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("public, max-age=300"),
        );
    }
    file_stream::streaming_response(content, headers, requested_range.is_some())
}

pub(super) fn read_editable_text_file(
    target: &FsPath,
    metadata: &fs::Metadata,
) -> ApiResult<String> {
    if metadata.len() > MAX_EDITABLE_FILE_BYTES {
        return Err(ApiError::bad_request("文件超过 1 MiB，暂不支持在线编辑"));
    }
    let bytes = fs::read(target).map_err(|_| ApiError::bad_request("读取文件内容失败"))?;
    if bytes.contains(&0) {
        return Err(ApiError::bad_request("文件包含二进制数据，无法在线编辑"));
    }
    String::from_utf8(bytes).map_err(|_| ApiError::bad_request("文件不是 UTF-8 文本，无法在线编辑"))
}

pub(super) fn validate_editable_content(content: &str) -> ApiResult<()> {
    if u64::try_from(content.len()).unwrap_or(u64::MAX) > MAX_EDITABLE_FILE_BYTES {
        return Err(ApiError::bad_request("文件超过 1 MiB，暂不支持在线编辑"));
    }
    if content.contains('\0') {
        return Err(ApiError::bad_request("文件包含二进制数据，无法在线编辑"));
    }
    Ok(())
}

#[derive(Clone, Copy)]
pub(crate) enum FileDisposition {
    Attachment,
    Inline,
}

impl FileDisposition {
    const fn as_header_value(self) -> &'static str {
        match self {
            Self::Attachment => "attachment",
            Self::Inline => "inline",
        }
    }

    const fn log_action(self) -> &'static str {
        match self {
            Self::Attachment => "download",
            Self::Inline => "preview",
        }
    }

    const fn log_name(self) -> &'static str {
        match self {
            Self::Attachment => "下载",
            Self::Inline => "预览",
        }
    }
}

pub(super) async fn file_roots(ctx: &AppContext) -> ApiResult<Vec<FileRootRecord>> {
    let value = system_settings::string_value(&ctx.db, ROOTS_SETTING_KEY, "[]").await?;
    let roots = serde_json::from_str::<Vec<FileRootRecord>>(&value)
        .map_err(|_| ApiError::bad_request("invalid file manager roots setting"))?;
    roots
        .into_iter()
        .filter(|root| root.enabled)
        .map(normalize_root)
        .collect::<ApiResult<Vec<_>>>()
}

async fn interactive_root(
    ctx: &AppContext,
    auth: &auth::JWT,
    session: &SessionExt,
    key: &str,
) -> ApiResult<FileRootRecord> {
    if key.starts_with("claurst.") {
        return super::claurst::file_root(ctx, auth, session, key).await;
    }
    find_root(ctx, key).await
}

pub(super) async fn find_root(ctx: &AppContext, key: &str) -> ApiResult<FileRootRecord> {
    file_roots(ctx)
        .await?
        .into_iter()
        .find(|root| root.key == key)
        .ok_or_else(|| ApiError::bad_request("file root not found"))
}

pub(super) fn validate_roots(value: &str) -> ApiResult<()> {
    let roots: Vec<FileRootRecord> =
        serde_json::from_str(value).map_err(|_| ApiError::bad_request("文件根目录配置格式错误"))?;
    let mut keys = std::collections::HashSet::new();
    let mut urls = std::collections::HashSet::new();
    for item in roots {
        let root = normalize_root(item)?;
        if root.key.contains('|')
            || root.url_path.contains(['?', '#', '\\'])
            || root.url_path.split('/').any(|s| matches!(s, "." | ".."))
            || root.local_root.contains('\0')
        {
            return Err(ApiError::bad_request("目录标识或 URL 路径格式错误"));
        }
        if !keys.insert(root.key) || !urls.insert(root.url_path) {
            return Err(ApiError::bad_request("目录标识和 URL 路径不可重复"));
        }
    }
    Ok(())
}

fn normalize_root(mut root: FileRootRecord) -> ApiResult<FileRootRecord> {
    root.key = root.key.trim().to_string();
    root.name = root.name.trim().to_string();
    root.url_path = root.url_path.trim().trim_end_matches('/').to_string();
    root.local_root = root.local_root.trim().to_string();
    if root.key.is_empty()
        || root.name.is_empty()
        || root.url_path.is_empty()
        || root.local_root.is_empty()
    {
        return Err(ApiError::bad_request("invalid file root configuration"));
    }
    if !root.url_path.starts_with('/') {
        return Err(ApiError::bad_request(
            "file root url_path must start with /",
        ));
    }
    Ok(root)
}

fn ensure_root_path(root: &FileRootRecord) -> ApiResult<PathBuf> {
    fs::create_dir_all(&root.local_root)
        .map_err(|_| ApiError::internal("failed to prepare file root"))?;
    fs::canonicalize(&root.local_root).map_err(|_| ApiError::bad_request("file root not found"))
}

pub(super) fn resolve_existing_path(root: &FileRootRecord, relative: &str) -> ApiResult<PathBuf> {
    let root_path = ensure_root_path(root)?;
    let target = if relative.is_empty() {
        root_path.clone()
    } else {
        root_path.join(relative)
    };
    let target =
        fs::canonicalize(target).map_err(|_| ApiError::bad_request("file path not found"))?;
    ensure_under_root(&root_path, &target)?;
    Ok(target)
}

fn resolve_new_path(root: &FileRootRecord, relative: &str) -> ApiResult<PathBuf> {
    let root_path = ensure_root_path(root)?;
    let target = root_path.join(relative);
    let parent = target
        .parent()
        .ok_or_else(|| ApiError::bad_request("invalid file path"))?;
    let parent =
        fs::canonicalize(parent).map_err(|_| ApiError::bad_request("parent path not found"))?;
    ensure_under_root(&root_path, &parent)?;
    Ok(target)
}

fn ensure_under_root(root: &FsPath, target: &FsPath) -> ApiResult<()> {
    if target.starts_with(root) {
        Ok(())
    } else {
        Err(ApiError::forbidden("file path is outside configured root"))
    }
}

fn normalize_required_path(path: &str) -> ApiResult<String> {
    let path = normalize_relative_path(Some(path))?;
    if path.is_empty() {
        return Err(ApiError::bad_request("file path is required"));
    }
    Ok(path)
}

fn normalize_relative_path(path: Option<&str>) -> ApiResult<String> {
    let Some(path) = path.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(String::new());
    };
    let path = path.trim_start_matches('/').trim_end_matches('/');
    if path.is_empty() {
        return Ok(String::new());
    }
    if path
        .split('/')
        .any(|segment| segment.is_empty() || segment == "." || segment == "..")
    {
        return Err(ApiError::bad_request("invalid file path"));
    }
    if FsPath::new(path).components().any(|component| {
        matches!(
            component,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        )
    }) {
        return Err(ApiError::bad_request("invalid file path"));
    }
    Ok(path.to_string())
}

fn modified_at(metadata: &fs::Metadata) -> Option<String> {
    metadata
        .modified()
        .ok()
        .map(chrono::DateTime::<chrono::Utc>::from)
        .map(|time| time.to_rfc3339())
}

fn file_record(
    root: &FileRootRecord,
    relative: &str,
    name: &str,
    metadata: &fs::Metadata,
    rule: Option<&managed_file_access_rules::Model>,
) -> ManagedFileRecord {
    let is_public = rule.is_some_and(|rule| rule.enabled && rule.visibility == VISIBILITY_PUBLIC);
    let public_link = rule
        .and_then(|rule| rule.public_token.as_deref())
        .filter(|_| is_public)
        .map(|token| {
            if rule.is_some_and(|row| row.password_hash.is_some()) {
                public_token_url(token)
            } else {
                super::public_spaces::link_path("files", &root.key, relative)
            }
        });
    ManagedFileRecord {
        name: name.to_string(),
        path: relative.to_string(),
        url: if root.key.starts_with("claurst.") {
            String::new()
        } else {
            public_url(root, relative)
        },
        public_url: public_link,
        visibility: if is_public {
            VISIBILITY_PUBLIC.to_string()
        } else {
            VISIBILITY_PRIVATE.to_string()
        },
        requires_password: rule
            .and_then(|rule| rule.password_hash.as_ref())
            .is_some_and(|_| is_public),
        is_dir: metadata.is_dir(),
        extension: if metadata.is_file() {
            file_extension(relative)
        } else {
            None
        },
        mime_type: if metadata.is_file() {
            mime_type(relative).map(str::to_string)
        } else {
            None
        },
        size_bytes: if metadata.is_file() {
            i64::try_from(metadata.len()).unwrap_or(i64::MAX)
        } else {
            0
        },
        updated_at: modified_at(metadata),
    }
}

fn public_url(root: &FileRootRecord, relative: &str) -> String {
    if relative.is_empty() {
        return root.url_path.clone();
    }
    format!(
        "{}/{}",
        root.url_path.trim_end_matches('/'),
        relative
            .split('/')
            .map(percent_encode_segment)
            .collect::<Vec<_>>()
            .join("/")
    )
}

fn public_token_url(token: &str) -> String {
    format!("/public/files/{}", percent_encode_segment(token))
}

async fn access_rules_for_paths(
    ctx: &AppContext,
    root_key: &str,
    paths: Vec<&str>,
) -> ApiResult<Vec<managed_file_access_rules::Model>> {
    if paths.is_empty() {
        return Ok(Vec::new());
    }
    Ok(managed_file_access_rules::Entity::find()
        .filter(managed_file_access_rules::Column::RootKey.eq(root_key))
        .filter(managed_file_access_rules::Column::Path.is_in(paths))
        .filter(managed_file_access_rules::Column::Enabled.eq(true))
        .all(&ctx.db)
        .await?)
}

async fn access_rule_for_path(
    ctx: &AppContext,
    root_key: &str,
    path: &str,
) -> ApiResult<Option<managed_file_access_rules::Model>> {
    Ok(managed_file_access_rules::Entity::find()
        .filter(managed_file_access_rules::Column::RootKey.eq(root_key))
        .filter(managed_file_access_rules::Column::Path.eq(path))
        .filter(managed_file_access_rules::Column::Enabled.eq(true))
        .one(&ctx.db)
        .await?)
}

async fn save_access_rule(
    ctx: &AppContext,
    root_key: &str,
    path: &str,
    params: &UpdateFileAccessParams,
    user_id: i32,
) -> ApiResult<managed_file_access_rules::Model> {
    let visibility = params.visibility.trim();
    if visibility != VISIBILITY_PRIVATE && visibility != VISIBILITY_PUBLIC {
        return Err(ApiError::bad_request("invalid file visibility"));
    }
    let existing = access_rule_for_path(ctx, root_key, path).await?;
    let password_hash = match params
        .password
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(password) => Some(
            hash::hash_password(password)
                .map_err(|_| ApiError::internal("failed to hash access password"))?,
        ),
        None if params.clear_password.unwrap_or(false) || visibility == VISIBILITY_PRIVATE => None,
        None => existing
            .as_ref()
            .and_then(|rule| rule.password_hash.clone()),
    };
    let public_token = if visibility == VISIBILITY_PUBLIC {
        existing
            .as_ref()
            .and_then(|rule| rule.public_token.clone())
            .or_else(|| Some(Uuid::new_v4().to_string()))
    } else {
        None
    };

    if let Some(rule) = existing {
        let mut active = rule.into_active_model();
        active.visibility = Set(visibility.to_string());
        active.public_token = Set(public_token);
        active.password_hash = Set(password_hash);
        active.enabled = Set(true);
        active.updated_by = Set(Some(user_id));
        return Ok(active.update(&ctx.db).await?);
    }

    Ok(managed_file_access_rules::ActiveModel {
        root_key: Set(root_key.to_string()),
        path: Set(path.to_string()),
        visibility: Set(visibility.to_string()),
        public_token: Set(public_token),
        password_hash: Set(password_hash),
        enabled: Set(true),
        created_by: Set(Some(user_id)),
        updated_by: Set(Some(user_id)),
        ..Default::default()
    }
    .insert(&ctx.db)
    .await?)
}

async fn update_access_rule_path(
    ctx: &AppContext,
    root_key: &str,
    old_path: &str,
    new_path: &str,
    user_id: i32,
) -> ApiResult<()> {
    if let Some(rule) = access_rule_for_path(ctx, root_key, old_path).await? {
        let mut active = rule.into_active_model();
        active.path = Set(new_path.to_string());
        active.updated_by = Set(Some(user_id));
        active.update(&ctx.db).await?;
    }
    Ok(())
}

async fn delete_access_rule(ctx: &AppContext, root_key: &str, path: &str) -> ApiResult<()> {
    if let Some(rule) = access_rule_for_path(ctx, root_key, path).await? {
        rule.delete(&ctx.db).await?;
    }
    Ok(())
}

async fn public_access_rule(
    ctx: &AppContext,
    token: &str,
) -> ApiResult<(FileRootRecord, managed_file_access_rules::Model)> {
    let rule = managed_file_access_rules::Entity::find()
        .filter(managed_file_access_rules::Column::PublicToken.eq(token))
        .filter(managed_file_access_rules::Column::Visibility.eq(VISIBILITY_PUBLIC))
        .filter(managed_file_access_rules::Column::Enabled.eq(true))
        .one(&ctx.db)
        .await?
        .ok_or_else(|| ApiError::bad_request("public file not found"))?;
    let root = find_root(ctx, &rule.root_key).await?;
    resolve_existing_path(&root, &rule.path)?;
    Ok((root, rule))
}

fn password_form_response(token: &str, error: Option<&str>) -> Response {
    let error_html = error
        .map(|value| format!("<p style=\"color:#dc2626\">{}</p>", escape_html(value)))
        .unwrap_or_default();
    let body = format!(
        r#"<!doctype html>
<html lang="zh-CN">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>文件访问密码</title>
<style>body{{font-family:-apple-system,BlinkMacSystemFont,"Segoe UI",sans-serif;background:#f3f6fb;margin:0;display:grid;place-items:center;min-height:100vh}}main{{width:min(420px,calc(100vw - 32px));background:#fff;border-radius:14px;box-shadow:0 20px 60px rgba(15,23,42,.14);padding:28px}}input,button{{box-sizing:border-box;width:100%;height:42px;border-radius:8px;font-size:16px}}input{{border:1px solid #cbd5e1;padding:0 12px}}button{{margin-top:14px;border:0;background:#2563eb;color:#fff;font-weight:700}}</style>
</head>
<body><main><h1>请输入访问密码</h1>{error_html}<form method="post" action="/public/files/{token}"><input name="password" type="password" autofocus autocomplete="current-password"><button type="submit">访问文件</button></form></main>
<script>
const grant = new URLSearchParams(location.hash.slice(1)).get("access");
if (grant) {{
  history.replaceState(null, "", location.pathname);
  const form = document.querySelector("form");
  const field = document.createElement("input");
  field.type = "hidden";
  field.name = "access";
  field.value = grant;
  form.append(field);
  form.submit();
}}
</script></body>
</html>"#,
        token = percent_encode_segment(token),
    );
    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/html; charset=utf-8"),
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    (headers, body).into_response()
}

fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

pub(crate) fn content_disposition(disposition: FileDisposition, file_name: &str) -> String {
    let fallback = ascii_filename_fallback(file_name);
    format!(
        "{}; filename=\"{}\"; filename*=UTF-8''{}",
        disposition.as_header_value(),
        fallback,
        percent_encode_segment(file_name)
    )
}

fn ascii_filename_fallback(file_name: &str) -> String {
    let fallback = file_name
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_') {
                ch
            } else {
                '_'
            }
        })
        .collect::<String>();
    if fallback.is_empty() || fallback == "." || fallback == ".." {
        "file.bin".to_string()
    } else {
        fallback
    }
}

pub(super) fn percent_encode_segment(segment: &str) -> String {
    let mut encoded = String::new();
    for byte in segment.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            encoded.push(char::from(byte));
        } else {
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    encoded
}

pub(crate) async fn read_file_field(mut field: Field<'_>, max_bytes: i64) -> ApiResult<Vec<u8>> {
    let limit_message = system_settings::upload_limit_error_message(max_bytes);
    let max_bytes = usize::try_from(max_bytes.max(1)).unwrap_or(usize::MAX);
    let mut bytes = Vec::new();
    while let Some(chunk) = field
        .chunk()
        .await
        .map_err(|_| ApiError::bad_request("failed to read uploaded file"))?
    {
        if bytes.len().saturating_add(chunk.len()) > max_bytes {
            return Err(ApiError::bad_request(limit_message));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

async fn record_file_log(
    ctx: &AppContext,
    user: &crate::models::users::Model,
    action: &'static str,
    message: impl Into<String>,
    status: Option<i32>,
    error_message: Option<String>,
) {
    let message = message.into();
    admin_logs::record(
        &ctx.db,
        admin_logs::LogInput {
            log_type: "operation",
            level: if error_message.is_some() {
                "error"
            } else {
                "info"
            },
            module: "files",
            action,
            message: &message,
            user_id: Some(user.id),
            operator: Some(user.email.clone()),
            method: None,
            path: Some("/api/admin/files"),
            status,
            error_message,
        },
    )
    .await;
}

fn join_relative_path(prefix: &str, name: &str) -> String {
    if prefix.is_empty() {
        name.to_string()
    } else {
        format!("{}/{name}", prefix.trim_end_matches('/'))
    }
}

fn parent_relative_path(path: &str) -> Option<String> {
    path.rsplit_once('/').map(|(parent, _)| parent.to_string())
}

fn file_name(path: &str) -> ApiResult<String> {
    path.rsplit('/')
        .next()
        .map(str::to_string)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| ApiError::bad_request("invalid file path"))
}

fn file_extension(file_name: &str) -> Option<String> {
    file_name
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase())
        .filter(|extension| !extension.is_empty())
}

pub(crate) fn mime_type(file_name: &str) -> Option<&'static str> {
    match file_extension(file_name).as_deref() {
        Some("txt" | "log") => Some("text/plain; charset=utf-8"),
        Some("md" | "markdown") => Some("text/markdown; charset=utf-8"),
        Some("json") => Some("application/json; charset=utf-8"),
        Some("csv") => Some("text/csv; charset=utf-8"),
        Some("yaml" | "yml") => Some("application/yaml; charset=utf-8"),
        Some("html" | "htm") => Some("text/html; charset=utf-8"),
        Some("css") => Some("text/css; charset=utf-8"),
        Some("js" | "mjs") => Some("text/javascript; charset=utf-8"),
        Some("jpg" | "jpeg") => Some("image/jpeg"),
        Some("png") => Some("image/png"),
        Some("gif") => Some("image/gif"),
        Some("webp") => Some("image/webp"),
        Some("svg") => Some("image/svg+xml"),
        Some("bmp") => Some("image/bmp"),
        Some("pdf") => Some("application/pdf"),
        Some("mp4" | "m4v") => Some("video/mp4"),
        Some("webm") => Some("video/webm"),
        Some("ogv") => Some("video/ogg"),
        Some("mov") => Some("video/quicktime"),
        Some("mp3") => Some("audio/mpeg"),
        Some("wav") => Some("audio/wav"),
        Some("ogg") => Some("audio/ogg"),
        Some("m4a") => Some("audio/mp4"),
        Some("aac") => Some("audio/aac"),
        Some("flac") => Some("audio/flac"),
        _ => None,
    }
}

pub(crate) fn sanitize_filename(file_name: &str) -> String {
    let sanitized = file_name
        .trim()
        .chars()
        .map(|ch| {
            if ch.is_control() || matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
            {
                '_'
            } else {
                ch
            }
        })
        .collect::<String>();
    if sanitized.is_empty() || sanitized == "." || sanitized == ".." {
        "file.bin".to_string()
    } else {
        sanitized
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editable_text_validation_accepts_utf8_and_rejects_binary() {
        let directory =
            std::env::temp_dir().join(format!("gpt-images-file-edit-{}", Uuid::new_v4()));
        fs::create_dir_all(&directory).unwrap();
        let text_path = directory.join("notes.txt");
        fs::write(&text_path, b"editable text\n").unwrap();
        let text_metadata = fs::metadata(&text_path).unwrap();
        assert_eq!(
            read_editable_text_file(&text_path, &text_metadata).unwrap(),
            "editable text\n"
        );

        let binary_path = directory.join("image.bin");
        fs::write(&binary_path, [0_u8, 159, 146, 150]).unwrap();
        let binary_metadata = fs::metadata(&binary_path).unwrap();
        assert!(read_editable_text_file(&binary_path, &binary_metadata).is_err());

        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn editable_content_validation_enforces_size_and_binary_limits() {
        assert!(validate_editable_content("plain text").is_ok());
        assert!(validate_editable_content("binary\0text").is_err());
        let oversized = "a".repeat(
            usize::try_from(MAX_EDITABLE_FILE_BYTES)
                .unwrap()
                .saturating_add(1),
        );
        assert!(validate_editable_content(&oversized).is_err());
    }
}

#[cfg(test)]
mod root_form_tests {
    use super::validate_roots;
    use serde_json::json;
    #[test]
    fn roots_accept_existing_records_and_reject_ambiguous_mappings() {
        let row = json!({"name":"公共资源","key":"assets","url_path":"/assets","local_root":"storage/files","enabled":true});
        assert!(validate_roots(&json!([row]).to_string()).is_ok());
        assert!(validate_roots("[]").is_ok());
        for (key, url) in [
            ("assets", "/other"),
            ("new", "/assets/"),
            ("new", "/../files"),
            ("new", "relative"),
            ("new", "/"),
        ] {
            let second = json!({"name":"私有","key":key,"url_path":url,"local_root":"other","enabled":false});
            assert!(validate_roots(&json!([row, second]).to_string()).is_err());
        }
    }
}
