#![allow(clippy::missing_errors_doc)]

use std::{
    fs, io,
    io::Write,
    ops::Range,
    path::{Component, Path, PathBuf},
};

use axum::body::Bytes;
use futures_util::{
    stream::{self, BoxStream},
    StreamExt, TryStreamExt,
};
use object_store::{
    aws::{AmazonS3, AmazonS3Builder, S3ConditionalPut},
    path::Path as ObjectPath,
    GetOptions, GetRange, MultipartUpload, ObjectStore, PutMode, PutPayload,
};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};

use crate::{
    errors::{ApiError, ApiResult},
    models::_entities::{storage_buckets, storage_profiles},
};

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct StorageObjectRecord {
    pub key: String,
    pub name: String,
    pub prefix: String,
    pub url: String,
    pub size_bytes: i64,
    pub updated_at: Option<String>,
    pub etag: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct StoragePrefixRecord {
    pub prefix: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct StorageBrowserRecord {
    pub prefixes: Vec<StoragePrefixRecord>,
    pub objects: Vec<StorageObjectRecord>,
}

#[derive(Debug, Clone)]
pub struct StoredObject {
    pub object_key: String,
    pub bucket: String,
    pub prefix: Option<String>,
    pub etag: Option<String>,
    pub url: String,
}

#[derive(Debug, Clone)]
pub struct ObjectMetadata {
    pub size_bytes: i64,
    pub updated_at: Option<String>,
    pub etag: Option<String>,
    pub url: String,
}

pub struct ObjectByteStream {
    pub total_size: usize,
    pub range: Range<usize>,
    pub stream: BoxStream<'static, Result<Bytes, io::Error>>,
}

pub async fn put_object(
    profile: &storage_profiles::Model,
    bucket: &storage_buckets::Model,
    prefix: Option<&str>,
    filename: &str,
    bytes: Vec<u8>,
) -> ApiResult<StoredObject> {
    let normalized_prefix = normalize_prefix(prefix)?;
    let object_key = join_key(normalized_prefix.as_deref(), filename);
    match profile.provider.as_str() {
        "local" => put_local(bucket, &object_key, &bytes)?,
        "s3_compatible" => put_s3(profile, bucket, &object_key, bytes).await?,
        _ => return Err(ApiError::bad_request("unsupported storage provider")),
    }

    Ok(StoredObject {
        object_key: object_key.clone(),
        bucket: bucket.bucket.clone(),
        prefix: normalized_prefix,
        etag: None,
        url: public_url(profile, bucket, &object_key),
    })
}

pub async fn get_object(
    profile: &storage_profiles::Model,
    bucket: &storage_buckets::Model,
    object_key: &str,
) -> ApiResult<Vec<u8>> {
    let object_key = normalize_object_key(object_key)?;
    match profile.provider.as_str() {
        "local" => get_local(bucket, &object_key),
        "s3_compatible" => get_s3(profile, bucket, &object_key).await,
        _ => Err(ApiError::bad_request("unsupported storage provider")),
    }
}

pub async fn stream_object(
    profile: &storage_profiles::Model,
    bucket: &storage_buckets::Model,
    object_key: &str,
    range: Option<Range<usize>>,
) -> ApiResult<ObjectByteStream> {
    let object_key = normalize_object_key(object_key)?;
    match profile.provider.as_str() {
        "local" => stream_local_path(local_path(bucket, &object_key)?, range).await,
        "s3_compatible" => stream_s3(profile, bucket, &object_key, range).await,
        _ => Err(ApiError::bad_request("unsupported storage provider")),
    }
}

pub async fn stream_local_path(
    path: PathBuf,
    range: Option<Range<usize>>,
) -> ApiResult<ObjectByteStream> {
    let metadata = tokio::fs::metadata(&path)
        .await
        .map_err(|_| ApiError::bad_request("file content not found"))?;
    let total_size = usize::try_from(metadata.len())
        .map_err(|_| ApiError::bad_request("file is too large to stream"))?;
    let range = range.unwrap_or(0..total_size);
    if range.start > range.end || range.end > total_size {
        return Err(ApiError::bad_request("invalid file byte range"));
    }

    let mut file = tokio::fs::File::open(&path)
        .await
        .map_err(|_| ApiError::bad_request("file content not found"))?;
    file.seek(std::io::SeekFrom::Start(
        u64::try_from(range.start).unwrap_or(u64::MAX),
    ))
    .await
    .map_err(|_| ApiError::internal("failed to seek file content"))?;

    let remaining = range.end.saturating_sub(range.start);
    let stream = stream::try_unfold((file, remaining), |(mut file, remaining)| async move {
        if remaining == 0 {
            return Ok(None);
        }
        let mut buffer = vec![0_u8; remaining.min(64 * 1024)];
        let read = file.read(&mut buffer).await?;
        if read == 0 {
            return Ok(None);
        }
        buffer.truncate(read);
        Ok(Some((Bytes::from(buffer), (file, remaining - read))))
    })
    .boxed();

    Ok(ObjectByteStream {
        total_size,
        range,
        stream,
    })
}

pub async fn put_object_from_parts(
    profile: &storage_profiles::Model,
    bucket: &storage_buckets::Model,
    object_key: &str,
    parts: Vec<Vec<u8>>,
) -> ApiResult<StoredObject> {
    let object_key = normalize_object_key(object_key)?;
    match profile.provider.as_str() {
        "local" => put_local_parts(bucket, &object_key, &parts)?,
        "s3_compatible" => put_s3_parts(profile, bucket, &object_key, parts).await?,
        _ => return Err(ApiError::bad_request("unsupported storage provider")),
    }

    Ok(StoredObject {
        object_key: object_key.clone(),
        bucket: bucket.bucket.clone(),
        prefix: object_key
            .rsplit_once('/')
            .map(|(prefix, _)| format!("{prefix}/")),
        etag: None,
        url: public_url(profile, bucket, &object_key),
    })
}

pub async fn put_object_from_files(
    profile: &storage_profiles::Model,
    bucket: &storage_buckets::Model,
    object_key: &str,
    part_paths: &[PathBuf],
) -> ApiResult<StoredObject> {
    let object_key = normalize_object_key(object_key)?;
    match profile.provider.as_str() {
        "local" => put_local_files(bucket, &object_key, part_paths)?,
        "s3_compatible" => put_s3_files(profile, bucket, &object_key, part_paths).await?,
        _ => return Err(ApiError::bad_request("unsupported storage provider")),
    }

    Ok(StoredObject {
        object_key: object_key.clone(),
        bucket: bucket.bucket.clone(),
        prefix: object_key
            .rsplit_once('/')
            .map(|(prefix, _)| format!("{prefix}/")),
        etag: None,
        url: public_url(profile, bucket, &object_key),
    })
}

pub async fn object_metadata(
    profile: &storage_profiles::Model,
    bucket: &storage_buckets::Model,
    object_key: &str,
) -> ApiResult<ObjectMetadata> {
    let object_key = normalize_object_key(object_key)?;
    match profile.provider.as_str() {
        "local" => metadata_local(profile, bucket, &object_key),
        "s3_compatible" => metadata_s3(profile, bucket, &object_key).await,
        _ => Err(ApiError::bad_request("unsupported storage provider")),
    }
}

pub async fn rename_object(
    profile: &storage_profiles::Model,
    bucket: &storage_buckets::Model,
    source_key: &str,
    target_key: &str,
) -> ApiResult<StoredObject> {
    let source_key = normalize_object_key(source_key)?;
    let target_key = normalize_object_key(target_key)?;
    if source_key == target_key {
        return Ok(StoredObject {
            object_key: target_key.clone(),
            bucket: bucket.bucket.clone(),
            prefix: target_key
                .rsplit_once('/')
                .map(|(prefix, _)| format!("{prefix}/")),
            etag: object_metadata(profile, bucket, &target_key)
                .await
                .ok()
                .and_then(|metadata| metadata.etag),
            url: public_url(profile, bucket, &target_key),
        });
    }
    match profile.provider.as_str() {
        "local" => rename_local(bucket, &source_key, &target_key)?,
        "s3_compatible" => rename_s3(profile, bucket, &source_key, &target_key).await?,
        _ => return Err(ApiError::bad_request("unsupported storage provider")),
    }
    let metadata = object_metadata(profile, bucket, &target_key).await.ok();
    Ok(StoredObject {
        object_key: target_key.clone(),
        bucket: bucket.bucket.clone(),
        prefix: target_key
            .rsplit_once('/')
            .map(|(prefix, _)| format!("{prefix}/")),
        etag: metadata.and_then(|metadata| metadata.etag),
        url: public_url(profile, bucket, &target_key),
    })
}

pub async fn delete_object(
    profile: &storage_profiles::Model,
    bucket: &storage_buckets::Model,
    object_key: &str,
) -> ApiResult<()> {
    let object_key = normalize_object_key(object_key)?;
    match profile.provider.as_str() {
        "local" => delete_local(bucket, &object_key),
        "s3_compatible" => delete_s3(profile, bucket, &object_key).await,
        _ => Err(ApiError::bad_request("unsupported storage provider")),
    }
}

pub async fn create_folder(
    profile: &storage_profiles::Model,
    bucket: &storage_buckets::Model,
    prefix: &str,
) -> ApiResult<StoragePrefixRecord> {
    let prefix = normalize_prefix(Some(prefix))?
        .ok_or_else(|| ApiError::bad_request("folder prefix is required"))?;
    match profile.provider.as_str() {
        "local" => create_local_folder(bucket, &prefix)?,
        "s3_compatible" => create_s3_folder(profile, bucket, &prefix).await?,
        _ => return Err(ApiError::bad_request("unsupported storage provider")),
    }
    Ok(StoragePrefixRecord {
        name: prefix
            .trim_end_matches('/')
            .rsplit('/')
            .next()
            .unwrap_or(prefix.as_str())
            .to_string(),
        prefix,
    })
}

pub async fn list_objects(
    profile: &storage_profiles::Model,
    bucket: &storage_buckets::Model,
    prefix: Option<&str>,
) -> ApiResult<StorageBrowserRecord> {
    let normalized_prefix = normalize_prefix(prefix)?;
    match profile.provider.as_str() {
        "local" => list_local(profile, bucket, normalized_prefix.as_deref()),
        "s3_compatible" => list_s3(profile, bucket, normalized_prefix.as_deref()).await,
        _ => Err(ApiError::bad_request("unsupported storage provider")),
    }
}

pub fn ensure_provider_supported(provider: &str) -> ApiResult<()> {
    match provider {
        "local" | "s3_compatible" => Ok(()),
        _ => Err(ApiError::bad_request("unsupported storage provider")),
    }
}

pub fn normalize_prefix(prefix: Option<&str>) -> ApiResult<Option<String>> {
    let Some(prefix) = prefix.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    let normalized = normalize_object_key(prefix)?;
    Ok(Some(format!("{}/", normalized.trim_end_matches('/'))))
}

pub fn normalize_object_key(key: &str) -> ApiResult<String> {
    let key = key.trim().trim_start_matches('/');
    if key.is_empty() {
        return Err(ApiError::bad_request("object key is required"));
    }
    if key
        .split('/')
        .any(|segment| segment == ".." || segment == ".")
    {
        return Err(ApiError::bad_request("invalid object key"));
    }
    Ok(key.to_string())
}

pub fn object_local_path(
    profile: &storage_profiles::Model,
    bucket: &storage_buckets::Model,
    object_key: &str,
) -> ApiResult<Option<PathBuf>> {
    match profile.provider.as_str() {
        "local" => {
            let object_key = normalize_object_key(object_key)?;
            let path = local_path(bucket, &object_key)?;
            if path.is_absolute() {
                Ok(Some(path))
            } else {
                let current_dir = std::env::current_dir()
                    .map_err(|_| ApiError::internal("failed to resolve local storage path"))?;
                Ok(Some(current_dir.join(path)))
            }
        }
        "s3_compatible" => Ok(None),
        _ => Err(ApiError::bad_request("unsupported storage provider")),
    }
}

fn put_local(bucket: &storage_buckets::Model, object_key: &str, bytes: &[u8]) -> ApiResult<()> {
    let path = local_path(bucket, object_key)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|_| ApiError::internal("failed to prepare upload storage"))?;
    }
    fs::write(path, bytes).map_err(|_| ApiError::internal("failed to save uploaded file"))
}

pub(crate) fn put_new_local_object(
    bucket: &storage_buckets::Model,
    prefix: Option<&str>,
    filename: &str,
    bytes: &[u8],
) -> ApiResult<StoredObject> {
    let prefix = normalize_prefix(prefix)?;
    let key = join_key(prefix.as_deref(), filename);
    let root = local_root(bucket)?;
    let path = local_path(bucket, &key)?;
    let parent = path
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    // Check the nearest existing directory before creating more directories.
    if root.exists() {
        ensure_within_local_root(
            bucket,
            parent
                .ancestors()
                .find(|path| path.exists())
                .unwrap_or(parent),
        )?;
    }
    fs::create_dir_all(parent)
        .map_err(|_| ApiError::internal("failed to prepare upload storage"))?;
    ensure_within_local_root(bucket, parent)?;
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|err| {
            if err.kind() == io::ErrorKind::AlreadyExists {
                ApiError::bad_request("目标位置已存在同名文件")
            } else {
                ApiError::internal("failed to create local file")
            }
        })?;
    if file.write_all(bytes).is_err() {
        drop(file);
        let _ = fs::remove_file(&path);
        return Err(ApiError::internal("failed to save uploaded file"));
    }
    Ok(StoredObject {
        object_key: key,
        bucket: bucket.bucket.clone(),
        prefix,
        etag: None,
        url: String::new(),
    })
}

pub(crate) fn existing_local_file(
    bucket: &storage_buckets::Model,
    key: &str,
) -> ApiResult<PathBuf> {
    // A browser supplies a relative key, never a disk path or an NTFS stream.
    if key.is_empty()
        || key.contains(['\\', ':'])
        || key.chars().any(char::is_control)
        || key.split('/').any(|part| {
            part.is_empty()
                || matches!(part, "." | "..")
                || (cfg!(windows) && part.ends_with(['.', ' ']))
        })
    {
        return Err(ApiError::bad_request("invalid object key"));
    }
    let path = ensure_within_local_root(bucket, &local_path(bucket, key)?)?;
    if !path.is_file() {
        return Err(ApiError::not_found("file content not found"));
    }
    Ok(path)
}

fn ensure_within_local_root(bucket: &storage_buckets::Model, path: &Path) -> ApiResult<PathBuf> {
    let root = fs::canonicalize(local_root(bucket)?)
        .map_err(|_| ApiError::not_found("local storage is unavailable"))?;
    let path = fs::canonicalize(path).map_err(|_| ApiError::not_found("file content not found"))?;
    if !path.starts_with(root) {
        return Err(ApiError::forbidden("file is outside local storage"));
    }
    Ok(path)
}

fn put_local_parts(
    bucket: &storage_buckets::Model,
    object_key: &str,
    parts: &[Vec<u8>],
) -> ApiResult<()> {
    let path = local_path(bucket, object_key)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|_| ApiError::internal("failed to prepare upload storage"))?;
    }
    let mut file = fs::File::create(path)
        .map_err(|_| ApiError::internal("failed to prepare upload storage"))?;
    for part in parts {
        std::io::Write::write_all(&mut file, part)
            .map_err(|_| ApiError::internal("failed to save uploaded file"))?;
    }
    Ok(())
}

fn put_local_files(
    bucket: &storage_buckets::Model,
    object_key: &str,
    part_paths: &[PathBuf],
) -> ApiResult<()> {
    let path = local_path(bucket, object_key)?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let root = local_root(bucket)?;
    if root.exists() {
        ensure_within_local_root(
            bucket,
            parent.ancestors().find(|p| p.exists()).unwrap_or(parent),
        )?;
    }
    fs::create_dir_all(parent)
        .map_err(|_| ApiError::internal("failed to prepare upload storage"))?;
    ensure_within_local_root(bucket, parent)?;
    // Never replace a managed or untracked file with the same display name.
    let mut file = tempfile::NamedTempFile::new_in(parent)
        .map_err(|_| ApiError::internal("failed to prepare upload storage"))?;
    for part_path in part_paths {
        let mut part = fs::File::open(part_path)
            .map_err(|_| ApiError::bad_request("upload task chunk is missing"))?;
        std::io::copy(&mut part, &mut file)
            .map_err(|_| ApiError::internal("failed to save uploaded file"))?;
    }
    file.persist_noclobber(&path).map_err(|error| {
        if error.error.kind() == io::ErrorKind::AlreadyExists {
            ApiError::bad_request("目标位置已存在同名文件")
        } else {
            ApiError::internal("failed to save uploaded file")
        }
    })?;
    Ok(())
}

fn get_local(bucket: &storage_buckets::Model, object_key: &str) -> ApiResult<Vec<u8>> {
    fs::read(local_path(bucket, object_key)?)
        .map_err(|_| ApiError::bad_request("file content not found"))
}

fn rename_local(
    bucket: &storage_buckets::Model,
    source_key: &str,
    target_key: &str,
) -> ApiResult<()> {
    let source = local_path(bucket, source_key)?;
    let target = local_path(bucket, target_key)?;
    ensure_within_local_root(bucket, &source)?;
    if fs::symlink_metadata(&target).is_ok() {
        return Err(ApiError::bad_request("target object already exists"));
    }
    if let Some(parent) = target.parent() {
        ensure_within_local_root(
            bucket,
            parent
                .ancestors()
                .find(|path| path.exists())
                .unwrap_or(parent),
        )?;
        fs::create_dir_all(parent)
            .map_err(|_| ApiError::internal("failed to prepare upload storage"))?;
    }
    fs::rename(source, target).map_err(|_| ApiError::internal("failed to rename stored object"))
}

fn delete_local(bucket: &storage_buckets::Model, object_key: &str) -> ApiResult<()> {
    match fs::remove_file(local_path(bucket, object_key)?) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(ApiError::internal("failed to delete stored object")),
    }
}

fn create_local_folder(bucket: &storage_buckets::Model, prefix: &str) -> ApiResult<()> {
    fs::create_dir_all(local_path(bucket, prefix)?)
        .map_err(|_| ApiError::internal("failed to create storage folder"))
}

fn metadata_local(
    profile: &storage_profiles::Model,
    bucket: &storage_buckets::Model,
    object_key: &str,
) -> ApiResult<ObjectMetadata> {
    let metadata = fs::metadata(local_path(bucket, object_key)?)
        .map_err(|_| ApiError::bad_request("file content not found"))?;
    if !metadata.is_file() {
        return Err(ApiError::bad_request("object is not a file"));
    }
    Ok(ObjectMetadata {
        size_bytes: i64::try_from(metadata.len()).unwrap_or(i64::MAX),
        updated_at: metadata
            .modified()
            .ok()
            .map(chrono::DateTime::<chrono::Utc>::from)
            .map(|time| time.to_rfc3339()),
        etag: None,
        url: public_url(profile, bucket, object_key),
    })
}

fn list_local(
    profile: &storage_profiles::Model,
    bucket: &storage_buckets::Model,
    prefix: Option<&str>,
) -> ApiResult<StorageBrowserRecord> {
    let root = local_root(bucket)?;
    let dir = prefix.map_or_else(|| Ok(root), |prefix| local_path(bucket, prefix))?;
    if dir.exists() {
        ensure_within_local_root(bucket, &dir)?;
    }
    let mut prefixes = Vec::new();
    let mut objects = Vec::new();
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Ok(StorageBrowserRecord { prefixes, objects });
        }
        Err(_) => return Err(ApiError::internal("failed to list local storage")),
    };

    for entry in entries {
        let entry = entry.map_err(|_| ApiError::internal("failed to list local storage"))?;
        if entry
            .file_type()
            .map_err(|_| ApiError::internal("failed to read local file metadata"))?
            .is_symlink()
        {
            continue;
        }
        let metadata = entry
            .metadata()
            .map_err(|_| ApiError::internal("failed to read local file metadata"))?;
        let name = entry.file_name().to_string_lossy().to_string();
        let key = join_key(prefix, &name);
        if metadata.is_dir() {
            prefixes.push(StoragePrefixRecord {
                prefix: format!("{}/", key.trim_end_matches('/')),
                name,
            });
        } else if metadata.is_file() {
            objects.push(StorageObjectRecord {
                key: key.clone(),
                name,
                prefix: prefix.unwrap_or_default().to_string(),
                url: public_url(profile, bucket, &key),
                size_bytes: i64::try_from(metadata.len()).unwrap_or(i64::MAX),
                updated_at: metadata
                    .modified()
                    .ok()
                    .map(chrono::DateTime::<chrono::Utc>::from)
                    .map(|time| time.to_rfc3339()),
                etag: None,
            });
        }
    }
    prefixes.sort_by(|left, right| left.prefix.cmp(&right.prefix));
    objects.sort_by(|left, right| left.key.cmp(&right.key));
    Ok(StorageBrowserRecord { prefixes, objects })
}

async fn put_s3(
    profile: &storage_profiles::Model,
    bucket: &storage_buckets::Model,
    object_key: &str,
    bytes: Vec<u8>,
) -> ApiResult<()> {
    let store = s3_store(profile, bucket)?;
    store
        .put(&s3_key(object_key)?, PutPayload::from(bytes))
        .await
        .map_err(|_| ApiError::internal("failed to save object to s3-compatible storage"))?;
    Ok(())
}

// Path::from escapes Unicode and punctuation into the key itself. The S3
// client already handles URL encoding when signing the HTTP request.
fn s3_key(key: &str) -> ApiResult<ObjectPath> {
    ObjectPath::parse(key).map_err(|_| ApiError::bad_request("invalid object key"))
}

fn remote_error(error: &object_store::Error) -> ApiError {
    match error {
        object_store::Error::AlreadyExists { .. } | object_store::Error::Precondition { .. } => {
            ApiError::bad_request("目标位置已存在同名文件")
        }
        object_store::Error::NotFound { .. } => ApiError::not_found("远程文件不存在"),
        _ => {
            tracing::warn!(%error, "remote object operation failed");
            ApiError::internal("远程存储操作失败，请检查连接和存储权限")
        }
    }
}

async fn create_s3(store: &AmazonS3, key: &ObjectPath, bytes: PutPayload) -> ApiResult<()> {
    store
        .put_opts(key, bytes, PutMode::Create.into())
        .await
        .map_err(|error| remote_error(&error))?;
    Ok(())
}

pub async fn put_new_remote_object(
    profile: &storage_profiles::Model,
    bucket: &storage_buckets::Model,
    prefix: Option<&str>,
    filename: &str,
    bytes: Vec<u8>,
) -> ApiResult<StoredObject> {
    let prefix = normalize_prefix(prefix)?;
    let object_key = join_key(prefix.as_deref(), filename);
    create_s3(
        &s3_store(profile, bucket)?,
        &s3_key(&object_key)?,
        bytes.into(),
    )
    .await?;
    Ok(StoredObject {
        url: public_url(profile, bucket, &object_key),
        object_key,
        bucket: bucket.bucket.clone(),
        prefix,
        etag: None,
    })
}

async fn put_s3_parts(
    profile: &storage_profiles::Model,
    bucket: &storage_buckets::Model,
    object_key: &str,
    parts: Vec<Vec<u8>>,
) -> ApiResult<()> {
    let store = s3_store(profile, bucket)?;
    let mut upload = store
        .put_multipart(&s3_key(object_key)?)
        .await
        .map_err(|_| ApiError::internal("failed to start multipart upload"))?;
    for part in parts {
        upload
            .put_part(PutPayload::from(part))
            .await
            .map_err(|_| ApiError::internal("failed to save multipart upload chunk"))?;
    }
    upload
        .complete()
        .await
        .map_err(|_| ApiError::internal("failed to complete multipart upload"))?;
    Ok(())
}

async fn put_s3_files(
    profile: &storage_profiles::Model,
    bucket: &storage_buckets::Model,
    object_key: &str,
    part_paths: &[PathBuf],
) -> ApiResult<()> {
    let store = s3_store(profile, bucket)?;
    let key = s3_key(object_key)?;
    if let [single] = part_paths {
        if tokio::fs::metadata(single)
            .await
            .is_ok_and(|meta| meta.len() <= 8 * 1024 * 1024)
        {
            let bytes = tokio::fs::read(single)
                .await
                .map_err(|_| ApiError::bad_request("upload task chunk is missing"))?;
            return create_s3(&store, &key, bytes.into()).await;
        }
    }
    // Reserve the destination before starting a multipart write. Concurrent
    // uploads and unmanaged objects in the same bucket must never be replaced.
    create_s3(&store, &key, PutPayload::default()).await?;
    let result = write_s3_files(&store, &key, part_paths).await;
    if result.is_err() {
        remove_reserved(&store, &key).await;
    }
    result
}

async fn remove_reserved(store: &AmazonS3, key: &ObjectPath) {
    if let Err(error) = store.delete(key).await {
        tracing::error!(%error, %key, "failed to clean up reserved object");
    }
}

async fn write_s3_files(store: &AmazonS3, key: &ObjectPath, paths: &[PathBuf]) -> ApiResult<()> {
    let mut upload = store
        .put_multipart(key)
        .await
        .map_err(|e| remote_error(&e))?;
    let result = async {
        // Assemble legal multipart sizes regardless of the browser's chunk size.
        const PART_SIZE: usize = 8 * 1024 * 1024;
        let mut part = Vec::new();
        for path in paths {
            let mut file = tokio::fs::File::open(path)
                .await
                .map_err(|_| ApiError::bad_request("upload file is missing"))?;
            loop {
                let remaining = (PART_SIZE - part.len()) as u64;
                let read = (&mut file)
                    .take(remaining)
                    .read_to_end(&mut part)
                    .await
                    .map_err(|_| ApiError::internal("failed to read upload file"))?;
                if part.len() == PART_SIZE {
                    upload
                        .put_part(std::mem::take(&mut part).into())
                        .await
                        .map_err(|e| remote_error(&e))?;
                }
                if read == 0 {
                    break;
                }
            }
        }
        if !part.is_empty() {
            upload
                .put_part(part.into())
                .await
                .map_err(|e| remote_error(&e))?;
        }
        upload.complete().await.map_err(|e| remote_error(&e))?;
        Ok(())
    }
    .await;
    if result.is_err() {
        let _ = upload.abort().await;
    }
    result
}

pub async fn archive_remote_object(
    profile: &storage_profiles::Model,
    bucket: &storage_buckets::Model,
    key: &str,
    path: &Path,
) -> ApiResult<()> {
    let store = s3_store(profile, bucket)?;
    let source = s3_key(key)?;
    let mut stream = store
        .get(&source)
        .await
        .map_err(|e| remote_error(&e))?
        .into_stream();
    let mut archive = tokio::fs::File::create_new(path)
        .await
        .map_err(|_| ApiError::internal("无法创建回收站文件"))?;
    while let Some(chunk) = stream.try_next().await.map_err(|e| remote_error(&e))? {
        archive
            .write_all(&chunk)
            .await
            .map_err(|_| ApiError::internal("无法写入回收站文件，请检查磁盘空间"))?;
    }
    archive
        .sync_all()
        .await
        .map_err(|_| ApiError::internal("无法保存回收站文件"))?;
    Ok(())
}

pub async fn restore_remote_object(
    profile: &storage_profiles::Model,
    bucket: &storage_buckets::Model,
    key: &str,
    archive: &Path,
) -> ApiResult<()> {
    put_s3_files(profile, bucket, key, &[archive.to_owned()]).await
}

/// Old soft deletions left the key available to external writers. Only purge
/// bytes that still match the object captured in that material's record.
pub async fn purge_legacy_remote_object(
    profile: &storage_profiles::Model,
    bucket: &storage_buckets::Model,
    file: &crate::models::_entities::upload_files::Model,
) -> ApiResult<()> {
    use sha2::{Digest, Sha256};

    let store = s3_store(profile, bucket)?;
    let key = s3_key(&file.object_key)?;
    let meta = match store.head(&key).await {
        Ok(meta) => meta,
        Err(object_store::Error::NotFound { .. }) => return Ok(()),
        Err(error) => return Err(remote_error(&error)),
    };
    let matches = if i64::try_from(meta.size).ok() != Some(file.size_bytes) {
        false
    } else if let Some(etag) = file.etag.as_ref() {
        meta.e_tag.as_ref() == Some(etag)
    } else if file.sha256.is_empty() {
        false
    } else {
        let mut hasher = Sha256::new();
        let mut stream = store
            .get(&key)
            .await
            .map_err(|e| remote_error(&e))?
            .into_stream();
        while let Some(chunk) = stream.try_next().await.map_err(|e| remote_error(&e))? {
            hasher.update(chunk);
        }
        hex::encode(hasher.finalize()) == file.sha256
    };
    if !matches {
        return Err(ApiError::bad_request(
            "远程文件与删除记录不符，已保留当前对象",
        ));
    }
    store.delete(&key).await.map_err(|e| remote_error(&e))
}

async fn get_s3(
    profile: &storage_profiles::Model,
    bucket: &storage_buckets::Model,
    object_key: &str,
) -> ApiResult<Vec<u8>> {
    let store = s3_store(profile, bucket)?;
    let bytes = store
        .get(&s3_key(object_key)?)
        .await
        .map_err(|_| ApiError::bad_request("file content not found"))?
        .bytes()
        .await
        .map_err(|_| ApiError::internal("failed to read object content"))?;
    Ok(bytes.to_vec())
}

async fn stream_s3(
    profile: &storage_profiles::Model,
    bucket: &storage_buckets::Model,
    object_key: &str,
    range: Option<Range<usize>>,
) -> ApiResult<ObjectByteStream> {
    let store = s3_store(profile, bucket)?;
    let result = store
        .get_opts(
            &s3_key(object_key)?,
            GetOptions {
                range: range.map(GetRange::Bounded),
                ..GetOptions::default()
            },
        )
        .await
        .map_err(|_| ApiError::bad_request("file content not found"))?;
    let total_size = result.meta.size;
    let range = result.range.clone();
    let stream = result
        .into_stream()
        .map_err(|error| io::Error::other(error.to_string()))
        .boxed();

    Ok(ObjectByteStream {
        total_size,
        range,
        stream,
    })
}

async fn rename_s3(
    profile: &storage_profiles::Model,
    bucket: &storage_buckets::Model,
    source_key: &str,
    target_key: &str,
) -> ApiResult<()> {
    let store = s3_store(profile, bucket)?;
    let source = s3_key(source_key)?;
    let target = s3_key(target_key)?;
    if source == target {
        return Ok(());
    }
    create_s3(&store, &target, PutPayload::default()).await?;
    if let Err(error) = store.copy(&source, &target).await {
        remove_reserved(&store, &target).await;
        return Err(remote_error(&error));
    }
    if let Err(error) = store.delete(&source).await {
        if store.head(&source).await.is_ok() {
            remove_reserved(&store, &target).await;
        }
        return Err(remote_error(&error));
    }
    Ok(())
}

async fn delete_s3(
    profile: &storage_profiles::Model,
    bucket: &storage_buckets::Model,
    object_key: &str,
) -> ApiResult<()> {
    let store = s3_store(profile, bucket)?;
    store
        .delete(&s3_key(object_key)?)
        .await
        .map_err(|_| ApiError::internal("failed to delete s3-compatible object"))
}

async fn create_s3_folder(
    profile: &storage_profiles::Model,
    bucket: &storage_buckets::Model,
    prefix: &str,
) -> ApiResult<()> {
    put_s3(profile, bucket, &format!("{prefix}.keep"), Vec::new()).await
}

async fn metadata_s3(
    profile: &storage_profiles::Model,
    bucket: &storage_buckets::Model,
    object_key: &str,
) -> ApiResult<ObjectMetadata> {
    let store = s3_store(profile, bucket)?;
    let metadata = store
        .head(&s3_key(object_key)?)
        .await
        .map_err(|e| remote_error(&e))?;
    Ok(ObjectMetadata {
        size_bytes: i64::try_from(metadata.size).unwrap_or(i64::MAX),
        updated_at: Some(metadata.last_modified.to_rfc3339()),
        etag: metadata.e_tag,
        url: public_url(profile, bucket, object_key),
    })
}

async fn list_s3(
    profile: &storage_profiles::Model,
    bucket: &storage_buckets::Model,
    prefix: Option<&str>,
) -> ApiResult<StorageBrowserRecord> {
    let store = s3_store(profile, bucket)?;
    let prefix_path = s3_key(prefix.unwrap_or_default())?;
    let result = store
        .list_with_delimiter(Some(&prefix_path))
        .await
        .map_err(|_| ApiError::internal("failed to list s3-compatible storage"))?;
    let prefixes = result
        .common_prefixes
        .into_iter()
        .map(|prefix| {
            let prefix = prefix.to_string();
            StoragePrefixRecord {
                name: prefix
                    .trim_end_matches('/')
                    .rsplit('/')
                    .next()
                    .unwrap_or(prefix.as_str())
                    .to_string(),
                prefix,
            }
        })
        .collect();
    let objects = result
        .objects
        .into_iter()
        .map(|object| {
            let key = object.location.to_string();
            StorageObjectRecord {
                name: key.rsplit('/').next().unwrap_or(key.as_str()).to_string(),
                prefix: prefix.unwrap_or_default().to_string(),
                url: public_url(profile, bucket, &key),
                key,
                size_bytes: i64::try_from(object.size).unwrap_or(i64::MAX),
                updated_at: Some(object.last_modified.to_rfc3339()),
                etag: object.e_tag,
            }
        })
        .collect();
    Ok(StorageBrowserRecord { prefixes, objects })
}

fn s3_store(
    profile: &storage_profiles::Model,
    bucket: &storage_buckets::Model,
) -> ApiResult<object_store::aws::AmazonS3> {
    let endpoint = profile
        .endpoint
        .as_deref()
        .filter(|value| !value.is_empty())
        .ok_or_else(|| ApiError::bad_request("storage endpoint is required"))?;
    let access_key_id = profile
        .access_key_id
        .as_deref()
        .filter(|value| !value.is_empty())
        .ok_or_else(|| ApiError::bad_request("access key id is required"))?;
    let secret_access_key = profile
        .secret_access_key
        .as_deref()
        .filter(|value| !value.is_empty())
        .ok_or_else(|| ApiError::bad_request("secret access key is required"))?;
    let region = profile.region.as_deref().unwrap_or("auto");

    AmazonS3Builder::new()
        .with_conditional_put(S3ConditionalPut::ETagMatch)
        .with_endpoint(endpoint)
        .with_bucket_name(&bucket.bucket)
        .with_region(region)
        .with_access_key_id(access_key_id)
        .with_secret_access_key(secret_access_key)
        .with_allow_http(endpoint.starts_with("http://"))
        .build()
        .map_err(|_| ApiError::bad_request("invalid s3-compatible storage configuration"))
}

fn local_root(bucket: &storage_buckets::Model) -> ApiResult<PathBuf> {
    let root = bucket
        .local_root
        .as_deref()
        .filter(|value| !value.is_empty())
        .ok_or_else(|| ApiError::bad_request("local root is required"))?;
    Ok(PathBuf::from(root))
}

fn local_path(bucket: &storage_buckets::Model, object_key: &str) -> ApiResult<PathBuf> {
    let root = local_root(bucket)?;
    let path = Path::new(object_key);
    if path.components().any(|component| {
        matches!(
            component,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        )
    }) {
        return Err(ApiError::bad_request("invalid object key"));
    }
    Ok(root.join(path))
}

fn join_key(prefix: Option<&str>, filename: &str) -> String {
    prefix
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map_or_else(
            || filename.to_string(),
            |prefix| format!("{}/{filename}", prefix.trim_end_matches('/')),
        )
}

fn public_url(
    profile: &storage_profiles::Model,
    bucket: &storage_buckets::Model,
    object_key: &str,
) -> String {
    let Some(base) = profile
        .public_base_url
        .as_deref()
        .or(bucket.public_prefix.as_deref())
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        return String::new();
    };
    if let Ok(mut url) = url::Url::parse(base) {
        if let Ok(mut segments) = url.path_segments_mut() {
            segments.pop_if_empty().extend(object_key.split('/'));
        }
        return url.into();
    }
    format!("{}/{}", base.trim_end_matches('/'), object_key)
}
