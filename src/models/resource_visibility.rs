//! Read grants for user-owned resources. Writes and credentials always require ownership.
use super::_entities::users;
use sea_orm::{
    sea_query::{Alias, Expr, JoinType, Query},
    ColumnTrait, Condition,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Resource {
    Commands,
    CommandHistory,
    ChatTemplates,
    ScheduledTasks,
    ProjectCli,
}

impl Resource {
    pub const ALL: [Self; 5] = [
        Self::Commands,
        Self::CommandHistory,
        Self::ChatTemplates,
        Self::ScheduledTasks,
        Self::ProjectCli,
    ];
    pub const fn key(self) -> &'static str {
        match self {
            Self::Commands => "commands",
            Self::CommandHistory => "command_history",
            Self::ChatTemplates => "chat_templates",
            Self::ScheduledTasks => "scheduled_tasks",
            Self::ProjectCli => "project_cli",
        }
    }
}

#[derive(Clone, Copy)]
pub enum Access {
    Owner(i32),
    Read(i32, Resource),
}

impl Access {
    pub fn condition(self, column: impl ColumnTrait) -> Condition {
        let (actor, resource) = match self {
            Self::Owner(id) => return Condition::all().add(column.eq(id)),
            Self::Read(id, resource) => (id, resource),
        };
        // The outer users row is the candidate owner. Evaluate current memberships,
        // role enablement and tenant boundaries together in the data query.
        let viewer = Alias::new("viewer");
        let context = Query::select()
            .columns([
                users::Column::Id,
                users::Column::TenantId,
                users::Column::CurrentDepartmentId,
            ])
            .expr_as(Expr::val(resource.key()), Alias::new("resource"))
            .from(users::Entity)
            .and_where(Expr::col(users::Column::Id).eq(actor))
            .to_owned();
        let owners = Query::select().column((users::Entity, users::Column::Id)).from(users::Entity)
            .join_subquery(JoinType::InnerJoin, context, viewer.clone(), Expr::col((users::Entity, users::Column::TenantId))
                .equals((viewer, users::Column::TenantId)))
            .and_where(Expr::cust(
                r#"EXISTS (
                    SELECT 1 FROM user_roles vr
                    JOIN roles r ON r.id = vr.role_id AND r.enabled
                    JOIN resource_visibility_rules grant_rule ON grant_rule.role_id = r.id
                    WHERE vr.user_id = viewer.id AND grant_rule.resource = viewer.resource
                      AND (r.tenant_id IS NULL OR r.tenant_id = viewer.tenant_id)
                      AND (grant_rule.scope = 'tenant'
                        OR (grant_rule.scope = 'role' AND EXISTS (
                            SELECT 1 FROM user_roles other_role
                            WHERE other_role.user_id = users.id AND other_role.role_id = r.id))
                        OR (grant_rule.scope = 'department' AND EXISTS (
                            SELECT 1 FROM departments d
                            JOIN user_departments mine ON mine.department_id = d.id AND mine.user_id = viewer.id
                            JOIN user_departments theirs ON theirs.department_id = d.id AND theirs.user_id = users.id
                            WHERE d.id = viewer.current_department_id AND d.enabled AND d.tenant_id = viewer.tenant_id)))
                )"#)).to_owned();
        Condition::any()
            .add(column.eq(actor))
            .add(column.in_subquery(owners))
    }
}

/// Absent ownership on scheduled tasks and CLI histories denotes system jobs.
/// Only platform administrators may inspect or manage those rows.
pub async fn with_system_jobs(
    db: &sea_orm::DatabaseConnection,
    actor_id: i32,
    access: Access,
    column: impl ColumnTrait,
) -> crate::errors::ApiResult<Condition> {
    let mut condition = Condition::any().add(access.condition(column));
    if super::rbac::is_super_admin(db, actor_id).await? {
        condition = condition.add(column.is_null());
    }
    Ok(condition)
}
