use super::*;
use crate::models::system_settings;
use axum::{
    extract::{ConnectInfo, Query},
    http::{header, HeaderMap, HeaderValue},
    Extension,
};
use ports::Bound;
use serde_json::json;
use std::{
    collections::HashMap,
    net::{IpAddr, SocketAddr},
    time::{Duration, Instant},
};
use uuid::Uuid;

const LIFETIME: Duration = Duration::from_secs(6 * 3600);
static VERIFIERS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(4);
type Peer = Option<Extension<ConnectInfo<SocketAddr>>>;

#[derive(Clone)]
pub(super) struct Guest {
    space: i32,
    revision: i32,
    pub(super) id: i32,
    name: String,
    expires: Instant,
    last_sent: Option<Instant>,
}

#[derive(Default)]
pub(super) struct Guests {
    sessions: HashMap<Uuid, Guest>,
    attempts: HashMap<(i32, Option<IpAddr>), (Instant, u32)>,
}

impl ports::Runtime {
    pub(super) fn revoke(&self, id: i32) {
        let mut guests = self.guests.lock().unwrap_or_else(|e| e.into_inner());
        guests.sessions.retain(|_, g| g.space != id);
        guests.attempts.retain(|(space, _), _| *space != id);
    }
}

fn busy() -> ApiError {
    ApiError::bad_request("请求过于频繁，请稍后重试")
}
fn expired() -> ApiError {
    ApiError::unauthorized("请重新进入该页面")
}

impl Guests {
    fn throttle(&mut self, space: i32, peer: Option<IpAddr>, max: u32) -> ApiResult<()> {
        let now = Instant::now();
        self.attempts.retain(|_, (end, _)| *end > now);
        self.sessions.retain(|_, g| g.expires > now);
        if self.attempts.len() >= 10000 || self.sessions.len() >= 20000 {
            return Err(busy());
        }
        let (_, count) = self
            .attempts
            .entry((space, peer))
            .or_insert((now + Duration::from_secs(60), 0));
        if *count >= max {
            return Err(busy());
        }
        *count += 1;
        Ok(())
    }

    fn get(&mut self, key: Uuid, space: &Space, sending: bool) -> ApiResult<Guest> {
        let g = self
            .sessions
            .get_mut(&key)
            .filter(|g| {
                g.space == space.id && g.revision == space.revision && g.expires > Instant::now()
            })
            .ok_or_else(expired)?;
        if sending {
            if g.last_sent
                .is_some_and(|t| t.elapsed() < Duration::from_millis(400))
            {
                return Err(busy());
            }
            g.last_sent = Some(Instant::now());
        }
        Ok(g.clone())
    }
}

pub(super) async fn resolve(
    ctx: &AppContext,
    slug: &str,
    bound: Option<Extension<Bound>>,
) -> ApiResult<Space> {
    let row = sqlx::query_as::<_, Space>("SELECT * FROM public_spaces WHERE enabled AND slug=$1")
        .bind(slug)
        .fetch_optional(pool(ctx)?)
        .await
        .map_err(db_error)?
        .ok_or_else(missing)?;
    let allowed = bound.map_or(row.on_main, |Extension(b)| {
        row.id == b.id && row.port == Some(b.port)
    });
    if !allowed {
        return Err(missing());
    }
    Ok(row)
}

pub(super) fn current(
    ctx: &AppContext,
    space: &Space,
    headers: &HeaderMap,
    sending: bool,
) -> ApiResult<Guest> {
    let key = headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|h| h.to_str().ok())
        .flat_map(|s| s.split(';'))
        .find_map(|c| c.trim().strip_prefix("public_guest="))
        .and_then(|s| Uuid::parse_str(s).ok())
        .ok_or_else(expired)?;
    let state = ports::runtime(ctx)?;
    let mut guests = state.guests.lock().unwrap_or_else(|e| e.into_inner());
    guests.get(key, space, sending)
}

pub(super) fn private(mut res: Response) -> Response {
    res.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-store"),
    );
    res.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    res
}

async fn describe(ctx: &AppContext, row: &Space, guest: Option<Guest>) -> ApiResult<Response> {
    let limit = if row.kind == "chat" {
        system_settings::im_limit(&ctx.db).await?
    } else {
        0
    };
    Ok(private(responses::ok(
        json!({"id":row.id,"name":row.name,"kind":row.kind,
        "protected":row.password_hash.is_some(),"max_message_chars":limit,
        "permissions":row.permissions,"viewer":guest.map(|g|json!({"id":g.id,"name":g.name}))}),
    )))
}

#[utoipa::path(
    get,
    path = "/public/spaces/{slug}",
    tag = "public-spaces",
    params(("slug"=String, Path)),
    responses((status = 200, description = "读取当前入口和访客状态，独立端口只能访问所绑定的入口"))
)]
pub async fn info(
    State(ctx): State<AppContext>,
    bound: Option<Extension<Bound>>,
    Path(slug): Path<String>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let row = resolve(&ctx, &slug, bound).await?;
    let guest = current(&ctx, &row, &headers, false).ok();
    describe(&ctx, &row, guest).await
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct Entry {
    /// Optional signed invitation for this space and revision.
    access: Option<String>,
    password: Option<String>,
    nickname: Option<String>,
}

#[utoipa::path(
    post,
    path = "/public/spaces/{slug}",
    tag = "public-spaces",
    params(("slug"=String, Path)),
    request_body = Entry,
    responses((status = 200, description = "验证可选密码并签发仅用于该入口的 HttpOnly 访客 Cookie，有效期 6 小时"),(status = 401, description = "密码错误"))
)]
pub async fn enter(
    State(ctx): State<AppContext>,
    bound: Option<Extension<Bound>>,
    peer: Peer,
    Path(slug): Path<String>,
    Json(entry): Json<Entry>,
) -> ApiResult<Response> {
    let row = resolve(&ctx, &slug, bound).await?;
    let state = ports::runtime(&ctx)?;
    let ip = peer.map(|Extension(ConnectInfo(addr))| addr.ip());
    state
        .guests
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .throttle(
            row.id,
            ip,
            if row.password_hash.is_some() { 12 } else { 60 },
        )?;
    if let Some(grant) = entry.access {
        if !invitation_for(&ctx, &row)?.accepts(&grant) {
            return Err(ApiError::unauthorized("直达链接已失效，请输入访问密码"));
        }
    } else if let Some(hash) = row.password_hash.clone() {
        let password = entry.password.unwrap_or_default();
        if password.len() > 512 || password.is_empty() {
            return Err(ApiError::unauthorized("访问密码错误"));
        }
        let permit = VERIFIERS.try_acquire().map_err(|_| busy())?;
        let valid = tokio::task::spawn_blocking(move || {
            let _permit = permit;
            hash::verify_password(&password, &hash)
        })
        .await
        .map_err(|_| busy())?;
        if !valid {
            return Err(ApiError::unauthorized("访问密码错误"));
        }
    }
    let key = Uuid::new_v4();
    let id = (Uuid::new_v4().as_u128() % (i32::MAX as u128)) as i32 + 1;
    let name = entry
        .nickname
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map_or_else(|| format!("访客{:05}", id % 100000), str::to_owned);
    if name.chars().count() > 24 || name.chars().any(char::is_control) {
        return Err(ApiError::bad_request("昵称最多 24 个字符"));
    }
    let guest = Guest {
        space: row.id,
        revision: row.revision,
        id,
        name,
        expires: Instant::now() + LIFETIME,
        last_sent: None,
    };
    let mut response = describe(&ctx, &row, Some(guest.clone())).await?;
    let cookie = format!(
        "public_guest={key}; Path=/public/spaces/{slug}; Max-Age={}; HttpOnly; SameSite=Strict",
        LIFETIME.as_secs()
    );
    response.headers_mut().insert(
        header::SET_COOKIE,
        HeaderValue::from_str(&cookie).map_err(|_| missing())?,
    );
    state
        .guests
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .sessions
        .insert(key, guest);
    Ok(response)
}

#[derive(Serialize, sqlx::FromRow)]
struct Message {
    id: i32,
    sender_id: i32,
    sender_name: String,
    content: String,
    kind: String,
    file_name: Option<String>,
    size_bytes: Option<i64>,
    created_at: chrono::DateTime<chrono::Utc>,
}
#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in=Query)]
pub struct Cursor {
    after: Option<i32>,
    before: Option<i32>,
}
#[derive(Deserialize, utoipa::ToSchema)]
pub struct NewMessage {
    content: String,
}

#[utoipa::path(
    get,
    path = "/public/spaces/{slug}/messages",
    tag = "public-spaces",
    params(("slug"=String, Path),Cursor),
    responses((status = 200, description = "凭访客 Cookie 查看本群最近 60 条消息，after 增量获取，before 向前翻页"))
)]
pub async fn messages(
    State(ctx): State<AppContext>,
    bound: Option<Extension<Bound>>,
    Path(slug): Path<String>,
    headers: HeaderMap,
    Query(cursor): Query<Cursor>,
) -> ApiResult<Response> {
    let row = resolve(&ctx, &slug, bound).await?;
    if row.kind != "chat" {
        return Err(missing());
    }
    current(&ctx, &row, &headers, false)?;
    let query = if cursor.after.is_some() {
        "SELECT * FROM public_space_messages WHERE space_id=$1 AND id>$2 ORDER BY id LIMIT 60"
    } else {
        "SELECT * FROM public_space_messages WHERE space_id=$1 AND ($2::int IS NULL OR id<$2) ORDER BY id DESC LIMIT 60"
    };
    let mut messages = sqlx::query_as::<_, Message>(query)
        .bind(row.id)
        .bind(cursor.after.or(cursor.before))
        .fetch_all(pool(&ctx)?)
        .await
        .map_err(db_error)?;
    if cursor.after.is_none() {
        messages.reverse();
    }
    Ok(private(responses::ok(messages)))
}

#[utoipa::path(
    post,
    path = "/public/spaces/{slug}/messages",
    tag = "public-spaces",
    params(("slug"=String, Path)),
    request_body = NewMessage,
    responses((status = 200, description = "以访客身份发言，沿用在线聊天的字数限制"))
)]
pub async fn send(
    State(ctx): State<AppContext>,
    bound: Option<Extension<Bound>>,
    Path(slug): Path<String>,
    headers: HeaderMap,
    Json(data): Json<NewMessage>,
) -> ApiResult<Response> {
    let row = resolve(&ctx, &slug, bound).await?;
    if row.kind != "chat" {
        return Err(missing());
    }
    let guest = current(&ctx, &row, &headers, true)?;
    let text = data.content.trim();
    if text.is_empty()
        || text.contains('\0')
        || text.chars().count() > system_settings::im_limit(&ctx.db).await?
    {
        return Err(ApiError::bad_request("消息为空或已超出字数限制"));
    }
    publish(&ctx, &row, guest, text, None).await
}

pub(super) async fn publish(
    ctx: &AppContext,
    row: &Space,
    guest: Guest,
    text: &str,
    attachment: Option<(&str, Vec<u8>)>,
) -> ApiResult<Response> {
    let kind = match &attachment {
        None => "text",
        Some((mime, _)) if mime.starts_with("image/") => "image",
        Some(_) => "file",
    };
    // Serialize writes per room so a polling cursor cannot skip a later commit with a smaller id.
    let mut tx = pool(ctx)?.begin().await.map_err(db_error)?;
    sqlx::query("SELECT id FROM public_spaces WHERE id=$1 AND enabled AND revision=$2 FOR UPDATE")
        .bind(row.id)
        .bind(row.revision)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db_error)?
        .ok_or_else(missing)?;
    let message = sqlx::query_as::<_, Message>(
        "INSERT INTO public_space_messages(space_id, sender_id, sender_name, content, kind, file_name, size_bytes)
         VALUES ($1,$2,$3,$4,$5,$6,$7) RETURNING *",
    )
    .bind(row.id)
    .bind(guest.id)
    .bind(guest.name)
    .bind(text)
    .bind(kind)
    .bind(attachment.as_ref().map(|_| text))
    .bind(attachment.as_ref().map(|(_,bytes)| bytes.len() as i64))
    .fetch_one(&mut *tx)
    .await
    .map_err(db_error)?;
    if let Some((mime, bytes)) = attachment {
        sqlx::query(
            "INSERT INTO public_space_attachments(message_id, media_type, body) VALUES ($1,$2,$3)",
        )
        .bind(message.id)
        .bind(mime)
        .bind(bytes)
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
    }
    tx.commit().await.map_err(db_error)?;
    Ok(private(responses::ok(message)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guest_is_scoped_to_a_single_grant_and_revision() {
        let mut space = Space {
            id: 1,
            revision: 2,
            name: "A".into(),
            slug: "a".into(),
            kind: "chat".into(),
            target: String::new(),
            fingerprint: String::new(),
            password_hash: None,
            on_main: true,
            port: None,
            permissions: Permissions::default(),
            include_private: false,
            enabled: true,
        };
        let key = Uuid::new_v4();
        let mut guests = Guests::default();
        guests.sessions.insert(
            key,
            Guest {
                id: 5,
                space: 1,
                revision: 2,
                name: "Guest".into(),
                expires: Instant::now() + LIFETIME,
                last_sent: None,
            },
        );
        assert!(guests.get(key, &space, false).is_ok());
        space.id = 2;
        assert!(guests.get(key, &space, false).is_err());
        space.id = 1;
        space.revision = 3;
        assert!(guests.get(key, &space, false).is_err());
        space.revision = 2;
        guests.sessions.get_mut(&key).unwrap().expires = Instant::now();
        assert!(guests.get(key, &space, false).is_err());
    }

    #[test]
    fn attempt_limit_is_isolated_per_group() {
        let mut guests = Guests::default();
        assert!(guests.throttle(1, None, 1).is_ok());
        assert!(guests.throttle(1, None, 1).is_err());
        assert!(guests.throttle(2, None, 1).is_ok());
    }
}
