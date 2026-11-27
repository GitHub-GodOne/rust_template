//! A station's persisted start time is its broadcast clock. No sound device,
//! decoder process or background download is needed to advance the schedule.
#![allow(clippy::missing_errors_doc)]

use std::collections::{HashMap, HashSet};

use axum::{
    extract::{Path, Query, State},
    http::{header, HeaderMap, HeaderValue},
};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use chrono::Utc;
use loco_rs::{auth::jwt::JWT, hash, prelude::*};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, Condition, EntityTrait, IntoActiveModel, PaginatorTrait,
    QueryFilter, QueryOrder, Set,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::{
    authorize,
    remote_audio::{self, LISTEN_PERMISSION, LIST_PERMISSION},
    storage_profiles, uploads,
};
use crate::{
    errors::{ApiError, ApiResult},
    models::{
        _entities::{
            music_radio_stations as stations, storage_buckets, storage_profiles as profiles,
            upload_files,
        },
        rbac::{self, EffectiveDataScope},
        users,
    },
    responses::{self, PageParams, PageResponse},
    services::storage,
};

const TOKEN_SECONDS: u64 = 900;
const MAX_TRACKS: usize = 100;
const MAX_TRACK_MS: u64 = 12 * 60 * 60 * 1000;
const AUDIO_TYPES: [(&str, &str); 8] = [
    ("mp3", "audio/mpeg"),
    ("m4a", "audio/mp4"),
    ("aac", "audio/aac"),
    ("wav", "audio/wav"),
    ("ogg", "audio/ogg"),
    ("opus", "audio/ogg"),
    ("flac", "audio/flac"),
    ("oga", "audio/ogg"),
];

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Track {
    pub id: i32,
    pub name: String,
    pub duration_ms: u64,
}

#[derive(Deserialize)]
pub struct SaveStation {
    slug: String,
    title: String,
    enabled: bool,
    password: Option<String>,
    clear_password: Option<bool>,
    tracks: Vec<Track>,
}

#[derive(Serialize)]
struct StationRecord {
    slug: String,
    title: String,
    enabled: bool,
    has_password: bool,
    tracks: Vec<Track>,
}

#[derive(Serialize)]
struct Material {
    id: i32,
    name: String,
    size_bytes: i64,
    updated_at: String,
}

#[derive(Serialize)]
struct MaterialBucket {
    id: i32,
    name: String,
    profile_id: i32,
    profile_name: String,
}

#[derive(Deserialize)]
pub struct MaterialParams {
    page: Option<u64>,
    page_size: Option<u64>,
    keyword: Option<String>,
    storage_bucket_id: Option<i32>,
    prefix: Option<String>,
    exact_prefix: Option<bool>,
}

#[derive(Serialize)]
struct PublicInfo {
    title: String,
    requires_password: bool,
}

#[derive(Deserialize)]
pub struct TuneParams {
    password: Option<String>,
}

#[derive(Deserialize)]
pub struct MediaQuery {
    token: String,
}

#[derive(Serialize)]
struct Broadcast {
    title: String,
    track: Track,
    offset_ms: u64,
    remaining_ms: u64,
    stream_path: String,
    token: String,
}

fn no_store(mut response: Response) -> Response {
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-store"),
    );
    response
}

fn playlist(row: &stations::Model) -> ApiResult<Vec<Track>> {
    serde_json::from_str(&row.playlist)
        .map_err(|_| ApiError::internal("invalid stored radio playlist"))
}

fn record(row: stations::Model) -> ApiResult<StationRecord> {
    let tracks = playlist(&row)?;
    Ok(StationRecord {
        slug: row.slug,
        title: row.title,
        enabled: row.enabled,
        has_password: !row.password_hash.is_empty(),
        tracks,
    })
}

async fn find(ctx: &AppContext, slug: String) -> ApiResult<stations::Model> {
    stations::Entity::find_by_id(remote_audio::normalize_public_slug(&slug)?)
        .one(&ctx.db)
        .await?
        .ok_or_else(|| ApiError::not_found("音乐电台不存在"))
}

async fn online(ctx: &AppContext, slug: String) -> ApiResult<stations::Model> {
    let row = find(ctx, slug).await?;
    if !row.enabled {
        return Err(ApiError::not_found("音乐电台未开播"));
    }
    Ok(row)
}

fn mime(file: &upload_files::Model) -> Option<&'static str> {
    let ext = file.extension.as_deref()?.to_ascii_lowercase();
    AUDIO_TYPES
        .iter()
        .find_map(|(extension, mime)| (*extension == ext).then_some(*mime))
}

fn eligible(file: &upload_files::Model) -> bool {
    file.status == "active"
        && file.visibility == "public"
        && file.size_bytes > 0
        && file.storage_bucket_id.is_some()
        && mime(file).is_some()
}

#[debug_handler]
pub async fn list(auth: auth::JWT, State(ctx): State<AppContext>) -> ApiResult<Response> {
    authorize(&ctx, &auth, LIST_PERMISSION).await?;
    let records = stations::Entity::find()
        .order_by_asc(stations::Column::Title)
        .all(&ctx.db)
        .await?
        .into_iter()
        .map(record)
        .collect::<ApiResult<Vec<_>>>()?;
    Ok(responses::ok(records))
}

#[debug_handler]
pub async fn material_locations(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
) -> ApiResult<Response> {
    let actor = authorize_materials(&ctx, &auth).await?;
    Ok(responses::ok(visible_material_buckets(&ctx, &actor).await?))
}

async fn authorize_materials(ctx: &AppContext, auth: &auth::JWT) -> ApiResult<users::Model> {
    authorize(ctx, auth, LISTEN_PERMISSION).await?;
    authorize(ctx, auth, "system:upload:list").await?;
    authorize(ctx, auth, "system:upload:download").await
}

async fn visible_material_buckets(
    ctx: &AppContext,
    actor: &users::Model,
) -> ApiResult<Vec<MaterialBucket>> {
    let scope = rbac::resolve_data_scope(&ctx.db, actor).await?;
    if !matches!(
        scope,
        EffectiveDataScope::All
            | EffectiveDataScope::Tenant { .. }
            | EffectiveDataScope::Department { .. }
    ) {
        return Ok(Vec::new());
    }
    let allowed_profiles = storage_profiles::apply_profile_scope(profiles::Entity::find(), &scope)
        .filter(profiles::Column::Enabled.eq(true))
        .all(&ctx.db)
        .await?
        .into_iter()
        .map(|profile| (profile.id, profile))
        .collect::<HashMap<_, _>>();
    if allowed_profiles.is_empty() {
        return Ok(Vec::new());
    }
    let buckets = storage_buckets::Entity::find()
        .filter(storage_buckets::Column::Enabled.eq(true))
        .filter(storage_buckets::Column::StorageProfileId.is_in(allowed_profiles.keys().copied()))
        .order_by_asc(storage_buckets::Column::StorageProfileId)
        .order_by_desc(storage_buckets::Column::IsDefault)
        .order_by_asc(storage_buckets::Column::Id)
        .all(&ctx.db)
        .await?;
    Ok(buckets
        .into_iter()
        .filter_map(|bucket| {
            let profile = allowed_profiles.get(&bucket.storage_profile_id)?;
            (bucket.tenant_id == profile.tenant_id).then(|| MaterialBucket {
                id: bucket.id,
                name: bucket.name,
                profile_id: profile.id,
                profile_name: profile.name.clone(),
            })
        })
        .collect())
}

#[debug_handler]
pub async fn materials(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Query(params): Query<MaterialParams>,
) -> ApiResult<Response> {
    let actor = authorize_materials(&ctx, &auth).await?;
    let paging = PageParams {
        page: params.page,
        page_size: params.page_size,
        keyword: params.keyword,
    };
    let (page, page_size) = (paging.page(), paging.page_size());
    let buckets = if let Some(id) = params.storage_bucket_id {
        let (profile, bucket) = storage_profiles::resolve_bucket(&ctx, &actor, Some(id)).await?;
        if profile.tenant_id != bucket.tenant_id {
            return Err(ApiError::forbidden("data scope denied"));
        }
        vec![id]
    } else {
        visible_material_buckets(&ctx, &actor)
            .await?
            .into_iter()
            .map(|bucket| bucket.id)
            .collect()
    };
    if buckets.is_empty() {
        return Ok(responses::ok(PageResponse::<Material> {
            items: Vec::new(),
            page,
            page_size,
            total: 0,
        }));
    }
    let mut query = upload_files::Entity::find()
        .filter(upload_files::Column::Status.eq("active"))
        .filter(upload_files::Column::Visibility.eq("public"))
        .filter(upload_files::Column::SizeBytes.gt(0))
        .filter(upload_files::Column::StorageBucketId.is_in(buckets))
        .filter(upload_files::Column::Extension.is_in(AUDIO_TYPES.map(|(extension, _)| extension)))
        .order_by_desc(upload_files::Column::Id);
    let exact_prefix = params.exact_prefix != Some(false);
    match storage::normalize_prefix(params.prefix.as_deref())? {
        Some(prefix) if exact_prefix => {
            query = query.filter(upload_files::Column::Prefix.eq(prefix))
        }
        Some(prefix) => query = query.filter(upload_files::Column::Prefix.starts_with(prefix)),
        None if params.exact_prefix == Some(true) => {
            query = query.filter(
                Condition::any()
                    .add(upload_files::Column::Prefix.is_null())
                    .add(upload_files::Column::Prefix.eq("")),
            )
        }
        None => {}
    }
    if let Some(keyword) = paging
        .keyword
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        query = query
            .filter(Condition::any().add(upload_files::Column::OriginalName.contains(keyword)));
    }
    let total = query.clone().count(&ctx.db).await?;
    let items = query
        .paginate(&ctx.db, page_size)
        .fetch_page(page - 1)
        .await?
        .into_iter()
        .map(|file| Material {
            id: file.id,
            name: file.original_name,
            size_bytes: file.size_bytes,
            updated_at: file.updated_at.to_rfc3339(),
        })
        .collect();
    Ok(responses::ok(PageResponse {
        items,
        page,
        page_size,
        total,
    }))
}

#[debug_handler]
pub async fn create(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Json(params): Json<SaveStation>,
) -> ApiResult<Response> {
    save(&auth, &ctx, None, params).await
}

#[debug_handler]
pub async fn update(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Path(slug): Path<String>,
    Json(params): Json<SaveStation>,
) -> ApiResult<Response> {
    save(&auth, &ctx, Some(slug), params).await
}

async fn save(
    auth: &auth::JWT,
    ctx: &AppContext,
    existing: Option<String>,
    params: SaveStation,
) -> ApiResult<Response> {
    let actor = authorize(ctx, auth, LISTEN_PERMISSION).await?;
    let slug = remote_audio::normalize_public_slug(&params.slug)?;
    let title = remote_audio::validate_public_text(&params.title, "电台名称", 80)?;
    let previous = if let Some(path) = existing {
        let row = find(ctx, path).await?;
        if row.slug != slug {
            return Err(ApiError::bad_request("创建后不能修改音乐电台地址"));
        }
        Some(row)
    } else {
        if stations::Entity::find_by_id(&slug)
            .one(&ctx.db)
            .await?
            .is_some()
        {
            return Err(ApiError::bad_request("音乐电台地址已存在"));
        }
        None
    };
    let previous_tracks = previous
        .as_ref()
        .map(playlist)
        .transpose()?
        .unwrap_or_default();
    let unchanged = previous_tracks
        .iter()
        .map(|track| (track.id, track.duration_ms))
        .eq(params
            .tracks
            .iter()
            .map(|track| (track.id, track.duration_ms)));
    let tracks = if unchanged {
        previous_tracks
    } else {
        authorize(ctx, auth, "system:upload:list").await?;
        authorize(ctx, auth, "system:upload:download").await?;
        validate_tracks(ctx, &actor, params.tracks).await?
    };
    if params.enabled && tracks.is_empty() {
        return Err(ApiError::bad_request("请先添加至少一首音乐"));
    }
    let previous_hash = previous
        .as_ref()
        .map_or("", |row| row.password_hash.as_str());
    let password = params
        .password
        .as_deref()
        .map(str::trim)
        .filter(|x| !x.is_empty());
    let password_hash = if params.clear_password.unwrap_or(false) {
        String::new()
    } else if let Some(password) = password {
        if password.chars().count() > 128 {
            return Err(ApiError::bad_request("访问密码不能超过 128 个字符"));
        }
        let password = password.to_owned();
        tokio::task::spawn_blocking(move || hash::hash_password(&password))
            .await
            .map_err(|_| ApiError::internal("生成访问密码失败"))?
            .map_err(|_| ApiError::internal("生成访问密码失败"))?
    } else {
        previous_hash.to_owned()
    };
    let keep_clock = unchanged
        && previous
            .as_ref()
            .is_some_and(|row| row.enabled == params.enabled);
    let keep_token = keep_clock && password_hash == previous_hash;
    let started_ms = previous
        .as_ref()
        .filter(|_| keep_clock)
        .map_or_else(|| Utc::now().timestamp_millis(), |row| row.started_ms);
    let revision = previous
        .as_ref()
        .filter(|_| keep_token)
        .map_or_else(|| Uuid::new_v4().to_string(), |row| row.revision.clone());
    let is_new = previous.is_none();
    let mut model = previous.map_or_else(Default::default, IntoActiveModel::into_active_model);
    if is_new {
        model.slug = Set(slug);
    }
    model.title = Set(title);
    model.enabled = Set(params.enabled);
    model.password_hash = Set(password_hash);
    model.playlist = Set(serde_json::to_string(&tracks)
        .map_err(|_| ApiError::internal("failed to store radio playlist"))?);
    model.started_ms = Set(started_ms);
    model.revision = Set(revision);
    let saved = if is_new {
        model.insert(&ctx.db).await?
    } else {
        model.update(&ctx.db).await?
    };
    Ok(responses::ok(record(saved)?))
}

async fn validate_tracks(
    ctx: &AppContext,
    actor: &users::Model,
    tracks: Vec<Track>,
) -> ApiResult<Vec<Track>> {
    if tracks.len() > MAX_TRACKS {
        return Err(ApiError::bad_request("每个电台最多添加 100 首音乐"));
    }
    let mut ids = HashSet::new();
    for track in &tracks {
        if !(1000..=MAX_TRACK_MS).contains(&track.duration_ms) || !ids.insert(track.id) {
            return Err(ApiError::bad_request("曲目重复或时长无效"));
        }
    }
    let files = upload_files::Entity::find()
        .filter(upload_files::Column::Id.is_in(ids))
        .all(&ctx.db)
        .await?
        .into_iter()
        .map(|file| (file.id, file))
        .collect::<HashMap<_, _>>();
    let mut validated = Vec::with_capacity(tracks.len());
    let mut checked_storage = HashSet::new();
    for track in tracks {
        let file = files
            .get(&track.id)
            .filter(|file| eligible(file))
            .ok_or_else(|| ApiError::bad_request("只能添加有效的公开音频素材"))?;
        if checked_storage.insert((file.storage_bucket_id, file.storage_profile_id)) {
            uploads::validate_radio_material(ctx, actor, file).await?;
        }
        validated.push(Track {
            name: file.original_name.clone(),
            ..track
        });
    }
    Ok(validated)
}

#[debug_handler]
pub async fn remove(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Path(slug): Path<String>,
) -> ApiResult<Response> {
    authorize(&ctx, &auth, LISTEN_PERMISSION).await?;
    find(&ctx, slug).await?.delete(&ctx.db).await?;
    Ok(responses::empty())
}

#[debug_handler]
pub async fn info(State(ctx): State<AppContext>, Path(slug): Path<String>) -> ApiResult<Response> {
    let row = online(&ctx, slug).await?;
    Ok(no_store(responses::ok(PublicInfo {
        title: row.title,
        requires_password: !row.password_hash.is_empty(),
    })))
}

fn signer(ctx: &AppContext) -> ApiResult<JWT> {
    let config = ctx
        .config
        .get_jwt_config()
        .map_err(|_| ApiError::internal("music radio signing unavailable"))?;
    let mut key = Sha256::new();
    key.update(b"gpt-images/music-radio/v1\0");
    key.update(config.secret.as_bytes());
    Ok(JWT::new(&STANDARD.encode(key.finalize())))
}

fn validate_token(ctx: &AppContext, row: &stations::Model, token: &str) -> ApiResult<()> {
    if token.len() > 2048 {
        return Err(ApiError::unauthorized("音乐电台会话已过期"));
    }
    let valid = signer(ctx)?.validate(token).is_ok_and(|data| {
        data.claims.pid == format!("music-radio:{}", row.slug)
            && data
                .claims
                .claims
                .get("music_radio_revision")
                .and_then(serde_json::Value::as_str)
                == Some(row.revision.as_str())
    });
    if !valid {
        return Err(ApiError::unauthorized("音乐电台会话已过期"));
    }
    Ok(())
}

#[debug_handler]
pub async fn tune(
    State(ctx): State<AppContext>,
    Path(slug): Path<String>,
    Json(params): Json<TuneParams>,
) -> ApiResult<Response> {
    let row = online(&ctx, slug).await?;
    if !row.password_hash.is_empty() {
        let password = params.password.unwrap_or_default();
        let password_hash = row.password_hash.clone();
        if password.chars().count() > 128
            || !tokio::task::spawn_blocking(move || {
                hash::verify_password(password.trim(), &password_hash)
            })
            .await
            .unwrap_or(false)
        {
            return Err(ApiError::forbidden("访问密码不正确").with_code("AUDIO_PASSWORD"));
        }
    }
    broadcast(&ctx, row).await
}

#[debug_handler]
pub async fn now(
    State(ctx): State<AppContext>,
    Path(slug): Path<String>,
    Query(params): Query<MediaQuery>,
) -> ApiResult<Response> {
    let row = online(&ctx, slug).await?;
    validate_token(&ctx, &row, &params.token)?;
    broadcast(&ctx, row).await
}

async fn broadcast(ctx: &AppContext, row: stations::Model) -> ApiResult<Response> {
    let tracks = playlist(&row)?;
    let available = upload_files::Entity::find()
        .filter(upload_files::Column::Id.is_in(tracks.iter().map(|t| t.id)))
        .all(&ctx.db)
        .await?
        .into_iter()
        .filter(eligible)
        .map(|file| file.id)
        .collect::<HashSet<_>>();
    let tracks = tracks
        .into_iter()
        .filter(|track| available.contains(&track.id))
        .collect::<Vec<_>>();
    let (track, offset_ms) = position(&tracks, row.started_ms, Utc::now().timestamp_millis())
        .ok_or_else(|| ApiError::not_found("电台没有可播放的音乐"))?;
    let token = signer(ctx)?
        .generate_token(
            TOKEN_SECONDS,
            format!("music-radio:{}", row.slug),
            serde_json::Map::from_iter([(
                "music_radio_revision".to_owned(),
                serde_json::Value::String(row.revision),
            )]),
        )
        .map_err(|_| ApiError::internal("failed to sign music radio token"))?;
    Ok(no_store(responses::ok(Broadcast {
        title: row.title,
        track: track.clone(),
        offset_ms,
        remaining_ms: track.duration_ms - offset_ms,
        stream_path: format!(
            "/api/public/remote-audio/music/{}/media/{}",
            row.slug, track.id
        ),
        token,
    })))
}

fn position(tracks: &[Track], started_ms: i64, now_ms: i64) -> Option<(&Track, u64)> {
    let total = tracks
        .iter()
        .try_fold(0_u64, |sum, track| sum.checked_add(track.duration_ms))?;
    if total == 0 {
        return None;
    }
    let elapsed = u64::try_from(now_ms.saturating_sub(started_ms).max(0)).ok()?;
    let mut offset = elapsed % total;
    for track in tracks {
        if offset < track.duration_ms {
            return Some((track, offset));
        }
        offset -= track.duration_ms;
    }
    None
}

#[debug_handler]
pub async fn media(
    State(ctx): State<AppContext>,
    headers: HeaderMap,
    Path((slug, id)): Path<(String, i32)>,
    Query(params): Query<MediaQuery>,
) -> ApiResult<Response> {
    let row = online(&ctx, slug).await?;
    validate_token(&ctx, &row, &params.token)?;
    if !playlist(&row)?.iter().any(|track| track.id == id) {
        return Err(ApiError::not_found("音乐不在电台列表中"));
    }
    let file = upload_files::Entity::find_by_id(id)
        .one(&ctx.db)
        .await?
        .filter(eligible)
        .ok_or_else(|| ApiError::not_found("音乐素材不可用"))?;
    let content_type = mime(&file).ok_or_else(|| ApiError::not_found("音乐素材不可用"))?;
    uploads::radio_material_response(&ctx, &headers, &file, content_type).await
}

#[cfg(test)]
mod tests {
    use super::{position, Track};

    #[test]
    fn a_late_listener_joins_the_current_song_and_the_playlist_wraps() {
        let tracks = [
            Track {
                id: 1,
                name: "One".into(),
                duration_ms: 4000,
            },
            Track {
                id: 2,
                name: "Two".into(),
                duration_ms: 2000,
            },
        ];
        let get = |now| position(&tracks, 1000, now).map(|(track, offset)| (track.id, offset));
        assert_eq!(get(0), Some((1, 0)));
        assert_eq!(get(3500), Some((1, 2500)));
        assert_eq!(get(5000), Some((2, 0)));
        assert_eq!(get(6800), Some((2, 1800)));
        assert_eq!(get(7250), Some((1, 250)));
        assert!(position(&[], 0, 1000).is_none());
    }
}
