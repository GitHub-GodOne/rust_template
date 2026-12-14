use super::_entities::user_preferences;
use sea_orm::{
    sea_query::OnConflict, ColumnTrait, DatabaseConnection, DbErr, EntityTrait, QueryFilter, Set,
};
use serde::{Deserialize, Serialize};

pub const LANGUAGE_KEY: &str = "language";

#[derive(Clone, Copy, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub enum Locale {
    #[serde(rename = "zh-CN")]
    Chinese,
    #[serde(rename = "en-US")]
    English,
}

#[derive(Deserialize, Serialize)]
pub struct LanguagePreference {
    pub locale: Locale,
}

pub async fn find(
    db: &DatabaseConnection,
    user_id: i32,
    key: &str,
) -> Result<Option<user_preferences::Model>, DbErr> {
    user_preferences::Entity::find()
        .filter(user_preferences::Column::UserId.eq(user_id))
        .filter(user_preferences::Column::PrefKey.eq(key))
        .one(db)
        .await
}

pub async fn language(db: &DatabaseConnection, user_id: i32) -> Result<Option<Locale>, DbErr> {
    Ok(find(db, user_id, LANGUAGE_KEY)
        .await?
        .and_then(|row| serde_json::from_str::<LanguagePreference>(&row.value).ok())
        .map(|pref| pref.locale))
}

pub async fn save(
    db: &DatabaseConnection,
    user_id: i32,
    key: &str,
    value: String,
) -> Result<user_preferences::Model, DbErr> {
    user_preferences::Entity::insert(user_preferences::ActiveModel {
        user_id: Set(user_id),
        pref_key: Set(key.to_owned()),
        value: Set(value),
        updated_at: Set(chrono::Utc::now().into()),
        ..Default::default()
    })
    .on_conflict(
        OnConflict::columns([
            user_preferences::Column::UserId,
            user_preferences::Column::PrefKey,
        ])
        .update_columns([
            user_preferences::Column::Value,
            user_preferences::Column::UpdatedAt,
        ])
        .to_owned(),
    )
    .exec_with_returning(db)
    .await
}
