use crate::{
    controllers::admin::authorize,
    errors::{ApiError, ApiResult},
    models::{
        _entities::{resource_visibility_rules as rules, roles},
        rbac,
        resource_visibility::Resource,
    },
    responses,
};
use axum::extract::Path;
use loco_rs::prelude::*;
use sea_orm::{sea_query::OnConflict, ColumnTrait, EntityTrait, QueryFilter, Set};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    Owner,
    Department,
    Tenant,
    Role,
}

impl Scope {
    fn key(&self) -> &'static str {
        match self {
            Self::Owner => "owner",
            Self::Department => "department",
            Self::Tenant => "tenant",
            Self::Role => "role",
        }
    }
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct Grant {
    pub resource: Resource,
    pub scope: Scope,
}

async fn authorize_role(
    ctx: &AppContext,
    auth: &auth::JWT,
    id: i32,
) -> ApiResult<crate::models::users::Model> {
    let actor = authorize(ctx, auth, "system:role:assign_data_scopes").await?;
    if !rbac::is_super_admin(&ctx.db, actor.id).await? {
        return Err(ApiError::forbidden("仅超级管理员可管理数据隔离规则"));
    }
    roles::Entity::find_by_id(id)
        .one(&ctx.db)
        .await?
        .ok_or_else(|| ApiError::not_found("角色不存在"))?;
    Ok(actor)
}

#[utoipa::path(get, path="/api/admin/roles/{id}/resource-visibility", tag="admin-data-scopes", security(("bearer_auth"=[])), params(("id" = i32, Path)), responses((status=200, description="按资源列出的只读范围")))]
pub async fn list(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Path(id): Path<i32>,
) -> ApiResult<Response> {
    authorize_role(&ctx, &auth, id).await?;
    let grants = rules::Entity::find()
        .filter(rules::Column::RoleId.eq(id))
        .all(&ctx.db)
        .await?;
    let result: std::collections::BTreeMap<_, _> = Resource::ALL
        .into_iter()
        .map(|resource| {
            let scope = grants
                .iter()
                .find(|rule| rule.resource == resource.key())
                .map_or("owner", |rule| rule.scope.as_str());
            (resource.key(), scope)
        })
        .collect();
    Ok(responses::ok(result))
}

#[utoipa::path(put, path="/api/admin/roles/{id}/resource-visibility", tag="admin-data-scopes", security(("bearer_auth"=[])), params(("id" = i32, Path)), request_body=Grant, responses((status=200, description="已保存")))]
pub async fn save(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Path(id): Path<i32>,
    Json(grant): Json<Grant>,
) -> ApiResult<Response> {
    let actor = authorize_role(&ctx, &auth, id).await?;
    rules::Entity::insert(rules::ActiveModel {
        role_id: Set(id),
        resource: Set(grant.resource.key().to_owned()),
        scope: Set(grant.scope.key().to_owned()),
    })
    .on_conflict(
        OnConflict::columns([rules::Column::RoleId, rules::Column::Resource])
            .update_column(rules::Column::Scope)
            .to_owned(),
    )
    .exec(&ctx.db)
    .await?;
    crate::models::admin_logs::record(
        &ctx.db,
        crate::models::admin_logs::LogInput {
            log_type: "operation",
            level: "info",
            module: "resource_visibility",
            action: "save",
            message: &format!(
                "角色 {id} 的 {} 可见范围设为 {}",
                grant.resource.key(),
                grant.scope.key()
            ),
            user_id: Some(actor.id),
            operator: Some(actor.email),
            method: Some("PUT"),
            path: Some(&format!("/api/admin/roles/{id}/resource-visibility")),
            status: Some(200),
            error_message: None,
        },
    )
    .await;
    Ok(responses::empty())
}
