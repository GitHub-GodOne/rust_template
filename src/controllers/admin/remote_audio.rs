//! 远程音频 (`/api/admin/remote-audio`): listening to what this machine
//! plays, without its screen.
//!
//! A ticket (`POST /tickets`) opens the WebSocket `/ws/{ticket}`, which
//! first sends a `format` message, then binary chunks of 16-bit PCM
//! (`services::audio_capture`) and a `stats` message every few seconds.
//! Every listening session is a `remote_audio_sessions` row that counts the
//! audio bytes sent from opening to closing; live sessions also show in
//! 在线会话 → 远程连接, where admins can end them.

#![allow(clippy::missing_errors_doc)]

use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex, OnceLock,
    },
    time::Duration as StdDuration,
};

use axum::extract::{
    ws::{Message, WebSocket, WebSocketUpgrade},
    Path, Query,
};
use chrono::{DateTime, Duration, Utc};
use loco_rs::{hash, prelude::*};
use sea_orm::{
    sea_query::Expr, ActiveModelTrait, ColumnTrait, DatabaseConnection, EntityTrait,
    IntoActiveModel, PaginatorTrait, QueryFilter, QueryOrder, QuerySelect, Select, Set,
};
use serde::{Deserialize, Serialize};
use tokio::sync::Notify;
use uuid::Uuid;

use crate::{
    controllers::admin::{authorize, remote_sessions::RemoteSessionRecord, sessions},
    errors::{ApiError, ApiResult},
    models::_entities::{remote_audio_sessions, system_settings, users},
    responses::{self, ApiResponse},
    services::{
        audio_capture::{self, Chunk, Quality, CHUNK_MS, QUALITIES},
        client_info::ClientInfo,
    },
};

pub const LIST_PERMISSION: &str = "system:remote_audio:list";
pub const LISTEN_PERMISSION: &str = "system:remote_audio:listen";
const TICKET_TTL_SECONDS: i64 = 60;
const STATS_INTERVAL: StdDuration = StdDuration::from_secs(2);
/// Stats ticks between saving the counters, so a crash loses little.
const FLUSH_EVERY_TICKS: u32 = 5;
const DEFAULT_QUALITY: &str = "standard";
const LOCAL_TARGET_KEY: &str = "local-audio";
const PUBLIC_SETTINGS_GROUP: &str = "remote_audio_public";
const PUBLIC_ENABLED_KEY: &str = "remote_audio.public.enabled";
const PUBLIC_SLUG_KEY: &str = "remote_audio.public.slug";
const PUBLIC_TITLE_KEY: &str = "remote_audio.public.title";
const PUBLIC_SUBTITLE_KEY: &str = "remote_audio.public.subtitle";
const PUBLIC_QUALITY_KEY: &str = "remote_audio.public.default_quality";
const PUBLIC_PASSWORD_KEY: &str = "remote_audio.public.password_hash";
const PUBLIC_STATIONS_KEY: &str = "remote_audio.public.stations";
const PUBLIC_DEFAULT_STATION_KEY: &str = "remote_audio.public.default_station_url";
const MAX_PUBLIC_STATIONS: usize = 20;

static TICKETS: OnceLock<Mutex<HashMap<String, AudioTicket>>> = OnceLock::new();
static LIVE: OnceLock<Mutex<HashMap<i32, Arc<LiveAudio>>>> = OnceLock::new();

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct AudioQualityRecord {
    /// `high`, `standard` or `low`.
    pub key: String,
    pub sample_rate: u32,
    pub channels: u16,
    /// Bitrate while sound plays; silence costs nothing.
    pub bitrate_kbps: u32,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct AudioStatusRecord {
    pub supported: bool,
    /// `wasapi` (Windows) or `pulseaudio` (Linux).
    pub backend: Option<String>,
    /// Playback device that is captured.
    pub device: Option<String>,
    /// Why capture is unavailable.
    pub message: Option<String>,
    pub qualities: Vec<AudioQualityRecord>,
    pub default_quality: String,
}

#[derive(Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct CreateAudioTicketParams {
    /// One of the `qualities` keys; `standard` when empty.
    pub quality: Option<String>,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct AudioTicketRecord {
    pub ticket: String,
    pub expires_at: String,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct PublicAudioSettingsRecord {
    pub enabled: bool,
    pub slug: String,
    pub title: String,
    pub subtitle: String,
    pub default_quality: String,
    pub has_password: bool,
    pub public_path: String,
    pub stations: Vec<PublicAudioStation>,
    pub default_station_url: String,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct PublicAudioStation {
    pub name: String,
    pub url: String,
}

#[derive(Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct SavePublicAudioSettingsParams {
    pub enabled: bool,
    pub slug: String,
    pub title: String,
    pub subtitle: String,
    pub default_quality: String,
    /// Empty or missing keeps the current password.
    pub password: Option<String>,
    /// Explicitly removes the saved password.
    pub clear_password: Option<bool>,
    /// Missing preserves the existing list; an empty list clears it.
    pub stations: Option<Vec<PublicAudioStation>>,
    /// Empty selects local audio; missing keeps the saved choice if it still exists.
    pub default_station_url: Option<String>,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct PublicAudioPageRecord {
    pub title: String,
    pub subtitle: String,
    pub requires_password: bool,
    pub supported: bool,
    pub message: Option<String>,
    pub qualities: Vec<AudioQualityRecord>,
    pub default_quality: String,
    pub stations: Vec<PublicAudioStation>,
    pub default_station_url: String,
}

#[derive(Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct CreatePublicAudioTicketParams {
    pub quality: Option<String>,
    pub password: Option<String>,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct AudioSessionRecord {
    pub id: i32,
    pub user_id: Option<i32>,
    pub user_name: Option<String>,
    pub user_email: Option<String>,
    pub quality: String,
    pub sample_rate: i32,
    pub channels: i32,
    /// Audio bytes sent from opening to closing (live: so far).
    pub bytes_sent: i64,
    /// Audio actually sent; silence is skipped.
    pub audio_ms: i64,
    /// From opening to closing (live: so far).
    pub duration_ms: i64,
    /// `live`, `ended` or `failed`.
    pub status: String,
    /// `client`, `disconnected`, `admin`, `user_disabled`, `error` or
    /// `server_stopped`.
    pub close_reason: Option<String>,
    pub error_message: Option<String>,
    pub device: Option<String>,
    pub client_ip: Option<String>,
    pub user_agent: Option<String>,
    pub started_at: String,
    pub ended_at: Option<String>,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct AudioSessionPage {
    pub items: Vec<AudioSessionRecord>,
    pub page: u64,
    pub page_size: u64,
    pub total: u64,
    /// Bytes of every session matching the filters.
    pub total_bytes: i64,
}

#[derive(Debug, Deserialize, Serialize, utoipa::IntoParams, utoipa::ToSchema)]
#[into_params(parameter_in = Query)]
pub struct AudioSessionQueryParams {
    pub page: Option<u64>,
    pub page_size: Option<u64>,
    /// Matches the listener's name or email.
    pub keyword: Option<String>,
    pub user_id: Option<i32>,
    /// `live`, `ended` or `failed`.
    pub status: Option<String>,
}

#[derive(Debug, Clone)]
struct AudioTicket {
    user_id: Option<i32>,
    is_public: bool,
    quality: Quality,
    client: ClientInfo,
    expires_at: DateTime<Utc>,
}

/// A listening session while its WebSocket is open.
struct LiveAudio {
    id: i32,
    user_id: Option<i32>,
    is_public: bool,
    quality: Quality,
    device: String,
    started_at: DateTime<Utc>,
    bytes_sent: AtomicU64,
    audio_ms: AtomicU64,
    last_active: Mutex<DateTime<Utc>>,
    close_reason: Mutex<Option<&'static str>>,
    stop: Notify,
}

impl LiveAudio {
    fn stop(&self, reason: &'static str) {
        if let Ok(mut close_reason) = self.close_reason.lock() {
            close_reason.get_or_insert(reason);
        }
        self.stop.notify_one();
    }

    fn remote_record(&self) -> RemoteSessionRecord {
        let last_active = self
            .last_active
            .lock()
            .map_or(self.started_at, |value| *value);
        RemoteSessionRecord {
            kind: "audio".to_string(),
            id: self.id.to_string(),
            user_id: self.user_id.unwrap_or_default(),
            user_name: self.user_id.is_none().then(|| "公开访客".to_string()),
            user_email: None,
            target_key: LOCAL_TARGET_KEY.to_string(),
            target_name: if self.is_public {
                format!("公开音频（{}）", self.quality.key)
            } else {
                format!("本机音频（{}）", self.quality.key)
            },
            address: Some(self.device.clone()).filter(|device| !device.is_empty()),
            status: "running".to_string(),
            viewers: 1,
            created_at: self.started_at.to_rfc3339(),
            last_active_at: last_active.to_rfc3339(),
        }
    }
}

fn ticket_store() -> &'static Mutex<HashMap<String, AudioTicket>> {
    TICKETS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn live_store() -> &'static Mutex<HashMap<i32, Arc<LiveAudio>>> {
    LIVE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn quality_record(quality: &Quality) -> AudioQualityRecord {
    AudioQualityRecord {
        key: quality.key.to_string(),
        sample_rate: quality.sample_rate,
        channels: quality.channels,
        bitrate_kbps: quality.bitrate_kbps(),
    }
}

#[derive(Clone)]
struct PublicAudioConfig {
    enabled: bool,
    slug: String,
    title: String,
    subtitle: String,
    default_quality: String,
    password_hash: String,
    stations: Vec<PublicAudioStation>,
    default_station_url: String,
}

impl Default for PublicAudioConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            slug: "radio".to_string(),
            title: "此刻正在播放".to_string(),
            subtitle: "来自这台设备的实时声音".to_string(),
            default_quality: DEFAULT_QUALITY.to_string(),
            password_hash: String::new(),
            stations: Vec::new(),
            default_station_url: String::new(),
        }
    }
}

impl PublicAudioConfig {
    fn record(&self) -> PublicAudioSettingsRecord {
        PublicAudioSettingsRecord {
            enabled: self.enabled,
            slug: self.slug.clone(),
            title: self.title.clone(),
            subtitle: self.subtitle.clone(),
            default_quality: self.default_quality.clone(),
            has_password: !self.password_hash.is_empty(),
            public_path: format!("/radio/{}", self.slug),
            stations: self.stations.clone(),
            default_station_url: self.default_station_url.clone(),
        }
    }
}

async fn load_public_config(db: &DatabaseConnection) -> Result<PublicAudioConfig, sea_orm::DbErr> {
    let rows = system_settings::Entity::find()
        .filter(system_settings::Column::GroupKey.eq(PUBLIC_SETTINGS_GROUP))
        .all(db)
        .await?;
    let values: HashMap<String, String> = rows
        .into_iter()
        .map(|setting| (setting.key, setting.value))
        .collect();
    let defaults = PublicAudioConfig::default();
    let stations: Vec<PublicAudioStation> = values
        .get(PUBLIC_STATIONS_KEY)
        .and_then(|value| serde_json::from_str(value).ok())
        .unwrap_or_default();
    let default_station_url = values
        .get(PUBLIC_DEFAULT_STATION_KEY)
        .filter(|url| stations.iter().any(|station| &station.url == *url))
        .cloned()
        .unwrap_or_default();
    Ok(PublicAudioConfig {
        enabled: values
            .get(PUBLIC_ENABLED_KEY)
            .is_some_and(|value| value == "true"),
        slug: values
            .get(PUBLIC_SLUG_KEY)
            .cloned()
            .unwrap_or(defaults.slug),
        title: values
            .get(PUBLIC_TITLE_KEY)
            .cloned()
            .unwrap_or(defaults.title),
        subtitle: values
            .get(PUBLIC_SUBTITLE_KEY)
            .cloned()
            .unwrap_or(defaults.subtitle),
        default_quality: values
            .get(PUBLIC_QUALITY_KEY)
            .cloned()
            .unwrap_or(defaults.default_quality),
        password_hash: values.get(PUBLIC_PASSWORD_KEY).cloned().unwrap_or_default(),
        stations,
        default_station_url,
    })
}

struct SettingSpec<'a> {
    key: &'a str,
    name: &'a str,
    value: String,
    value_type: &'a str,
    encrypted: bool,
    sort_order: i32,
}

async fn save_public_setting(
    db: &DatabaseConnection,
    user_id: i32,
    spec: SettingSpec<'_>,
) -> Result<(), sea_orm::DbErr> {
    if let Some(setting) = system_settings::Entity::find()
        .filter(system_settings::Column::Key.eq(spec.key))
        .one(db)
        .await?
    {
        let mut active = setting.into_active_model();
        active.name = Set(spec.name.to_string());
        active.group_key = Set(PUBLIC_SETTINGS_GROUP.to_string());
        active.value = Set(spec.value);
        active.value_type = Set(spec.value_type.to_string());
        active.is_builtin = Set(true);
        active.is_encrypted = Set(spec.encrypted);
        active.sort_order = Set(spec.sort_order);
        active.updated_by = Set(Some(user_id));
        active.update(db).await?;
    } else {
        system_settings::ActiveModel {
            key: Set(spec.key.to_string()),
            name: Set(spec.name.to_string()),
            group_key: Set(PUBLIC_SETTINGS_GROUP.to_string()),
            value: Set(spec.value),
            value_type: Set(spec.value_type.to_string()),
            default_value: Set(None),
            description: Set(None),
            is_public: Set(false),
            is_builtin: Set(true),
            is_encrypted: Set(spec.encrypted),
            sort_order: Set(spec.sort_order),
            created_by: Set(Some(user_id)),
            updated_by: Set(Some(user_id)),
            ..Default::default()
        }
        .insert(db)
        .await?;
    }
    Ok(())
}

pub(super) fn normalize_public_slug(value: &str) -> ApiResult<String> {
    let slug = value.trim().trim_matches('/').to_ascii_lowercase();
    let valid = (2..=64).contains(&slug.len())
        && slug
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_'))
        && slug
            .chars()
            .next()
            .is_some_and(|character| character.is_ascii_alphanumeric());
    if !valid {
        return Err(ApiError::bad_request(
            "公开地址标识需为 2–64 位，只能包含字母、数字、短横线和下划线，并以字母或数字开头",
        ));
    }
    Ok(slug)
}

pub(super) fn validate_public_text(value: &str, label: &str, max: usize) -> ApiResult<String> {
    let value = value.trim();
    if value.is_empty() {
        return Err(ApiError::bad_request(format!("{label}不能为空")));
    }
    if value.chars().count() > max {
        return Err(ApiError::bad_request(format!(
            "{label}不能超过 {max} 个字符"
        )));
    }
    Ok(value.to_string())
}

fn normalize_public_stations(
    stations: Vec<PublicAudioStation>,
) -> ApiResult<Vec<PublicAudioStation>> {
    if stations.len() > MAX_PUBLIC_STATIONS {
        return Err(ApiError::bad_request("最多添加 20 个外部电台"));
    }
    let mut seen = std::collections::HashSet::new();
    stations
        .into_iter()
        .map(|station| {
            let name = validate_public_text(&station.name, "电台名称", 80)?;
            let url = normalize_station_url(&station.url)?;
            if !seen.insert(url.clone()) {
                return Err(ApiError::bad_request("不能添加重复的电台链接"));
            }
            Ok(PublicAudioStation { name, url })
        })
        .collect()
}

fn normalize_station_url(raw: &str) -> ApiResult<String> {
    let invalid = || {
        ApiError::bad_request(
            "请输入完整的 HTTP 或 HTTPS 公开收听链接，例如 https://example.com/radio/my-radio",
        )
    };
    let raw = raw.trim();
    if raw.len() > 2048 || !(raw.starts_with("http://") || raw.starts_with("https://")) {
        return Err(invalid());
    }
    let parsed = url::Url::parse(raw).map_err(|_| invalid())?;
    if parsed.host().is_none()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        return Err(invalid());
    }
    let path = parsed.path().strip_prefix("/radio/").ok_or_else(invalid)?;
    let (prefix, slug) = path
        .strip_prefix("music/")
        .map_or(("", path), |slug| ("music/", slug));
    let slug = slug.trim_end_matches('/');
    if slug.contains('/') {
        return Err(invalid());
    }
    let slug = normalize_public_slug(slug).map_err(|_| invalid())?;
    Ok(format!(
        "{}/radio/{prefix}{slug}",
        parsed.origin().ascii_serialization()
    ))
}

async fn audio_support_record() -> ApiResult<AudioStatusRecord> {
    let support = tokio::task::spawn_blocking(audio_capture::support)
        .await
        .map_err(|_| ApiError::internal("failed to probe audio capture"))?;
    Ok(AudioStatusRecord {
        supported: support.supported,
        backend: support.backend.map(ToString::to_string),
        device: support.device,
        message: support.message,
        qualities: QUALITIES.iter().map(quality_record).collect(),
        default_quality: DEFAULT_QUALITY.to_string(),
    })
}

#[utoipa::path(
    get,
    path = "/api/admin/remote-audio/status",
    tag = "admin-remote-audio",
    security(("bearer_auth" = [])),
    responses((status = 200, body = ApiResponse<AudioStatusRecord>))
)]
#[debug_handler]
pub async fn status(auth: auth::JWT, State(ctx): State<AppContext>) -> ApiResult<Response> {
    authorize(&ctx, &auth, LIST_PERMISSION).await?;
    Ok(responses::ok(audio_support_record().await?))
}

#[debug_handler]
pub async fn public_settings(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
) -> ApiResult<Response> {
    authorize(&ctx, &auth, LIST_PERMISSION).await?;
    Ok(responses::ok(load_public_config(&ctx.db).await?.record()))
}

#[debug_handler]
pub async fn update_public_settings(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Json(params): Json<SavePublicAudioSettingsParams>,
) -> ApiResult<Response> {
    let user = authorize(&ctx, &auth, LISTEN_PERMISSION).await?;
    let previous = load_public_config(&ctx.db).await?;
    let slug = normalize_public_slug(&params.slug)?;
    let title = validate_public_text(&params.title, "页面标题", 80)?;
    let subtitle = validate_public_text(&params.subtitle, "页面副标题", 160)?;
    let quality = audio_capture::quality(params.default_quality.trim())
        .ok_or_else(|| ApiError::bad_request("默认音质无效"))?;
    let stations = normalize_public_stations(params.stations.unwrap_or(previous.stations))?;
    let default_station_url = match params.default_station_url.as_deref().map(str::trim) {
        Some("") => String::new(),
        Some(url) => {
            let url = normalize_station_url(url)?;
            if !stations.iter().any(|station| station.url == url) {
                return Err(ApiError::bad_request("默认电台必须在当前电台列表中"));
            }
            url
        }
        None => stations
            .iter()
            .any(|station| station.url == previous.default_station_url)
            .then_some(previous.default_station_url)
            .unwrap_or_default(),
    };
    let stations_json = serde_json::to_string(&stations)
        .map_err(|_| ApiError::internal("failed to encode public radio stations"))?;
    let password_hash = if params.clear_password.unwrap_or(false) {
        String::new()
    } else if let Some(password) = params
        .password
        .as_deref()
        .map(str::trim)
        .filter(|password| !password.is_empty())
    {
        if password.chars().count() > 128 {
            return Err(ApiError::bad_request("访问密码不能超过 128 个字符"));
        }
        let password = password.to_string();
        tokio::task::spawn_blocking(move || hash::hash_password(&password))
            .await
            .map_err(|_| ApiError::internal("生成访问密码失败"))?
            .map_err(|_| ApiError::internal("生成访问密码失败"))?
    } else {
        previous.password_hash.clone()
    };
    let access_changed = previous.enabled != params.enabled
        || previous.slug != slug
        || previous.password_hash != password_hash;

    let specs = [
        SettingSpec {
            key: PUBLIC_ENABLED_KEY,
            name: "启用远程音频公开页面",
            value: params.enabled.to_string(),
            value_type: "boolean",
            encrypted: false,
            sort_order: 500,
        },
        SettingSpec {
            key: PUBLIC_SLUG_KEY,
            name: "远程音频公开地址",
            value: slug,
            value_type: "string",
            encrypted: false,
            sort_order: 501,
        },
        SettingSpec {
            key: PUBLIC_TITLE_KEY,
            name: "远程音频公开页标题",
            value: title,
            value_type: "string",
            encrypted: false,
            sort_order: 502,
        },
        SettingSpec {
            key: PUBLIC_SUBTITLE_KEY,
            name: "远程音频公开页副标题",
            value: subtitle,
            value_type: "string",
            encrypted: false,
            sort_order: 503,
        },
        SettingSpec {
            key: PUBLIC_QUALITY_KEY,
            name: "远程音频公开页默认音质",
            value: quality.key.to_string(),
            value_type: "string",
            encrypted: false,
            sort_order: 504,
        },
        SettingSpec {
            key: PUBLIC_PASSWORD_KEY,
            name: "远程音频公开页访问密码",
            value: password_hash,
            value_type: "secret",
            encrypted: true,
            sort_order: 505,
        },
        SettingSpec {
            key: PUBLIC_STATIONS_KEY,
            name: "公开收听页外部电台",
            value: stations_json,
            value_type: "json",
            encrypted: false,
            sort_order: 506,
        },
        SettingSpec {
            key: PUBLIC_DEFAULT_STATION_KEY,
            name: "公开收听页默认电台",
            value: default_station_url,
            value_type: "string",
            encrypted: false,
            sort_order: 507,
        },
    ];
    for spec in specs {
        save_public_setting(&ctx.db, user.id, spec).await?;
    }

    // Existing anonymous tickets/connections must not outlive an access change.
    if access_changed {
        if let Ok(mut tickets) = ticket_store().lock() {
            tickets.retain(|_, ticket| !ticket.is_public);
        }
        stop_where(|live| live.is_public, "admin");
    }
    Ok(responses::ok(load_public_config(&ctx.db).await?.record()))
}

#[debug_handler]
pub async fn public_page(
    State(ctx): State<AppContext>,
    Path(slug): Path<String>,
) -> ApiResult<Response> {
    let config = load_public_config(&ctx.db).await?;
    if !config.enabled || config.slug != normalize_public_slug(&slug)? {
        return Err(ApiError::not_found("公开收听页面不存在或尚未开放"));
    }
    let status = audio_support_record().await?;
    Ok(responses::ok(PublicAudioPageRecord {
        title: config.title,
        subtitle: config.subtitle,
        requires_password: !config.password_hash.is_empty(),
        supported: status.supported,
        message: status.message,
        qualities: status.qualities,
        default_quality: config.default_quality,
        stations: config.stations,
        default_station_url: config.default_station_url,
    }))
}

#[utoipa::path(
    post,
    path = "/api/admin/remote-audio/tickets",
    tag = "admin-remote-audio",
    security(("bearer_auth" = [])),
    request_body = CreateAudioTicketParams,
    responses((status = 200, body = ApiResponse<AudioTicketRecord>))
)]
#[debug_handler]
pub async fn create_ticket(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    session: crate::controllers::admin::SessionExt,
    client: ClientInfo,
    Json(params): Json<CreateAudioTicketParams>,
) -> ApiResult<Response> {
    let user = authorize(&ctx, &auth, LISTEN_PERMISSION).await?;
    crate::controllers::admin::require_remote_reauth(&ctx, &session).await?;
    let key = params
        .quality
        .as_deref()
        .map(str::trim)
        .filter(|key| !key.is_empty())
        .unwrap_or(DEFAULT_QUALITY);
    let quality = audio_capture::quality(key)
        .ok_or_else(|| ApiError::bad_request(format!("不支持的音质：{key}")))?;
    let ticket = Uuid::new_v4().to_string();
    let expires_at = Utc::now() + Duration::seconds(TICKET_TTL_SECONDS);
    let mut store = ticket_store()
        .lock()
        .map_err(|_| ApiError::internal("failed to lock audio ticket store"))?;
    let now = Utc::now();
    store.retain(|_, ticket| ticket.expires_at > now);
    store.insert(
        ticket.clone(),
        AudioTicket {
            user_id: Some(user.id),
            is_public: false,
            quality,
            client,
            expires_at,
        },
    );
    drop(store);
    Ok(responses::ok(AudioTicketRecord {
        ticket,
        expires_at: expires_at.to_rfc3339(),
    }))
}

#[debug_handler]
pub async fn create_public_ticket(
    State(ctx): State<AppContext>,
    Path(slug): Path<String>,
    client: ClientInfo,
    Json(params): Json<CreatePublicAudioTicketParams>,
) -> ApiResult<Response> {
    let config = load_public_config(&ctx.db).await?;
    if !config.enabled || config.slug != normalize_public_slug(&slug)? {
        return Err(ApiError::not_found("公开收听页面不存在或尚未开放"));
    }
    if !config.password_hash.is_empty() {
        let password = params.password.unwrap_or_default();
        let password_hash = config.password_hash;
        let valid = tokio::task::spawn_blocking(move || {
            hash::verify_password(password.trim(), &password_hash)
        })
        .await
        .unwrap_or(false);
        if !valid {
            return Err(ApiError::forbidden("访问密码不正确").with_code("AUDIO_PASSWORD"));
        }
    }
    let key = params
        .quality
        .as_deref()
        .map(str::trim)
        .filter(|key| !key.is_empty())
        .unwrap_or(&config.default_quality);
    let quality = audio_capture::quality(key)
        .ok_or_else(|| ApiError::bad_request(format!("不支持的音质：{key}")))?;
    let ticket = Uuid::new_v4().to_string();
    let expires_at = Utc::now() + Duration::seconds(TICKET_TTL_SECONDS);
    let mut store = ticket_store()
        .lock()
        .map_err(|_| ApiError::internal("failed to lock audio ticket store"))?;
    let now = Utc::now();
    store.retain(|_, ticket| ticket.expires_at > now);
    store.insert(
        ticket.clone(),
        AudioTicket {
            user_id: None,
            is_public: true,
            quality,
            client,
            expires_at,
        },
    );
    drop(store);
    Ok(responses::ok(AudioTicketRecord {
        ticket,
        expires_at: expires_at.to_rfc3339(),
    }))
}

fn consume_ticket(ticket: &str) -> ApiResult<AudioTicket> {
    let now = Utc::now();
    let ticket = ticket_store()
        .lock()
        .map_err(|_| ApiError::internal("failed to lock audio ticket store"))?
        .remove(ticket)
        .filter(|ticket| ticket.expires_at > now)
        .ok_or_else(|| ApiError::unauthorized("invalid or expired audio ticket"))?;
    Ok(ticket)
}

#[debug_handler]
pub async fn listen(
    State(ctx): State<AppContext>,
    Path(ticket): Path<String>,
    ws: WebSocketUpgrade,
) -> ApiResult<Response> {
    let ticket = consume_ticket(&ticket)?;
    Ok(ws
        .on_upgrade(move |socket| handle_socket(ctx.db, socket, ticket))
        .into_response())
}

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum ServerMessage<'a> {
    Format {
        session_id: i32,
        sample_rate: u32,
        channels: u16,
        encoding: &'a str,
        chunk_ms: u32,
        device: &'a str,
    },
    Stats {
        bytes_sent: u64,
        audio_ms: u64,
        elapsed_ms: i64,
    },
    Error {
        message: &'a str,
    },
    Closed {
        reason: &'a str,
    },
}

async fn send_message(socket: &mut WebSocket, message: &ServerMessage<'_>) -> bool {
    let Ok(text) = serde_json::to_string(message) else {
        return false;
    };
    socket.send(Message::Text(text.into())).await.is_ok()
}

async fn handle_socket(db: DatabaseConnection, mut socket: WebSocket, ticket: AudioTicket) {
    let started_at = Utc::now();
    let capture = audio_capture::start(ticket.quality).await;
    let device = capture
        .as_ref()
        .map(|capture| capture.device.clone())
        .unwrap_or_default();
    let row = match insert_session(&db, &ticket, started_at, &capture, &device).await {
        Ok(row) => row,
        Err(error) => {
            tracing::warn!(%error, "failed to record remote audio session");
            let message = ServerMessage::Error {
                message: "failed to record the listening session",
            };
            let _ = send_message(&mut socket, &message).await;
            return;
        }
    };
    let mut capture = match capture {
        Ok(capture) => capture,
        Err(error) => {
            let _ = send_message(&mut socket, &ServerMessage::Error { message: &error }).await;
            let _ = socket.send(Message::Close(None)).await;
            return;
        }
    };

    let live = Arc::new(LiveAudio {
        id: row.id,
        user_id: ticket.user_id,
        is_public: ticket.is_public,
        quality: ticket.quality,
        device: device.clone(),
        started_at,
        bytes_sent: AtomicU64::new(0),
        audio_ms: AtomicU64::new(0),
        last_active: Mutex::new(started_at),
        close_reason: Mutex::new(None),
        stop: Notify::new(),
    });
    if let Ok(mut store) = live_store().lock() {
        store.insert(row.id, Arc::clone(&live));
    }
    let (reason, error) = stream(&db, &mut socket, &mut capture, &live, &device).await;
    drop(capture);
    if let Ok(mut store) = live_store().lock() {
        store.remove(&row.id);
    }
    // An admin or a disabled account ended it; the listener is told why.
    let reason = live
        .close_reason
        .lock()
        .ok()
        .and_then(|value| *value)
        .unwrap_or(reason);
    if matches!(reason, "admin" | "user_disabled") {
        let _ = send_message(&mut socket, &ServerMessage::Closed { reason }).await;
        let _ = socket.send(Message::Close(None)).await;
    }
    finish_session(&db, &live, reason, error).await;
}

/// The session row, `live` or (when capture did not start) `failed`.
async fn insert_session(
    db: &DatabaseConnection,
    ticket: &AudioTicket,
    started_at: DateTime<Utc>,
    capture: &Result<audio_capture::Capture, String>,
    device: &str,
) -> Result<remote_audio_sessions::Model, sea_orm::DbErr> {
    let failed = capture.as_ref().err();
    remote_audio_sessions::ActiveModel {
        quality: Set(ticket.quality.key.to_string()),
        sample_rate: Set(i32::try_from(ticket.quality.sample_rate).unwrap_or(i32::MAX)),
        channels: Set(i32::from(ticket.quality.channels)),
        bytes_sent: Set(0),
        audio_ms: Set(0),
        status: Set(if failed.is_some() { "failed" } else { "live" }.to_string()),
        close_reason: Set(failed.map(|_| "error".to_string())),
        error_message: Set(failed.cloned()),
        device: Set(Some(device.to_string()).filter(|device| !device.is_empty())),
        client_ip: Set(ticket.client.ip.clone()),
        user_agent: Set(ticket.client.user_agent.clone()),
        started_at: Set(started_at.into()),
        ended_at: Set(failed.map(|_| started_at.into())),
        user_id: Set(ticket.user_id),
        ..Default::default()
    }
    .insert(db)
    .await
}

async fn finish_session(
    db: &DatabaseConnection,
    live: &LiveAudio,
    reason: &str,
    error: Option<String>,
) {
    let ended_at = Utc::now();
    let update = remote_audio_sessions::ActiveModel {
        id: Set(live.id),
        bytes_sent: Set(counter(&live.bytes_sent)),
        audio_ms: Set(counter(&live.audio_ms)),
        status: Set("ended".to_string()),
        close_reason: Set(Some(reason.to_string())),
        error_message: Set(error),
        ended_at: Set(Some(ended_at.into())),
        updated_at: Set(ended_at.into()),
        ..Default::default()
    }
    .update(db)
    .await;
    if let Err(error) = update {
        tracing::warn!(%error, session_id = live.id, "failed to finish remote audio session");
    }
}

fn counter(value: &AtomicU64) -> i64 {
    i64::try_from(value.load(Ordering::SeqCst)).unwrap_or(i64::MAX)
}

/// Forwards audio until either side ends; returns the close reason and an
/// error, if any.
async fn stream(
    db: &DatabaseConnection,
    socket: &mut WebSocket,
    capture: &mut audio_capture::Capture,
    live: &LiveAudio,
    device: &str,
) -> (&'static str, Option<String>) {
    let format = ServerMessage::Format {
        session_id: live.id,
        sample_rate: live.quality.sample_rate,
        channels: live.quality.channels,
        encoding: "pcm_s16le",
        chunk_ms: CHUNK_MS,
        device,
    };
    if !send_message(socket, &format).await {
        return ("disconnected", None);
    }
    let mut stats = tokio::time::interval(STATS_INTERVAL);
    stats.tick().await;
    let mut ticks = 0_u32;
    loop {
        tokio::select! {
            chunk = capture.chunks.recv() => match chunk {
                Some(Chunk::Pcm(samples)) => {
                    let bytes: Vec<u8> = samples.iter().flat_map(|sample| sample.to_le_bytes()).collect();
                    let size = bytes.len() as u64;
                    if socket.send(Message::Binary(bytes.into())).await.is_err() {
                        return ("disconnected", None);
                    }
                    live.bytes_sent.fetch_add(size, Ordering::SeqCst);
                    live.audio_ms.fetch_add(u64::from(CHUNK_MS), Ordering::SeqCst);
                    if let Ok(mut last_active) = live.last_active.lock() {
                        *last_active = Utc::now();
                    }
                }
                Some(Chunk::Error(error)) => {
                    let _ = send_message(socket, &ServerMessage::Error { message: &error }).await;
                    return ("error", Some(error));
                }
                None => return ("error", Some("audio capture stopped".to_string())),
            },
            message = socket.recv() => match message {
                Some(Ok(Message::Close(_)) | Err(_)) | None => return ("client", None),
                Some(Ok(_)) => {}
            },
            _ = stats.tick() => {
                let message = ServerMessage::Stats {
                    bytes_sent: live.bytes_sent.load(Ordering::SeqCst),
                    audio_ms: live.audio_ms.load(Ordering::SeqCst),
                    elapsed_ms: (Utc::now() - live.started_at).num_milliseconds(),
                };
                if !send_message(socket, &message).await {
                    return ("disconnected", None);
                }
                ticks += 1;
                if ticks % FLUSH_EVERY_TICKS == 0 {
                    flush(db, live).await;
                }
            }
            () = live.stop.notified() => return ("admin", None),
        }
    }
}

async fn flush(db: &DatabaseConnection, live: &LiveAudio) {
    let _ = remote_audio_sessions::ActiveModel {
        id: Set(live.id),
        bytes_sent: Set(counter(&live.bytes_sent)),
        audio_ms: Set(counter(&live.audio_ms)),
        updated_at: Set(Utc::now().into()),
        ..Default::default()
    }
    .update(db)
    .await;
}

#[utoipa::path(
    get,
    path = "/api/admin/remote-audio/sessions",
    tag = "admin-remote-audio",
    security(("bearer_auth" = [])),
    params(AudioSessionQueryParams),
    responses((status = 200, body = ApiResponse<AudioSessionPage>))
)]
#[debug_handler]
pub async fn list_sessions(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Query(params): Query<AudioSessionQueryParams>,
) -> ApiResult<Response> {
    let actor = authorize(&ctx, &auth, LIST_PERMISSION).await?;
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(10).clamp(1, 100);
    let query = filtered_query(&ctx, &actor, &params).await?;

    let total = query.clone().count(&ctx.db).await?;
    let total_bytes = query
        .clone()
        .select_only()
        .expr(Expr::cust("COALESCE(SUM(bytes_sent), 0)::bigint"))
        .into_tuple::<i64>()
        .one(&ctx.db)
        .await?
        .unwrap_or(0);
    let rows = query
        .order_by_desc(remote_audio_sessions::Column::StartedAt)
        .order_by_desc(remote_audio_sessions::Column::Id)
        .paginate(&ctx.db, page_size)
        .fetch_page(page - 1)
        .await?;

    let user_ids: Vec<i32> = rows.iter().filter_map(|row| row.user_id).collect();
    let users: HashMap<i32, users::Model> = users::Entity::find()
        .filter(users::Column::Id.is_in(user_ids))
        .all(&ctx.db)
        .await?
        .into_iter()
        .map(|user| (user.id, user))
        .collect();
    let live: HashMap<i32, Arc<LiveAudio>> = live_store()
        .lock()
        .map(|store| store.clone())
        .unwrap_or_default();
    let now = Utc::now();
    let items = rows
        .into_iter()
        .map(|row| {
            let user = row.user_id.and_then(|id| users.get(&id));
            let current = live.get(&row.id);
            let started_at = row.started_at.with_timezone(&Utc);
            let ended_at = row.ended_at.map(|value| value.with_timezone(&Utc));
            AudioSessionRecord {
                id: row.id,
                user_id: row.user_id,
                user_name: user.map(|user| user.name.clone()),
                user_email: user.map(|user| user.email.clone()),
                quality: row.quality,
                sample_rate: row.sample_rate,
                channels: row.channels,
                bytes_sent: current.map_or(row.bytes_sent, |live| counter(&live.bytes_sent)),
                audio_ms: current.map_or(row.audio_ms, |live| counter(&live.audio_ms)),
                duration_ms: (ended_at.unwrap_or(now) - started_at).num_milliseconds(),
                status: row.status,
                close_reason: row.close_reason,
                error_message: row.error_message,
                device: row.device,
                client_ip: row.client_ip,
                user_agent: row.user_agent,
                started_at: started_at.to_rfc3339(),
                ended_at: ended_at.map(|value| value.to_rfc3339()),
            }
        })
        .collect();
    Ok(responses::ok(AudioSessionPage {
        items,
        page,
        page_size,
        total,
        total_bytes,
    }))
}

async fn filtered_query(
    ctx: &AppContext,
    actor: &users::Model,
    params: &AudioSessionQueryParams,
) -> ApiResult<Select<remote_audio_sessions::Entity>> {
    let mut query = remote_audio_sessions::Entity::find();
    if let Some(ids) = sessions::visible_user_ids(ctx, actor).await? {
        query = query.filter(
            remote_audio_sessions::Column::UserId
                .is_null()
                .or(remote_audio_sessions::Column::UserId.is_in(ids)),
        );
    }
    if let Some(user_id) = params.user_id {
        query = query.filter(remote_audio_sessions::Column::UserId.eq(user_id));
    }
    if let Some(status) = params
        .status
        .as_deref()
        .map(str::trim)
        .filter(|status| !status.is_empty())
    {
        query = query.filter(remote_audio_sessions::Column::Status.eq(status));
    }
    if let Some(keyword) = params
        .keyword
        .as_deref()
        .map(str::trim)
        .filter(|keyword| !keyword.is_empty())
    {
        let pattern = format!("%{keyword}%");
        let ids: Vec<i32> = users::Entity::find()
            .filter(
                users::Column::Name
                    .like(pattern.clone())
                    .or(users::Column::Email.like(pattern)),
            )
            .select_only()
            .column(users::Column::Id)
            .into_tuple()
            .all(&ctx.db)
            .await?;
        query = query.filter(remote_audio_sessions::Column::UserId.is_in(ids));
    }
    Ok(query)
}

/// Marks sessions a stopped server left open as ended (at their last save).
pub async fn finish_stale_sessions(db: &DatabaseConnection) {
    let result = remote_audio_sessions::Entity::update_many()
        .col_expr(remote_audio_sessions::Column::Status, Expr::value("ended"))
        .col_expr(
            remote_audio_sessions::Column::CloseReason,
            Expr::value("server_stopped"),
        )
        .col_expr(
            remote_audio_sessions::Column::EndedAt,
            Expr::col(remote_audio_sessions::Column::UpdatedAt).into(),
        )
        .filter(remote_audio_sessions::Column::Status.eq("live"))
        .exec(db)
        .await;
    if let Err(error) = result {
        tracing::warn!(%error, "failed to finish stale remote audio sessions");
    }
}

fn stop_where(predicate: impl Fn(&LiveAudio) -> bool, reason: &'static str) -> Vec<Arc<LiveAudio>> {
    let stopped: Vec<Arc<LiveAudio>> = live_store()
        .lock()
        .map(|store| {
            store
                .values()
                .filter(|live| predicate(live))
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    for live in &stopped {
        live.stop(reason);
    }
    stopped
}

/// Ends every listening session of a user (disabled or deleted account).
#[must_use = "returns how many sessions were closed"]
pub fn close_user_sessions(user_id: i32) -> usize {
    stop_where(|live| live.user_id == Some(user_id), "user_disabled").len()
}

/// Every user's live listening sessions, for the 在线会话 admin page.
#[must_use]
pub fn remote_sessions() -> Vec<RemoteSessionRecord> {
    live_store().lock().map_or_else(
        |_| Vec::new(),
        |store| store.values().map(|live| live.remote_record()).collect(),
    )
}

/// Ends any user's listening session.
#[must_use = "returns the closed session, if it existed"]
pub fn close_remote_session(id: &str) -> Option<RemoteSessionRecord> {
    let id: i32 = id.parse().ok()?;
    stop_where(|live| live.id == id, "admin")
        .first()
        .map(|live| live.remote_record())
}

#[cfg(test)]
mod tests {
    use super::{
        normalize_public_slug, normalize_public_stations, validate_public_text, PublicAudioConfig,
        PublicAudioStation,
    };

    #[test]
    fn station_urls_are_canonical_and_only_point_to_public_radio_pages() {
        let station = |url: &str| PublicAudioStation {
            name: "  Studio  ".into(),
            url: url.into(),
        };
        let urls = normalize_public_stations(vec![
            station(" https://Example.COM:443/radio/Studio_A/ "),
            station("http://[::1]:5150/radio/local"),
        ])
        .unwrap();
        assert_eq!(
            urls[0],
            PublicAudioStation {
                name: "Studio".into(),
                url: "https://example.com/radio/studio_a".into()
            }
        );
        assert_eq!(urls[1].url, "http://[::1]:5150/radio/local");
        for invalid in [
            "ftp://example.com/radio/live",
            "https://user:pass@example.com/radio/live",
            "https://example.com/admin",
            "https://example.com/radio/live/?password=secret",
            "https://example.com/radio/live/extra",
        ] {
            assert!(
                normalize_public_stations(vec![station(invalid)]).is_err(),
                "{invalid}"
            );
        }
        assert!(normalize_public_stations(vec![
            station("https://a.example/radio/live"),
            station("https://A.example:443/radio/LIVE/")
        ])
        .is_err());
    }

    #[test]
    fn public_audio_slug_is_normalized_and_rejects_paths() {
        assert_eq!(
            normalize_public_slug(" /My-Radio_2/ ").unwrap(),
            "my-radio_2"
        );
        assert!(normalize_public_slug("a").is_err());
        assert!(normalize_public_slug("radio/live").is_err());
        assert!(normalize_public_slug("中文电台").is_err());
    }

    #[test]
    fn public_audio_defaults_to_closed_and_without_password() {
        let config = PublicAudioConfig::default();
        let record = config.record();
        assert!(!record.enabled);
        assert!(!record.has_password);
        assert_eq!(record.public_path, "/radio/radio");
        assert!(validate_public_text("  Live now  ", "title", 80).is_ok());
        assert!(validate_public_text("", "title", 80).is_err());
    }
}
