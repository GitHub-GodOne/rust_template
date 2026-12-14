#![allow(clippy::missing_errors_doc)]

use crate::models::resource_visibility::{with_system_jobs, Access, Resource};
use chrono::offset::Local;
use loco_rs::prelude::*;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, Condition, EntityTrait, PaginatorTrait, QueryFilter, QueryOrder,
    Set,
};
use sea_orm::{QuerySelect, QueryTrait};
use serde::{Deserialize, Serialize};
use std::time::Duration;
use tokio::process::Command;

use crate::{
    controllers::admin::authorize,
    errors::{ApiError, ApiResult},
    models::{
        _entities::{scheduled_task_runs, scheduled_tasks},
        database_backups::{self, deliver_backup, BackupOptions, BackupTrigger},
    },
    responses::{self, ApiResponse, EmptyData, PageResponse},
};

#[derive(Debug, Deserialize, Serialize, utoipa::IntoParams, utoipa::ToSchema)]
#[into_params(parameter_in = Query)]
pub struct ScheduledTaskQueryParams {
    pub page: Option<u64>,
    pub page_size: Option<u64>,
    pub keyword: Option<String>,
    pub task_type: Option<String>,
    pub status: Option<String>,
    pub enabled: Option<bool>,
}

impl ScheduledTaskQueryParams {
    #[must_use]
    pub fn page(&self) -> u64 {
        self.page.unwrap_or(1).max(1)
    }

    #[must_use]
    pub fn page_size(&self) -> u64 {
        self.page_size.unwrap_or(10).clamp(1, 100)
    }
}

#[derive(Debug, Deserialize, Serialize, utoipa::IntoParams, utoipa::ToSchema)]
#[into_params(parameter_in = Query)]
pub struct TaskRunQueryParams {
    pub page: Option<u64>,
    pub page_size: Option<u64>,
    pub task_id: Option<i32>,
    pub status: Option<String>,
}

impl TaskRunQueryParams {
    #[must_use]
    pub fn page(&self) -> u64 {
        self.page.unwrap_or(1).max(1)
    }

    #[must_use]
    pub fn page_size(&self) -> u64 {
        self.page_size.unwrap_or(10).clamp(1, 100)
    }
}

#[derive(Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct ScheduledTaskRecord {
    pub id: i32,
    pub name: String,
    pub code: String,
    pub task_type: String,
    pub cron_expr: String,
    pub payload: Option<String>,
    pub enabled: bool,
    pub status: String,
    pub last_run_at: Option<String>,
    pub next_run_at: Option<String>,
    pub created_by: Option<i32>,
    pub updated_by: Option<i32>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct TaskRunRecord {
    pub id: i32,
    pub task_id: i32,
    pub code: String,
    pub status: String,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub duration_ms: Option<i32>,
    pub output: Option<String>,
    pub error_message: Option<String>,
    pub triggered_by: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct SaveScheduledTaskParams {
    pub name: String,
    pub code: String,
    pub task_type: String,
    pub cron_expr: String,
    pub payload: Option<String>,
    pub enabled: Option<bool>,
    pub status: Option<String>,
    pub next_run_at: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct BackupTaskPayload {
    connection_id: Option<i32>,
    delivery_targets: Option<Vec<String>>,
}

#[derive(Debug, Default, Deserialize)]
struct StartupCommandPayload {
    command: String,
    working_directory: Option<String>,
}

#[utoipa::path(
    get,
    path = "/api/admin/scheduled-tasks",
    tag = "admin-scheduled-tasks",
    security(("bearer_auth" = [])),
    params(ScheduledTaskQueryParams),
    responses((status = 200, body = ApiResponse<PageResponse<ScheduledTaskRecord>>))
)]
#[debug_handler]
pub async fn list(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Query(params): Query<ScheduledTaskQueryParams>,
) -> ApiResult<Response> {
    let actor = authorize(&ctx, &auth, "system:scheduled_task:list").await?;
    let page = params.page();
    let page_size = params.page_size();
    let mut query = scheduled_tasks::Entity::find()
        .filter(
            with_system_jobs(
                &ctx.db,
                actor.id,
                Access::Read(actor.id, Resource::ScheduledTasks),
                scheduled_tasks::Column::CreatedBy,
            )
            .await?,
        )
        .order_by_desc(scheduled_tasks::Column::Id);

    if let Some(keyword) = params.keyword.as_deref().filter(|value| !value.is_empty()) {
        query = query.filter(
            Condition::any()
                .add(scheduled_tasks::Column::Name.contains(keyword))
                .add(scheduled_tasks::Column::Code.contains(keyword)),
        );
    }
    if let Some(task_type) = params
        .task_type
        .as_deref()
        .filter(|value| !value.is_empty())
    {
        query = query.filter(scheduled_tasks::Column::TaskType.eq(task_type));
    }
    if let Some(status) = params.status.as_deref().filter(|value| !value.is_empty()) {
        query = query.filter(scheduled_tasks::Column::Status.eq(status));
    }
    if let Some(enabled) = params.enabled {
        query = query.filter(scheduled_tasks::Column::Enabled.eq(enabled));
    }

    let total = query.clone().count(&ctx.db).await?;
    let items = query
        .paginate(&ctx.db, page_size)
        .fetch_page(page - 1)
        .await?
        .into_iter()
        .map(ScheduledTaskRecord::from)
        .collect();

    Ok(responses::ok(PageResponse {
        items,
        page,
        page_size,
        total,
    }))
}

#[utoipa::path(
    get,
    path = "/api/admin/scheduled-tasks/{id}",
    tag = "admin-scheduled-tasks",
    security(("bearer_auth" = [])),
    params(("id" = i32, Path)),
    responses((status = 200, body = ApiResponse<ScheduledTaskRecord>))
)]
#[debug_handler]
pub async fn get(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Path(id): Path<i32>,
) -> ApiResult<Response> {
    let actor = authorize(&ctx, &auth, "system:scheduled_task:list").await?;
    let task = find_task(
        &ctx,
        id,
        actor.id,
        Access::Read(actor.id, Resource::ScheduledTasks),
    )
    .await?;
    Ok(responses::ok(ScheduledTaskRecord::from(task)))
}

#[utoipa::path(
    post,
    path = "/api/admin/scheduled-tasks",
    tag = "admin-scheduled-tasks",
    security(("bearer_auth" = [])),
    request_body = SaveScheduledTaskParams,
    responses((status = 200, body = ApiResponse<ScheduledTaskRecord>))
)]
#[debug_handler]
pub async fn create(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Json(params): Json<SaveScheduledTaskParams>,
) -> ApiResult<Response> {
    let actor = authorize(&ctx, &auth, "system:scheduled_task:create").await?;
    validate_task(&params)?;

    let task = scheduled_tasks::ActiveModel {
        name: Set(params.name),
        code: Set(params.code),
        task_type: Set(params.task_type),
        cron_expr: Set(params.cron_expr),
        payload: Set(params.payload),
        enabled: Set(params.enabled.unwrap_or(true)),
        status: Set(params.status.unwrap_or_else(|| "idle".to_string())),
        last_run_at: Set(None),
        next_run_at: Set(parse_time(params.next_run_at.as_deref())?),
        created_by: Set(Some(actor.id)),
        updated_by: Set(Some(actor.id)),
        ..Default::default()
    }
    .insert(&ctx.db)
    .await?;

    Ok(responses::ok(ScheduledTaskRecord::from(task)))
}

#[utoipa::path(
    put,
    path = "/api/admin/scheduled-tasks/{id}",
    tag = "admin-scheduled-tasks",
    security(("bearer_auth" = [])),
    params(("id" = i32, Path)),
    request_body = SaveScheduledTaskParams,
    responses((status = 200, body = ApiResponse<ScheduledTaskRecord>))
)]
#[debug_handler]
pub async fn update(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Path(id): Path<i32>,
    Json(params): Json<SaveScheduledTaskParams>,
) -> ApiResult<Response> {
    let actor = authorize(&ctx, &auth, "system:scheduled_task:update").await?;
    validate_task(&params)?;
    let task = find_task(&ctx, id, actor.id, Access::Owner(actor.id)).await?;

    let mut active = task.into_active_model();
    active.name = Set(params.name);
    active.code = Set(params.code);
    active.task_type = Set(params.task_type);
    active.cron_expr = Set(params.cron_expr);
    active.payload = Set(params.payload);
    active.enabled = Set(params.enabled.unwrap_or(true));
    active.status = Set(params.status.unwrap_or_else(|| "idle".to_string()));
    active.next_run_at = Set(parse_time(params.next_run_at.as_deref())?);
    active.updated_by = Set(Some(actor.id));
    let task = active.update(&ctx.db).await?;

    Ok(responses::ok(ScheduledTaskRecord::from(task)))
}

#[utoipa::path(
    delete,
    path = "/api/admin/scheduled-tasks/{id}",
    tag = "admin-scheduled-tasks",
    security(("bearer_auth" = [])),
    params(("id" = i32, Path)),
    responses((status = 200, body = ApiResponse<EmptyData>))
)]
#[debug_handler]
pub async fn delete(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Path(id): Path<i32>,
) -> ApiResult<Response> {
    let actor = authorize(&ctx, &auth, "system:scheduled_task:delete").await?;
    let task = find_task(&ctx, id, actor.id, Access::Owner(actor.id)).await?;
    crate::services::recycle_bin::delete_row(
        &ctx.db,
        crate::services::recycle_bin::Deletion::new("scheduled_tasks", id, &task.name, &actor),
        "scheduled_tasks",
        i64::from(id),
        &[],
    )
    .await?;
    Ok(responses::empty())
}

#[utoipa::path(
    post,
    path = "/api/admin/scheduled-tasks/{id}/run",
    tag = "admin-scheduled-tasks",
    security(("bearer_auth" = [])),
    params(("id" = i32, Path)),
    responses((status = 200, body = ApiResponse<TaskRunRecord>))
)]
#[debug_handler]
pub async fn run(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Path(id): Path<i32>,
) -> ApiResult<Response> {
    let actor = authorize(&ctx, &auth, "system:scheduled_task:run").await?;
    let task = find_task(&ctx, id, actor.id, Access::Owner(actor.id)).await?;
    let run = run_task(&ctx, &task, Some(actor.id), "manual").await?;
    Ok(responses::ok(TaskRunRecord::from(run)))
}

/// Runs enabled startup commands once when the application service starts.
///
/// The operating-system service manager starts this application at boot or
/// login; commands therefore inherit the same account, environment and
/// working-directory permissions as the configured application service.
pub async fn run_startup_tasks(ctx: &AppContext) {
    super::commands::run_startup_templates(ctx).await;
    let tasks = match scheduled_tasks::Entity::find()
        .filter(scheduled_tasks::Column::TaskType.eq("startup_command"))
        .filter(scheduled_tasks::Column::Enabled.eq(true))
        .order_by_asc(scheduled_tasks::Column::Id)
        .all(&ctx.db)
        .await
    {
        Ok(tasks) => tasks,
        Err(error) => {
            tracing::error!(error = ?error, "failed to load startup commands");
            return;
        }
    };

    for task in tasks {
        if let Err(error) = run_task(ctx, &task, None, "startup").await {
            tracing::error!(task_id = task.id, error = ?error, "startup command failed");
        }
    }
}

#[utoipa::path(
    get,
    path = "/api/admin/scheduled-task-runs",
    tag = "admin-scheduled-tasks",
    security(("bearer_auth" = [])),
    params(TaskRunQueryParams),
    responses((status = 200, body = ApiResponse<PageResponse<TaskRunRecord>>))
)]
#[debug_handler]
pub async fn list_runs(
    auth: auth::JWT,
    State(ctx): State<AppContext>,
    Query(params): Query<TaskRunQueryParams>,
) -> ApiResult<Response> {
    let actor = authorize(&ctx, &auth, "system:scheduled_task:list").await?;
    let page = params.page();
    let page_size = params.page_size();
    let mut query = visible_runs(&ctx, actor.id)
        .await?
        .order_by_desc(scheduled_task_runs::Column::Id);

    if let Some(task_id) = params.task_id {
        query = query.filter(scheduled_task_runs::Column::TaskId.eq(task_id));
    }
    if let Some(status) = params.status.as_deref().filter(|value| !value.is_empty()) {
        query = query.filter(scheduled_task_runs::Column::Status.eq(status));
    }

    let total = query.clone().count(&ctx.db).await?;
    let items = query
        .paginate(&ctx.db, page_size)
        .fetch_page(page - 1)
        .await?
        .into_iter()
        .map(TaskRunRecord::from)
        .collect();

    Ok(responses::ok(PageResponse {
        items,
        page,
        page_size,
        total,
    }))
}

pub async fn run_task(
    ctx: &AppContext,
    task: &scheduled_tasks::Model,
    actor_id: Option<i32>,
    triggered_by: &str,
) -> ApiResult<scheduled_task_runs::Model> {
    let started_at = Local::now();
    let result = execute_task(ctx, task, actor_id).await;
    let finished_at = Local::now();
    let duration_ms = i32::try_from((finished_at - started_at).num_milliseconds()).unwrap_or(0);
    let (status, output, error_message) = match result {
        Ok(output) => ("success", Some(output), None),
        Err(error) => ("failed", None, Some(error)),
    };

    let run = scheduled_task_runs::ActiveModel {
        task_id: Set(task.id),
        code: Set(task.code.clone()),
        status: Set(status.to_string()),
        started_at: Set(started_at.into()),
        finished_at: Set(Some(finished_at.into())),
        duration_ms: Set(Some(duration_ms)),
        output: Set(output),
        error_message: Set(error_message),
        triggered_by: Set(triggered_by.to_string()),
        ..Default::default()
    }
    .insert(&ctx.db)
    .await?;

    let mut active = task.clone().into_active_model();
    active.status = Set(status.to_string());
    active.last_run_at = Set(Some(finished_at.into()));
    active.update(&ctx.db).await?;

    Ok(run)
}

async fn execute_task(
    ctx: &AppContext,
    task: &scheduled_tasks::Model,
    actor_id: Option<i32>,
) -> Result<String, String> {
    match task.task_type.as_str() {
        "cleanup_logs" => Ok("cleanup_logs task acknowledged".to_string()),
        "webhook_notify" => Ok("webhook_notify task acknowledged".to_string()),
        "database_backup" => {
            let payload = task
                .payload
                .as_deref()
                .filter(|value| !value.trim().is_empty())
                .map(serde_json::from_str::<BackupTaskPayload>)
                .transpose()
                .map_err(|error| format!("invalid database backup payload: {error}"))?
                .unwrap_or_default();
            let (database_url, database_connection_id, database_label) =
                if let Some(connection_id) = payload.connection_id {
                    let owner = task.created_by.or(actor_id).ok_or_else(|| {
                        "backup task has no owner for saved connection".to_string()
                    })?;
                    crate::controllers::admin::backups::resolve_backup_database(
                        ctx,
                        owner,
                        Some(connection_id),
                    )
                    .await
                    .map_err(|error| format!("{error:?}"))?
                } else {
                    (ctx.config.database.uri.clone(), None, None)
                };
            let delivery_targets = crate::controllers::admin::backups::normalize_delivery_targets(
                payload.delivery_targets,
            )
            .map_err(|error| format!("{error:?}"))?;
            let backup = database_backups::create_postgres_backup_with_options(
                &ctx.db,
                &database_url,
                task.created_by.or(actor_id),
                BackupTrigger::Scheduled,
                BackupOptions {
                    database_connection_id,
                    database_label,
                    delivery_targets,
                },
            )
            .await
            .map_err(|error| format!("{error:?}"))?;
            let backup = deliver_backup(ctx, backup, task.created_by.or(actor_id))
                .await
                .map_err(|error| format!("{error:?}"))?;
            Ok(format!(
                "database backup {} finished with {}, delivery {}",
                backup.id,
                backup.status,
                backup.delivery_status.as_deref().unwrap_or("-")
            ))
        }
        "startup_command" => execute_startup_command(task).await,
        _ => Err("unsupported task type".to_string()),
    }
}

async fn execute_startup_command(task: &scheduled_tasks::Model) -> Result<String, String> {
    let payload = task
        .payload
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| "startup command payload is required".to_string())
        .and_then(|value| {
            serde_json::from_str::<StartupCommandPayload>(value)
                .map_err(|error| format!("invalid startup command payload: {error}"))
        })?;
    let command_text = payload.command.trim();
    if command_text.is_empty() {
        return Err("startup command cannot be empty".to_string());
    }

    let mut command = if cfg!(target_os = "windows") {
        let mut command = Command::new("cmd.exe");
        command.args(["/D", "/S", "/C", command_text]);
        command
    } else {
        let mut command = Command::new("sh");
        command.args(["-lc", command_text]);
        command
    };
    if let Some(directory) = payload
        .working_directory
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        command.current_dir(directory);
    }

    let output = tokio::time::timeout(Duration::from_secs(300), command.output())
        .await
        .map_err(|_| "startup command timed out after 300 seconds".to_string())?
        .map_err(|error| format!("failed to start startup command: {error}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let combined = [stdout.trim(), stderr.trim()]
        .into_iter()
        .filter(|value| !value.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    let combined = truncate_command_output(&combined);
    if output.status.success() {
        Ok(if combined.is_empty() {
            format!("startup command exited with {}", output.status)
        } else {
            combined
        })
    } else {
        Err(if combined.is_empty() {
            format!("startup command exited with {}", output.status)
        } else {
            format!("{}\n(exit {})", combined, output.status)
        })
    }
}

fn truncate_command_output(value: &str) -> String {
    const MAX_OUTPUT_BYTES: usize = 64 * 1024;
    if value.len() <= MAX_OUTPUT_BYTES {
        return value.to_string();
    }
    let mut end = MAX_OUTPUT_BYTES;
    while !value.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}\n… (output truncated)", &value[..end])
}

async fn find_task(
    ctx: &AppContext,
    id: i32,
    actor_id: i32,
    access: Access,
) -> ApiResult<scheduled_tasks::Model> {
    scheduled_tasks::Entity::find_by_id(id)
        .filter(
            with_system_jobs(
                &ctx.db,
                actor_id,
                access,
                scheduled_tasks::Column::CreatedBy,
            )
            .await?,
        )
        .one(&ctx.db)
        .await?
        .ok_or_else(|| ApiError::bad_request("scheduled task not found"))
}

fn validate_task(params: &SaveScheduledTaskParams) -> ApiResult<()> {
    if params.name.trim().is_empty()
        || params.code.trim().is_empty()
        || params.cron_expr.trim().is_empty()
    {
        return Err(ApiError::bad_request(
            "task name, code and cron are required",
        ));
    }
    match params.task_type.as_str() {
        "database_backup" | "webhook_notify" | "cleanup_logs" => Ok(()),
        "startup_command" => {
            let payload = params
                .payload
                .as_deref()
                .filter(|value| !value.trim().is_empty())
                .ok_or_else(|| ApiError::bad_request("startup command is required"))?;
            let payload = serde_json::from_str::<StartupCommandPayload>(payload)
                .map_err(|_| ApiError::bad_request("startup command payload is invalid"))?;
            if payload.command.trim().is_empty() {
                return Err(ApiError::bad_request("startup command is required"));
            }
            if params.cron_expr.trim() != "@startup" {
                return Err(ApiError::bad_request(
                    "startup command cron must be @startup",
                ));
            }
            Ok(())
        }
        _ => Err(ApiError::bad_request("unsupported task type")),
    }
}

fn parse_time(value: Option<&str>) -> ApiResult<Option<chrono::DateTime<chrono::FixedOffset>>> {
    value
        .filter(|value| !value.is_empty())
        .map(chrono::DateTime::parse_from_rfc3339)
        .transpose()
        .map_err(|_| ApiError::bad_request("time must be RFC3339"))
}

impl From<scheduled_tasks::Model> for ScheduledTaskRecord {
    fn from(task: scheduled_tasks::Model) -> Self {
        Self {
            id: task.id,
            name: task.name,
            code: task.code,
            task_type: task.task_type,
            cron_expr: task.cron_expr,
            payload: task.payload,
            enabled: task.enabled,
            status: task.status,
            last_run_at: task.last_run_at.map(|value| value.to_rfc3339()),
            next_run_at: task.next_run_at.map(|value| value.to_rfc3339()),
            created_by: task.created_by,
            updated_by: task.updated_by,
            created_at: task.created_at.to_rfc3339(),
            updated_at: task.updated_at.to_rfc3339(),
        }
    }
}

impl From<scheduled_task_runs::Model> for TaskRunRecord {
    fn from(run: scheduled_task_runs::Model) -> Self {
        Self {
            id: run.id,
            task_id: run.task_id,
            code: run.code,
            status: run.status,
            started_at: run.started_at.to_rfc3339(),
            finished_at: run.finished_at.map(|value| value.to_rfc3339()),
            duration_ms: run.duration_ms,
            output: run.output,
            error_message: run.error_message,
            triggered_by: run.triggered_by,
            created_at: run.created_at.to_rfc3339(),
            updated_at: run.updated_at.to_rfc3339(),
        }
    }
}

pub(super) async fn visible_runs(
    ctx: &AppContext,
    actor_id: i32,
) -> ApiResult<sea_orm::Select<scheduled_task_runs::Entity>> {
    let tasks = scheduled_tasks::Entity::find()
        .select_only()
        .column(scheduled_tasks::Column::Id)
        .filter(
            with_system_jobs(
                &ctx.db,
                actor_id,
                Access::Read(actor_id, Resource::ScheduledTasks),
                scheduled_tasks::Column::CreatedBy,
            )
            .await?,
        );
    Ok(scheduled_task_runs::Entity::find()
        .filter(scheduled_task_runs::Column::TaskId.in_subquery(tasks.into_query())))
}
