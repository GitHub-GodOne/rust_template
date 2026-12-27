//! Meter accepted top-level Claurst tasks. One row per account, rolled over
//! on the first task of each server-local day. No browser counters or timers.
use super::{preferences, ApiError, ApiResult, AppContext};
use crate::models::_entities::claurst_preferences as store;
use chrono::Local;
use sea_orm::{
    sea_query::OnConflict, ColumnTrait, EntityTrait, QueryFilter, QuerySelect, Set,
    TransactionTrait,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const PREFIX: &str = "tasks:";
#[derive(Clone, Default, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(default)]
pub struct Policy {
    pub daily_limit: Option<u32>,
    pub users: BTreeMap<String, u32>,
}

impl Policy {
    pub(super) fn validate(&self) -> ApiResult<()> {
        if self.users.keys().any(|id| {
            id.parse::<i32>()
                .map_or(true, |n| n <= 0 || n.to_string() != *id)
        }) {
            return Err(ApiError::bad_request("无效的额度账号"));
        }
        Ok(())
    }
    fn limit(&self, user: i32) -> Option<u32> {
        self.users
            .get(&user.to_string())
            .copied()
            .or(self.daily_limit)
    }
}

#[derive(Serialize, Deserialize)]
struct Counter {
    day: String,
    used: u32,
}

#[derive(Serialize)]
pub(super) struct Usage {
    used: u32,
    limit: Option<u32>,
}

fn today() -> String {
    Local::now().date_naive().to_string()
}
fn parse(value: &str, day: &str) -> ApiResult<u32> {
    let counter: Counter =
        serde_json::from_str(value).map_err(|_| ApiError::internal("Claurst 用量记录无效"))?;
    Ok(if counter.day == day { counter.used } else { 0 })
}

pub(super) async fn counts(ctx: &AppContext) -> ApiResult<BTreeMap<String, u32>> {
    let day = today();
    let mut totals = BTreeMap::new();
    for row in store::Entity::find()
        .filter(store::Column::Id.starts_with(PREFIX))
        .all(&ctx.db)
        .await?
    {
        if let Some(uid) = row.id.strip_prefix(PREFIX) {
            let used = parse(&row.value, &day)?;
            if used > 0 {
                totals.insert(uid.to_owned(), used);
            }
        }
    }
    Ok(totals)
}

pub(super) async fn current(ctx: &AppContext, user: i32, policy: &Policy) -> ApiResult<Usage> {
    let row = store::Entity::find_by_id(format!("{PREFIX}{user}"))
        .one(&ctx.db)
        .await?;
    let used = row
        .map(|v| parse(&v.value, &today()))
        .transpose()?
        .unwrap_or_default();
    Ok(Usage {
        used,
        limit: policy.limit(user),
    })
}

/// A row lock serializes requests from different processes, including the bot.
pub(super) async fn reserve(ctx: &AppContext, user: i32) -> ApiResult<Option<Usage>> {
    let id = format!("{PREFIX}{user}");
    let db = ctx.db.begin().await?;
    store::Entity::insert(store::ActiveModel {
        id: Set(id.clone()),
        value: Set(r#"{"day":"","used":0}"#.into()),
    })
    .on_conflict(
        OnConflict::column(store::Column::Id)
            .do_nothing()
            .to_owned(),
    )
    .exec_without_returning(&db)
    .await?;
    let row = store::Entity::find_by_id(id.clone())
        .lock_exclusive()
        .one(&db)
        .await?
        .ok_or_else(|| ApiError::internal("读取用量失败"))?;
    let day = today();
    let used = parse(&row.value, &day)?;
    let config = preferences::load(&db).await?;
    let limit = config.quota.unwrap_or_default().limit(user);
    if limit.is_some_and(|cap| used >= cap) {
        db.rollback().await?;
        return Ok(None);
    }
    let used = used.saturating_add(1);
    let value = serde_json::to_string(&Counter { day, used })
        .map_err(|_| ApiError::internal("更新用量失败"))?;
    store::Entity::update(store::ActiveModel {
        id: Set(id),
        value: Set(value),
    })
    .exec(&db)
    .await?;
    db.commit().await?;
    Ok(Some(Usage { used, limit }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn limits_and_rollover() {
        let mut policy = Policy::default();
        assert_eq!(policy.limit(12), None);
        policy.daily_limit = Some(5);
        policy.users.insert("12".into(), 0);
        assert_eq!(policy.limit(12), Some(0));
        assert_eq!(policy.limit(13), Some(5));
        let value = r#"{"day":"2026-01-02","used":4}"#;
        assert_eq!(parse(value, "2026-01-02").unwrap(), 4);
        assert_eq!(parse(value, "2026-01-03").unwrap(), 0);
        assert!(parse("broken", "2026-01-03").is_err());
    }
}
