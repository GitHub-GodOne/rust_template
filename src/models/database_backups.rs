#![allow(clippy::missing_errors_doc)]

use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    time::Instant,
};

pub mod archive;

use chrono::{offset::Local, Datelike};
use loco_rs::prelude::*;
use reqwest::multipart;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, ConnectionTrait, EntityTrait, QueryFilter, Set, TransactionTrait,
};
use serde::Deserialize;
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::{
    errors::{ApiError, ApiResult},
    models::system_settings as settings,
    services::http_client::{self, HttpClientRuntimeOverrides},
};

pub use super::_entities::database_backups::{self, ActiveModel, Entity, Model};
use super::_entities::{database_restores, system_settings};

pub const RESTORE_CONFIRM_PHRASE: &str = "RESTORE DATABASE";

#[derive(Debug, Clone, Copy)]
pub enum BackupTrigger {
    Manual,
    Scheduled,
}

/// Optional metadata selected by the caller when a backup is created.
/// `None` keeps the historical behavior: the application's configured
/// database is backed up and delivery targets come from system settings.
#[derive(Debug, Default, Clone)]
pub struct BackupOptions {
    pub database_connection_id: Option<i32>,
    pub database_label: Option<String>,
    pub delivery_targets: Option<Vec<String>>,
}

impl BackupTrigger {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::Scheduled => "scheduled",
        }
    }
}

pub async fn create_postgres_backup(
    db: &DatabaseConnection,
    database_url: &str,
    created_by: Option<i32>,
    trigger: BackupTrigger,
) -> ApiResult<Model> {
    create_postgres_backup_with_options(
        db,
        database_url,
        created_by,
        trigger,
        BackupOptions::default(),
    )
    .await
}

pub async fn create_postgres_backup_with_options(
    db: &DatabaseConnection,
    database_url: &str,
    created_by: Option<i32>,
    trigger: BackupTrigger,
    options: BackupOptions,
) -> ApiResult<Model> {
    let started_at = Local::now();
    let timer = Instant::now();
    let filename = format!(
        "db_{}_{}.dump",
        started_at.format("%Y%m%d%H%M%S"),
        uuid::Uuid::new_v4().simple()
    );
    let object_key = format!(
        "{}/{:02}/{:02}/{}",
        started_at.year(),
        started_at.month(),
        started_at.day(),
        filename
    );
    let storage_root = settings::string_value(db, "backup.storage_root", "storage/backups").await?;
    let storage_path = PathBuf::from(storage_root).join(&object_key);

    if let Some(parent) = storage_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|_| ApiError::internal("failed to prepare backup storage"))?;
    }

    let result = tokio::process::Command::new("pg_dump")
        .arg("--format=custom")
        .arg("--file")
        .arg(&storage_path)
        .arg(database_url)
        .output()
        .await
        .map_err(|err| err.to_string())
        .and_then(|output| {
            if output.status.success() {
                Ok(())
            } else {
                Err(String::from_utf8_lossy(&output.stderr).to_string())
            }
        });

    let (status, size_bytes, sha256, error_message) = match result {
        Ok(()) => {
            let (size, digest) = file_digest(storage_path.clone()).await?;
            ("success", size, Some(digest), None)
        }
        Err(message) => {
            let _ = fs::remove_file(&storage_path);
            ("failed", 0, None, Some(trim_message(&message)))
        }
    };

    let duration_ms = i32::try_from(timer.elapsed().as_millis()).unwrap_or(i32::MAX);
    let model = database_backups::ActiveModel {
        filename: Set(filename),
        storage_path: Set(storage_path.display().to_string()),
        size_bytes: Set(size_bytes),
        sha256: Set(sha256),
        status: Set(status.to_string()),
        trigger_type: Set(trigger.as_str().to_string()),
        started_at: Set(started_at.into()),
        finished_at: Set(Some(Local::now().into())),
        duration_ms: Set(Some(duration_ms)),
        delivery_targets: Set(options.delivery_targets.as_ref().map(json_string)),
        delivery_status: Set(None),
        error_message: Set(error_message),
        database_connection_id: Set(options.database_connection_id),
        database_label: Set(options.database_label),
        created_by: Set(created_by),
        ..Default::default()
    }
    .insert(db)
    .await?;

    Ok(model)
}

pub struct RestoreOptions {
    pub table_ids: Option<Vec<u32>>,
    pub confirm_phrase: String,
    pub database_url: String,
}

pub async fn restore_postgres_backup(
    db: &DatabaseConnection,
    backup: Model,
    restored_by: Option<i32>,
    options: RestoreOptions,
) -> ApiResult<database_restores::Model> {
    validate_restore_confirmation(&options.confirm_phrase)?;
    validate_restorable_backup(&backup)?;
    // Use a dedicated connection to the restore target. This also serializes
    // different saved connections to the same DB without occupying the last
    // slot in the application's pool while persisting safety/audit records.
    let mut lock_options = sea_orm::ConnectOptions::new(options.database_url.clone());
    lock_options.min_connections(1).max_connections(1);
    let lock_db = sea_orm::Database::connect(lock_options).await?;
    let guard = lock_db.begin().await?;
    let lock = guard
        .query_one(sea_orm::Statement::from_string(
            sea_orm::DbBackend::Postgres,
            "SELECT pg_try_advisory_xact_lock(716502, 90217) AS acquired",
        ))
        .await?
        .ok_or_else(|| ApiError::internal("无法取得还原锁"))?;
    if !lock.try_get::<bool>("", "acquired")? {
        return Err(ApiError::bad_request("已有数据库还原正在执行"));
    }
    verify_backup_file(&backup).await?;
    let tables = if let Some(ids) = &options.table_ids {
        Some(archive::select_tables(
            archive::read_catalog(Path::new(&backup.storage_path)).await?,
            ids,
        )?)
    } else {
        None
    };

    let pre_restore_backup = create_postgres_backup_with_options(
        db,
        &options.database_url,
        restored_by,
        BackupTrigger::Manual,
        BackupOptions {
            database_connection_id: backup.database_connection_id,
            database_label: backup.database_label.clone(),
            delivery_targets: Some(Vec::new()),
        },
    )
    .await?;
    if pre_restore_backup.status != "success" {
        return Err(ApiError::bad_request(
            "pre-restore safety backup did not complete successfully",
        ));
    }

    let started_at = Local::now();
    let timer = Instant::now();
    let running = database_restores::ActiveModel {
        backup_id: Set(backup.id),
        status: Set("running".to_string()),
        confirm_phrase: Set(RESTORE_CONFIRM_PHRASE.to_string()),
        pre_restore_backup_id: Set(Some(pre_restore_backup.id)),
        started_at: Set(started_at.into()),
        restored_by: Set(restored_by),
        ..Default::default()
    }
    .insert(db)
    .await?;

    let result = if let Some(tables) = &tables {
        archive::restore_data(
            &options.database_url,
            Path::new(&backup.storage_path),
            tables,
        )
        .await
        .map_err(|err| err.message().to_owned())
    } else {
        run_pg_restore(&options.database_url, &backup.storage_path)
            .await
            .map(|_| "已完成整库还原".to_owned())
    };
    let finished_at = Local::now();
    let duration_ms = i32::try_from(timer.elapsed().as_millis()).unwrap_or(i32::MAX);
    let (status, output, error_message) = match result {
        Ok(output) => ("success", Some(output), None),
        Err(error) => ("failed", None, Some(error)),
    };

    // A successful full restore of the control database can roll its own
    // backup catalog back in time. Re-register the two files before the audit.
    let tx = db.begin().await?;
    let actor = match restored_by {
        Some(id)
            if super::_entities::users::Entity::find_by_id(id)
                .one(&tx)
                .await?
                .is_some() =>
        {
            Some(id)
        }
        _ => None,
    };
    let source_id = retain_backup(&tx, backup).await?;
    let safety_id = retain_backup(&tx, pre_restore_backup).await?;
    let existing = database_restores::Entity::find_by_id(running.id)
        .one(&tx)
        .await?;
    let same_record = existing.is_some_and(|row| {
        row.started_at == running.started_at
            && row.backup_id == source_id
            && row.status == "running"
    });
    let mut log = running.into_active_model();
    log.backup_id = Set(source_id);
    log.pre_restore_backup_id = Set(Some(safety_id));
    log.restored_by = Set(actor);
    log.status = Set(status.to_owned());
    log.finished_at = Set(Some(finished_at.into()));
    log.duration_ms = Set(Some(duration_ms));
    log.output = Set(output.or_else(|| {
        tables.as_ref().map(|list| {
            format!(
                "选定表：{}",
                list.tables
                    .iter()
                    .map(|t| format!("{}.{}", t.schema, t.name))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        })
    }));
    log.error_message = Set(error_message);
    let record = if same_record {
        log.update(&tx).await?
    } else {
        log.id = sea_orm::ActiveValue::NotSet;
        log.insert(&tx).await?
    };
    tx.commit().await?;
    guard.commit().await?;
    Ok(record)
}

async fn retain_backup(tx: &sea_orm::DatabaseTransaction, snapshot: Model) -> ApiResult<i32> {
    if let Some(row) = Entity::find()
        .filter(database_backups::Column::StoragePath.eq(&snapshot.storage_path))
        .filter(database_backups::Column::Sha256.eq(snapshot.sha256.clone()))
        .one(tx)
        .await?
    {
        return Ok(row.id);
    }
    let mut record = snapshot.into_active_model();
    record.id = sea_orm::ActiveValue::NotSet;
    record.created_by = Set(None);
    Ok(record.insert(tx).await?.id)
}

pub async fn deliver_backup(
    ctx: &AppContext,
    backup: Model,
    actor_id: Option<i32>,
) -> ApiResult<Model> {
    let db = &ctx.db;
    let settings = BackupDeliverySettings::load(db).await?;
    let targets = backup
        .delivery_targets
        .as_deref()
        .map(parse_targets)
        .unwrap_or_else(|| settings.targets());
    let http = tokio::sync::OnceCell::new();
    let mut statuses = BTreeMap::new();
    if targets.is_empty() {
        statuses.insert(
            "status".to_string(),
            "skipped: no delivery targets configured".to_string(),
        );
    }

    for target in &targets {
        if let Some(raw) = target.strip_prefix("library:") {
            let result = match raw.parse::<i32>() {
                Ok(id) if id > 0 => {
                    crate::controllers::admin::uploads::push_backup_to_library(
                        ctx, &backup, actor_id, id,
                    )
                    .await
                }
                _ => Err(ApiError::bad_request("素材库目标编号无效")),
            };
            statuses.insert(
                target.clone(),
                result
                    .map(|id| format!("success: material #{id}"))
                    .unwrap_or_else(|err| format!("failed: {}", err.message())),
            );
            continue;
        }
        let client = match http
            .get_or_init(|| async {
                let delivery_timeout_seconds =
                    u64::try_from(settings.delivery_timeout_seconds.clamp(1, 300)).unwrap_or(10);
                http_client::build_http_client_with_overrides(
                    db,
                    HttpClientRuntimeOverrides {
                        request_timeout_seconds: Some(delivery_timeout_seconds),
                        ..HttpClientRuntimeOverrides::default()
                    },
                )
                .await
            })
            .await
        {
            Ok(client) => client,
            Err(error) => {
                statuses.insert(target.clone(), format!("failed: {}", error.message()));
                continue;
            }
        };
        if let Some(selector) = target.strip_prefix("telegram:") {
            let result = send_telegram_selected(client, &settings, &backup, Some(selector)).await;
            statuses.insert(
                target.clone(),
                result.unwrap_or_else(|error| trim_message(&error)),
            );
            continue;
        }
        let result = match target.as_str() {
            "telegram" => send_telegram(client, &settings, &backup).await,
            "wecom" => send_text_webhook(client, &settings.wecom_webhook_url, &backup).await,
            "dingtalk" => send_text_webhook(client, &settings.dingtalk_webhook_url, &backup).await,
            "custom" => send_custom(client, &settings, &backup).await,
            _ => Err("skipped: unsupported delivery target".to_string()),
        };
        statuses.insert(
            target.clone(),
            result.unwrap_or_else(|error| trim_message(&error)),
        );
    }

    let mut active = backup.into_active_model();
    active.delivery_targets = Set(Some(json_string(&targets)));
    active.delivery_status = Set(Some(json_string(&statuses)));
    Ok(active.update(db).await?)
}

struct BackupDeliverySettings {
    delivery_targets: String,
    telegram_bot_token: String,
    telegram_chat_id: String,
    wecom_webhook_url: String,
    dingtalk_webhook_url: String,
    custom_webhook_url: String,
    delivery_timeout_seconds: i64,
    telegram_destinations: Vec<TelegramDestination>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TelegramDestination {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    pub bot_token: String,
    pub chat_id: String,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
}

fn default_enabled() -> bool {
    true
}

#[derive(Debug, Clone, serde::Serialize, utoipa::ToSchema)]
pub struct TelegramDestinationSummary {
    pub id: String,
    pub name: Option<String>,
    pub enabled: bool,
}

impl BackupDeliverySettings {
    async fn load(db: &DatabaseConnection) -> ApiResult<Self> {
        let settings = system_settings::Entity::find()
            .filter(system_settings::Column::GroupKey.eq("backup"))
            .all(db)
            .await?;
        let values = settings
            .into_iter()
            .map(|setting| (setting.key, setting.value))
            .collect::<BTreeMap<_, _>>();

        Ok(Self {
            delivery_targets: setting_value(&values, "backup.delivery_targets"),
            telegram_bot_token: setting_value(&values, "backup.telegram_bot_token"),
            telegram_chat_id: setting_value(&values, "backup.telegram_chat_id"),
            wecom_webhook_url: setting_value(&values, "backup.wecom_webhook_url"),
            dingtalk_webhook_url: setting_value(&values, "backup.dingtalk_webhook_url"),
            custom_webhook_url: setting_value(&values, "backup.custom_webhook_url"),
            delivery_timeout_seconds: setting_value(&values, "backup.delivery_timeout_seconds")
                .parse()
                .unwrap_or(10),
            telegram_destinations: serde_json::from_str(&setting_value(
                &values,
                "backup.telegram_destinations",
            ))
            .unwrap_or_default(),
        })
    }

    fn targets(&self) -> Vec<String> {
        parse_targets(&self.delivery_targets)
    }
}

pub async fn telegram_destination_summaries(
    db: &DatabaseConnection,
) -> ApiResult<Vec<TelegramDestinationSummary>> {
    let settings = BackupDeliverySettings::load(db).await?;
    Ok(settings
        .telegram_destinations
        .into_iter()
        .map(|destination| TelegramDestinationSummary {
            id: destination.id,
            name: destination.name,
            enabled: destination.enabled,
        })
        .collect())
}

async fn send_telegram(
    client: &reqwest::Client,
    settings: &BackupDeliverySettings,
    backup: &Model,
) -> Result<String, String> {
    send_telegram_selected(client, settings, backup, None).await
}

async fn send_telegram_selected(
    client: &reqwest::Client,
    settings: &BackupDeliverySettings,
    backup: &Model,
    selector: Option<&str>,
) -> Result<String, String> {
    let destinations = settings
        .telegram_destinations
        .clone()
        .into_iter()
        .filter(|destination| destination.enabled)
        .filter(|destination| {
            selector.is_none_or(|selector| {
                destination.id == selector || destination.name.as_deref() == Some(selector)
            })
        })
        .collect::<Vec<_>>();
    let destinations = if destinations.is_empty()
        && selector.is_none()
        && !settings.telegram_bot_token.trim().is_empty()
        && !settings.telegram_chat_id.trim().is_empty()
    {
        vec![TelegramDestination {
            id: "legacy".to_string(),
            name: Some("legacy".to_string()),
            bot_token: settings.telegram_bot_token.clone(),
            chat_id: settings.telegram_chat_id.clone(),
            enabled: true,
        }]
    } else {
        destinations
    };
    if destinations.is_empty() {
        return Err("skipped: telegram destination is not configured".to_string());
    }
    let mut results = Vec::new();
    let mut failed = false;
    for destination in destinations {
        let label = destination
            .name
            .clone()
            .unwrap_or_else(|| destination.id.clone());
        match send_telegram_to(client, &destination, backup).await {
            Ok(status) => results.push(format!("{label}: {status}")),
            Err(error) => {
                failed = true;
                results.push(format!("{label}: {}", trim_message(&error)));
            }
        }
    }
    if failed {
        Err(results.join(", "))
    } else {
        Ok(results.join(", "))
    }
}

async fn send_telegram_to(
    client: &reqwest::Client,
    destination: &TelegramDestination,
    backup: &Model,
) -> Result<String, String> {
    let base = format!("https://api.telegram.org/bot{}", destination.bot_token);
    let path = PathBuf::from(&backup.storage_path);
    if backup.status == "success" && path.is_file() {
        let bytes =
            fs::read(&path).map_err(|error| format!("failed to read backup file: {error}"))?;
        let file = multipart::Part::bytes(bytes)
            .file_name(backup.filename.clone())
            .mime_str("application/octet-stream")
            .map_err(|error| error.to_string())?;
        let response = client
            .post(format!("{base}/sendDocument"))
            .multipart(
                multipart::Form::new()
                    .text("chat_id", destination.chat_id.clone())
                    .text("caption", backup_message(backup))
                    .part("document", file),
            )
            .send()
            .await
            .map_err(|error| error.to_string())?;
        return response_status(&response);
    }
    post_json(
        client,
        &format!("{base}/sendMessage"),
        json!({"chat_id": destination.chat_id, "text": backup_message(backup)}),
    )
    .await
}

async fn send_text_webhook(
    client: &reqwest::Client,
    webhook_url: &str,
    backup: &Model,
) -> Result<String, String> {
    if webhook_url.trim().is_empty() {
        return Err("skipped: missing webhook url".to_string());
    }

    post_json(
        client,
        webhook_url,
        json!({
            "msgtype": "text",
            "text": {
                "content": backup_message(backup),
            },
        }),
    )
    .await
}

async fn send_custom(
    client: &reqwest::Client,
    settings: &BackupDeliverySettings,
    backup: &Model,
) -> Result<String, String> {
    if settings.custom_webhook_url.trim().is_empty() {
        return Err("skipped: missing custom webhook url".to_string());
    }

    let metadata = backup_metadata(backup);
    let path = PathBuf::from(&backup.storage_path);
    if backup.status == "success" && path.exists() {
        let bytes = fs::read(&path).map_err(|err| format!("failed to read backup file: {err}"))?;
        let file_part = multipart::Part::bytes(bytes)
            .file_name(backup.filename.clone())
            .mime_str("application/octet-stream")
            .map_err(|err| err.to_string())?;
        let form = multipart::Form::new()
            .text("metadata", metadata.to_string())
            .part("file", file_part);
        let response = client
            .post(settings.custom_webhook_url.trim())
            .multipart(form)
            .send()
            .await
            .map_err(|err| err.to_string())?;
        return response_status(&response);
    }

    post_json(client, &settings.custom_webhook_url, metadata).await
}

async fn post_json(
    client: &reqwest::Client,
    url: &str,
    payload: serde_json::Value,
) -> Result<String, String> {
    let response = client
        .post(url.trim())
        .json(&payload)
        .send()
        .await
        .map_err(|err| err.to_string())?;
    response_status(&response)
}

fn response_status(response: &reqwest::Response) -> Result<String, String> {
    let status = response.status();
    if status.is_success() {
        Ok("success".to_string())
    } else {
        Err(format!("failed: http {status}"))
    }
}

fn backup_message(backup: &Model) -> String {
    format!(
        "数据库备份 #{id}\n数据库：{database}\n文件：{filename}\n状态：{status}\n大小：{size} B\nSHA-256：{sha}\n开始：{started}\n结束：{finished}\n错误：{error}",
        id = backup.id,
        database = backup.database_label.as_deref().unwrap_or("当前项目数据库"),
        filename = backup.filename,
        status = backup.status,
        size = backup.size_bytes,
        sha = backup.sha256.as_deref().unwrap_or("-"),
        started = backup.started_at.to_rfc3339(),
        finished = backup
            .finished_at
            .map_or_else(|| "-".to_string(), |value| value.to_rfc3339()),
        error = backup.error_message.as_deref().unwrap_or("-"),
    )
}

fn backup_metadata(backup: &Model) -> serde_json::Value {
    json!({
        "id": backup.id,
        "filename": backup.filename,
        "storage_path": backup.storage_path,
        "size_bytes": backup.size_bytes,
        "sha256": backup.sha256,
        "status": backup.status,
        "trigger_type": backup.trigger_type,
        "started_at": backup.started_at.to_rfc3339(),
        "finished_at": backup.finished_at.map(|value| value.to_rfc3339()),
        "duration_ms": backup.duration_ms,
        "error_message": backup.error_message,
        "database_connection_id": backup.database_connection_id,
        "database_label": backup.database_label,
    })
}

fn validate_restorable_backup(backup: &Model) -> ApiResult<()> {
    if backup.status != "success" {
        return Err(ApiError::bad_request(
            "only successful backups can be restored",
        ));
    }
    if backup.sha256.is_none() {
        return Err(ApiError::bad_request("backup checksum is missing"));
    }
    Ok(())
}

pub fn validate_restore_confirmation(confirm_phrase: &str) -> ApiResult<()> {
    if confirm_phrase.trim() == RESTORE_CONFIRM_PHRASE {
        Ok(())
    } else {
        Err(ApiError::bad_request(
            "restore confirmation phrase is invalid",
        ))
    }
}

async fn file_digest(path: PathBuf) -> ApiResult<(i64, String)> {
    tokio::task::spawn_blocking(move || {
        let mut file =
            fs::File::open(path).map_err(|_| ApiError::bad_request("备份文件不可读取"))?;
        let mut digest = Sha256::new();
        let size = std::io::copy(&mut file, &mut digest)
            .map_err(|_| ApiError::internal("读取备份文件失败"))?;
        Ok((
            i64::try_from(size).map_err(|_| ApiError::internal("文件过大"))?,
            hex::encode(digest.finalize()),
        ))
    })
    .await
    .map_err(|_| ApiError::internal("校验备份文件失败"))?
}

pub(crate) async fn verify_backup_file(backup: &Model) -> ApiResult<()> {
    validate_restorable_backup(backup)?;
    let (size, digest) = file_digest(PathBuf::from(&backup.storage_path)).await?;
    if size == backup.size_bytes && backup.sha256.as_deref() == Some(digest.as_str()) {
        Ok(())
    } else {
        Err(ApiError::bad_request("备份大小或 SHA-256 校验不匹配"))
    }
}

async fn run_pg_restore(database_url: &str, storage_path: &str) -> Result<String, String> {
    let output = tokio::process::Command::new("pg_restore")
        .args(pg_restore_args(database_url, Path::new(storage_path)))
        .output()
        .await
        .map_err(|err| err.to_string())?;

    if output.status.success() {
        Ok(trim_message(&String::from_utf8_lossy(&output.stdout)))
    } else {
        Err(trim_message(&String::from_utf8_lossy(&output.stderr)))
    }
}

#[must_use]
pub fn pg_restore_args(database_url: &str, storage_path: &Path) -> Vec<OsString> {
    vec![
        "--single-transaction".into(),
        "--clean".into(),
        "--if-exists".into(),
        "--no-owner".into(),
        "--no-privileges".into(),
        "--dbname".into(),
        database_url.into(),
        storage_path.as_os_str().to_os_string(),
    ]
}

fn parse_targets(value: &str) -> Vec<String> {
    serde_json::from_str::<Vec<String>>(value)
        .unwrap_or_else(|_| {
            value
                .split(',')
                .map(str::trim)
                .filter(|target| !target.is_empty())
                .map(ToString::to_string)
                .collect()
        })
        .into_iter()
        .map(|target| target.trim().to_ascii_lowercase())
        .filter(|target| !target.is_empty())
        .collect()
}

fn setting_value(values: &BTreeMap<String, String>, key: &str) -> String {
    values.get(key).cloned().unwrap_or_default()
}

fn json_string<T: serde::Serialize>(value: &T) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "{}".to_string())
}

fn trim_message(message: &str) -> String {
    message.chars().take(1000).collect()
}

#[cfg(test)]
mod tests {
    use std::{ffi::OsString, path::Path};

    use super::{pg_restore_args, validate_restore_confirmation, RESTORE_CONFIRM_PHRASE};

    #[test]
    fn validates_restore_confirmation_phrase() {
        assert!(validate_restore_confirmation(RESTORE_CONFIRM_PHRASE).is_ok());
        assert!(validate_restore_confirmation(" RESTORE DATABASE ").is_ok());
        assert!(validate_restore_confirmation("restore database").is_err());
    }

    #[test]
    fn builds_pg_restore_args_without_shell_interpolation() {
        let args = pg_restore_args(
            "postgres://user:pass@localhost/db?sslmode=disable",
            Path::new("storage/backups/2026/05/db.dump"),
        );

        assert_eq!(
            args,
            vec![
                OsString::from("--single-transaction"),
                OsString::from("--clean"),
                OsString::from("--if-exists"),
                OsString::from("--no-owner"),
                OsString::from("--no-privileges"),
                OsString::from("--dbname"),
                OsString::from("postgres://user:pass@localhost/db?sslmode=disable"),
                OsString::from("storage/backups/2026/05/db.dump"),
            ]
        );
    }
}
