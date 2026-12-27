#![allow(clippy::missing_errors_doc)]

use axum::extract::DefaultBodyLimit;
use loco_rs::prelude::*;

use crate::{
    errors::ApiResult,
    models::{rbac, users},
};

pub mod ai_images;
pub mod backups;
pub mod blog;
pub mod blog_sites;
pub mod certificates;
pub mod chat_messages;
pub mod commands;
pub mod content;
pub mod dashboard;
pub mod data_scopes;
pub mod db_manager;
pub mod ddns;
pub mod departments;
pub mod dicts;
pub mod email_templates;
pub mod file_manager;
mod share_link;
pub mod http_client;
pub mod im;
pub mod image_api;
pub mod logs;
pub mod menus;
pub mod monitoring;
pub mod music_radio;
pub mod notifications;
pub mod payments;
pub mod permissions;
pub mod primary_database;
pub mod project_config;
pub mod project_cli;
pub mod rate_limits;
pub mod rathole;
pub mod rdp;
pub mod recycle_bin;
pub mod remote_audio;
pub mod public_spaces;
pub mod claurst;
pub mod remote_browser;
pub mod remote_sessions;
pub mod resource_visibility;
pub mod roles;
pub mod scheduled_tasks;
pub mod sessions;
pub mod settings;
pub mod ssh;
pub mod static_hosting;
pub mod storage_profiles;
pub mod tenants;
pub mod uploads;
pub mod users_admin;
pub mod vnc;
pub mod work_orders;

pub async fn authorize(
    ctx: &AppContext,
    auth: &auth::JWT,
    permission: &str,
) -> ApiResult<users::Model> {
    let user = users::Model::find_by_pid(&ctx.db, &auth.claims.pid).await?;
    rbac::assert_permission(&ctx.db, user.id, permission).await?;
    Ok(user)
}

/// The login session behind a request; `None` for API-key calls.
pub type SessionExt = Option<axum::Extension<crate::models::user_sessions::CurrentSession>>;

/// Requires a recent password confirmation for a sensitive operation.
///
/// Remote shells, running commands, restoring backups… answer
/// `REAUTH_REQUIRED` until the password was confirmed in this login
/// session; the client then calls `/api/auth/reauth` and retries.
pub async fn require_reauth(ctx: &AppContext, session: &SessionExt) -> ApiResult<()> {
    reauth(ctx, session, false).await
}

/// Like [`require_reauth`] for opening SSH/VNC/RDP connections, which only
/// ask when `security.remote_reauth_enabled` is also on.
pub async fn require_remote_reauth(ctx: &AppContext, session: &SessionExt) -> ApiResult<()> {
    reauth(ctx, session, true).await
}

async fn reauth(ctx: &AppContext, session: &SessionExt, remote: bool) -> ApiResult<()> {
    let settings = crate::services::security_settings::load(&ctx.db).await?;
    if !settings.reauth_enabled || (remote && !settings.remote_reauth_enabled) {
        return Ok(());
    }
    // API keys are explicit automation credentials without a login session.
    let Some(axum::Extension(session)) = session else {
        return Ok(());
    };
    let fresh = crate::models::user_sessions::find_by_id(&ctx.db, session.id)
        .await?
        .is_some_and(|model| {
            crate::models::user_sessions::reauth_fresh(&model, settings.reauth_minutes)
        });
    if fresh {
        Ok(())
    } else {
        Err(
            crate::errors::ApiError::forbidden("此操作需要先确认登录密码")
                .with_code("REAUTH_REQUIRED"),
        )
    }
}

#[must_use]
pub fn routes() -> Routes {
    let routes = core_routes(Routes::new());
    let routes = operations_routes(routes);
    let routes = content_routes(routes);
    extension_routes(routes)
}

#[must_use]
pub fn public_routes() -> Routes {
    Routes::new()
        .add(
            "/public/files/{token}",
            get(file_manager::public_file).post(file_manager::public_file_with_password),
        )
        .add("/public/spaces/{slug}",get(public_spaces::info).post(public_spaces::enter))
        .add("/public/spaces/{slug}/messages",get(public_spaces::messages).post(public_spaces::send))
        .add("/public/spaces/{slug}/files",get(public_spaces::browse))
        .add("/public/spaces/{slug}/download",get(public_spaces::download))
        .add("/public/spaces/{slug}/attachments",axum::routing::post(public_spaces::attach).layer(axum::extract::DefaultBodyLimit::max(65 * 1024 * 1024)))
        .add("/public/spaces/{slug}/attachments/{id}",axum::routing::get(public_spaces::attachment))
        .add("/public/spaces/{slug}/change",axum::routing::post(public_spaces::change))
        .add("/public/spaces/{slug}/upload",axum::routing::post(public_spaces::upload).layer(axum::extract::DefaultBodyLimit::max(65 * 1024 * 1024)))
        .add("/public/content/{kind}/{target}/{*path}", get(public_spaces::content))
        .add("/api/admin/public-links/publish", post(public_spaces::publish))
        .add("/api/uploads/{id}", get(uploads::public_file))
        .add("/api/command-api/runs", post(commands::api_run_command))
        .add(
            "/api/command-api/runs/{id}",
            get(commands::api_get_run_status),
        )
}

fn core_routes(routes: Routes) -> Routes {
    routes
        .add("/api/admin/public-spaces/targets",get(public_spaces::targets))
        .add("/api/admin/public-spaces", get(public_spaces::list).post(public_spaces::create))
        .add("/api/admin/public-spaces/{id}/invitation", post(public_spaces::invitation))
        .add("/api/admin/public-spaces/{id}", axum::routing::put(public_spaces::update).delete(public_spaces::remove))
        .add("/api/admin/dashboard/overview", get(dashboard::overview))
        .add(
            "/api/admin/project-config",
            get(project_config::status).post(project_config::change),
        )
        .add("/api/admin/primary-database", get(primary_database::status))
        .add(
            "/api/admin/primary-database/apply",
            post(primary_database::apply),
        )
        .add(
            "/api/admin/users",
            get(users_admin::list).post(users_admin::create),
        )
        .add(
            "/api/admin/users/{id}",
            get(users_admin::get)
                .put(users_admin::update)
                .delete(users_admin::delete),
        )
        .add(
            "/api/admin/users/{id}/roles",
            get(users_admin::roles).put(users_admin::save_roles),
        )
        .add(
            "/api/admin/users/{id}/departments",
            get(users_admin::departments).put(users_admin::save_departments),
        )
        .add("/api/admin/users/export", get(users_admin::export))
        .add(
            "/api/admin/users/{id}/status",
            put(users_admin::update_status),
        )
        .add(
            "/api/admin/users/{id}/reset-password",
            post(users_admin::reset_password),
        )
        .add("/api/admin/users/{id}/unlock", post(users_admin::unlock))
        .add(
            "/api/admin/users/{id}/sessions/revoke",
            post(sessions::revoke_user),
        )
        .add("/api/admin/sessions", get(sessions::list))
        .add("/api/admin/recycle-bin", get(recycle_bin::list))
        .add("/api/admin/recycle-bin/summary", get(recycle_bin::summary))
        .add("/api/admin/recycle-bin/empty", post(recycle_bin::empty))
        .add("/api/admin/recycle-bin/{id}", delete(recycle_bin::purge))
        .add(
            "/api/admin/recycle-bin/{id}/restore",
            post(recycle_bin::restore),
        )
        .add("/api/admin/sessions/{id}", delete(sessions::revoke))
        .add("/api/admin/roles", get(roles::list).post(roles::create))
        .add(
            "/api/admin/roles/{id}",
            get(roles::get).put(roles::update).delete(roles::delete),
        )
        .add(
            "/api/admin/roles/{id}/permissions",
            get(roles::permissions).put(roles::save_permissions),
        )
        .add(
            "/api/admin/roles/{id}/menus",
            get(roles::menus).put(roles::save_menus),
        )
        .add(
            "/api/admin/roles/{id}/data-scopes",
            get(roles::data_scopes).put(roles::save_data_scopes),
        )
        .add("/api/admin/menus", get(menus::list).post(menus::create))
        .add(
            "/api/admin/menus/{id}",
            get(menus::get).put(menus::update).delete(menus::delete),
        )
        .add(
            "/api/admin/permissions",
            get(permissions::list).post(permissions::create),
        )
        .add(
            "/api/admin/permissions/{id}",
            get(permissions::get)
                .put(permissions::update)
                .delete(permissions::delete),
        )
        .add(
            "/api/admin/tenants",
            get(tenants::list).post(tenants::create),
        )
        .add(
            "/api/admin/tenants/{id}",
            get(tenants::get)
                .put(tenants::update)
                .delete(tenants::delete),
        )
        .add(
            "/api/admin/departments",
            get(departments::list).post(departments::create),
        )
        .add("/api/admin/departments/lookup", get(departments::lookup))
        .add(
            "/api/admin/departments/{id}",
            get(departments::get)
                .put(departments::update)
                .delete(departments::delete),
        )
        .add(
            "/api/admin/roles/{id}/resource-visibility",
            get(resource_visibility::list).put(resource_visibility::save),
        )
        .add("/api/admin/data-scopes", get(data_scopes::list))
}

fn operations_routes(routes: Routes) -> Routes {
    let routes = operations_infrastructure_routes(routes);
    let routes = command_routes(routes);
    let routes = work_order_routes(routes);
    payment_routes(routes)
}

fn operations_infrastructure_routes(routes: Routes) -> Routes {
    routes
        .add(
            "/api/admin/notifications",
            get(notifications::list).post(notifications::create),
        )
        .add(
            "/api/admin/notifications/{id}",
            get(notifications::get).delete(notifications::delete),
        )
        .add(
            "/api/admin/notifications/{id}/read",
            put(notifications::mark_read),
        )
        .add(
            "/api/admin/scheduled-tasks",
            get(scheduled_tasks::list).post(scheduled_tasks::create),
        )
        .add(
            "/api/admin/scheduled-tasks/{id}",
            get(scheduled_tasks::get)
                .put(scheduled_tasks::update)
                .delete(scheduled_tasks::delete),
        )
        .add(
            "/api/admin/scheduled-tasks/{id}/run",
            post(scheduled_tasks::run),
        )
        .add(
            "/api/admin/scheduled-task-runs",
            get(scheduled_tasks::list_runs),
        )
        .add(
            "/api/admin/rathole/profiles",
            get(rathole::list).post(rathole::create),
        )
        .add(
            "/api/admin/rathole/profiles/{id}",
            get(rathole::get)
                .put(rathole::update)
                .delete(rathole::delete),
        )
        .add(
            "/api/admin/rathole/profiles/{id}/start",
            post(rathole::start),
        )
        .add("/api/admin/rathole/profiles/{id}/stop", post(rathole::stop))
        .add("/api/admin/rathole/profiles/{id}/activation", axum::routing::delete(rathole::cancel_activation))
        .add("/api/admin/rathole/available-ports", post(rathole::available_ports))
        .add("/api/admin/rathole/validate", post(rathole::validate))
        .add("/api/admin/rathole/genkey", post(rathole::genkey))
        .add(
            "/api/admin/backups",
            get(backups::list).post(backups::create),
        )
        .add(
            "/api/admin/backups/destinations",
            get(backups::destinations),
        )
        .add(
            "/api/admin/backups/{id}",
            get(backups::get).delete(backups::delete),
        )
        .add(
            "/api/admin/backups/{id}/archive",
            get(backups::archive_info),
        )
        .add("/api/admin/backups/{id}/deliver", post(backups::deliver))
        .add(
            "/api/admin/backups/{id}/restores",
            get(backups::list_restores),
        )
        .add("/api/admin/backups/{id}/restore", post(backups::restore))
        .add(
            "/api/admin/rate-limits",
            get(rate_limits::list).post(rate_limits::create),
        )
        .add(
            "/api/admin/rate-limits/{id}",
            get(rate_limits::get)
                .put(rate_limits::update)
                .delete(rate_limits::delete),
        )
        .add(
            "/api/admin/rate-limit-events",
            get(rate_limits::list_events),
        )
        .add("/api/admin/ddns/status", get(ddns::status))
        .add(
            "/api/admin/ddns/config",
            get(ddns::get_config).put(ddns::update_config),
        )
        .add("/api/admin/ddns/sync", post(ddns::sync))
        .add("/api/admin/monitoring/overview", get(monitoring::overview))
        .add("/api/admin/monitoring/server", get(monitoring::server))
        .add(
            "/api/admin/monitoring/temperature-history",
            get(monitoring::temperature_history),
        )
        .add(
            "/api/admin/monitoring/processes",
            get(monitoring::processes),
        )
}

fn command_routes(routes: Routes) -> Routes {
    routes
        .add("/api/admin/project-cli", get(project_cli::catalog))
        .add(
            "/api/admin/project-cli/runs",
            get(project_cli::list_runs).post(project_cli::run),
        )
        .add(
            "/api/admin/project-cli/runs/{id}",
            get(project_cli::get_run),
        )
        .add(
            "/api/admin/project-cli/runs/{id}/cancel",
            post(project_cli::cancel_run),
        )
        .add(
            "/api/admin/commands",
            get(commands::list).post(commands::create),
        )
        .add(
            "/api/admin/commands/environment",
            get(commands::environment),
        )
        .add(
            "/api/admin/commands/{id}",
            get(commands::get)
                .put(commands::update)
                .delete(commands::delete),
        )
        .add(
            "/api/admin/api-keys",
            get(commands::list_api_keys).post(commands::create_api_key),
        )
        .add(
            "/api/admin/api-keys/{id}",
            put(commands::update_api_key).delete(commands::delete_api_key),
        )
        .add(
            "/api/admin/command-api-keys",
            get(commands::list_api_keys).post(commands::create_api_key),
        )
        .add(
            "/api/admin/command-api-keys/{id}",
            put(commands::update_api_key).delete(commands::delete_api_key),
        )
        .add(
            "/api/admin/command-workflows",
            get(commands::list_workflows).post(commands::create_workflow),
        )
        .add(
            "/api/admin/command-workflows/{id}",
            get(commands::get_workflow)
                .put(commands::update_workflow)
                .delete(commands::delete_workflow),
        )
        .add(
            "/api/admin/command-workflows/{id}/run",
            post(commands::run_workflow),
        )
        .add(
            "/api/admin/command-workflow-runs",
            get(commands::list_workflow_runs),
        )
        .add(
            "/api/admin/command-workflow-runs/{id}",
            get(commands::get_workflow_run),
        )
        .add("/api/admin/commands/{id}/run", post(commands::run_template))
        .add(
            "/api/admin/command-runs",
            get(commands::list_runs).post(commands::run_ad_hoc),
        )
        .add("/api/admin/command-runs/{id}", get(commands::get_run))
        .add(
            "/api/admin/command-runs/{id}/logs",
            get(commands::list_run_logs),
        )
        .add(
            "/api/admin/command-runs/{id}/log-ticket",
            post(commands::create_log_ticket),
        )
        .add(
            "/api/admin/command-runs/{id}/preview",
            get(commands::preview_run_artifact),
        )
        .add(
            "/api/admin/command-runs/{id}/cancel",
            post(commands::cancel_run),
        )
        .add(
            "/api/admin/command-run-logs/{ticket}/ws",
            get(commands::run_ws),
        )
}

fn work_order_routes(routes: Routes) -> Routes {
    routes
        .add(
            "/api/admin/work-orders",
            get(work_orders::list).post(work_orders::create),
        )
        .add("/api/admin/work-orders/export", get(work_orders::export))
        .add(
            "/api/admin/work-orders/{id}",
            get(work_orders::get)
                .put(work_orders::update)
                .delete(work_orders::delete),
        )
        .add(
            "/api/admin/work-orders/{id}/transition",
            post(work_orders::transition),
        )
        .add(
            "/api/admin/work-orders/{id}/comments",
            get(work_orders::list_comments).post(work_orders::create_comment),
        )
        .add(
            "/api/admin/work-orders/{id}/assign",
            post(work_orders::assign),
        )
        .add(
            "/api/admin/work-orders/{id}/attachments",
            get(work_orders::list_attachments).post(work_orders::create_attachment),
        )
        .add(
            "/api/admin/work-orders/{id}/attachments/{attachment_id}",
            delete(work_orders::delete_attachment),
        )
}

fn payment_routes(routes: Routes) -> Routes {
    routes
        .add(
            "/api/admin/payment-channels",
            get(payments::list_channels).post(payments::create_channel),
        )
        .add(
            "/api/admin/payment-channels/{id}",
            get(payments::get_channel)
                .put(payments::update_channel)
                .delete(payments::delete_channel),
        )
        .add(
            "/api/admin/payment-orders",
            get(payments::list_orders).post(payments::create_order),
        )
        .add(
            "/api/admin/payment-orders/export",
            get(payments::export_orders),
        )
        .add("/api/admin/payment-orders/{id}", get(payments::get_order))
        .add(
            "/api/admin/payment-orders/{id}/mark-paid",
            post(payments::mark_order_paid),
        )
        .add(
            "/api/admin/payment-orders/{id}/cancel",
            post(payments::cancel_order),
        )
        .add(
            "/api/admin/payment-orders/{id}/refunds",
            post(payments::create_refund),
        )
        .add(
            "/api/admin/payment-callbacks",
            get(payments::list_callbacks),
        )
        .add(
            "/api/admin/payment-callbacks/{id}",
            get(payments::get_callback),
        )
        .add("/api/admin/payment-refunds", get(payments::list_refunds))
        .add(
            "/api/admin/payment-refunds/{id}/approve",
            post(payments::approve_refund),
        )
        .add(
            "/api/admin/payment-refunds/{id}/reject",
            post(payments::reject_refund),
        )
        .add(
            "/api/admin/payment-refunds/{id}/mark-succeeded",
            post(payments::mark_refund_succeeded),
        )
}

fn content_routes(routes: Routes) -> Routes {
    routes
        .add(
            "/api/admin/blog-sites",
            get(blog_sites::list).post(blog_sites::create),
        )
        .add(
            "/api/admin/blog-sites/{id}",
            axum::routing::put(blog_sites::update).delete(blog_sites::delete),
        )
        .add(
            "/api/admin/blog-appearance",
            get(blog::get_appearance).put(blog::save_appearance),
        )
        .add("/api/admin/blog-comments", get(blog::list_comments))
        .add(
            "/api/admin/blog-comments/{id}/review",
            put(blog::review_comment),
        )
        .add(
            "/api/admin/content-categories",
            get(content::list_categories).post(content::create_category),
        )
        .add(
            "/api/admin/content-categories/{id}",
            get(content::get_category)
                .put(content::update_category)
                .delete(content::delete_category),
        )
        .add(
            "/api/admin/content-articles",
            get(content::list_articles).post(content::create_article),
        )
        .add(
            "/api/admin/content-articles/{id}",
            get(content::get_article)
                .put(content::update_article)
                .delete(content::delete_article),
        )
        .add(
            "/api/admin/content-articles/{id}/publish",
            post(content::publish_article),
        )
        .add(
            "/api/admin/content-articles/{id}/archive",
            post(content::archive_article),
        )
}

fn extension_routes(routes: Routes) -> Routes {
    let routes = log_setting_routes(routes);
    let routes = content_data_routes(routes);
    let routes = file_manager_routes(routes);
    let routes = static_hosting_routes(routes);
    let routes = ssh_routes(routes);
    let routes = vnc_routes(routes);
    let routes = remote_session_routes(routes);
    let routes = remote_audio_routes(routes);
    let routes = db_manager_routes(routes);
    let routes = ai_image_routes(routes);
    let routes = http_client_routes(routes);
    let routes = certificate_routes(routes);
    let routes = im_routes(routes);
    upload_routes(routes)
}

fn im_routes(routes: Routes) -> Routes {
    routes
        .add("/api/admin/im/contacts", get(im::contacts))
        .add("/api/admin/im/conversations", get(im::list))
        .add("/api/admin/im/conversations/direct", post(im::open_direct))
        .add("/api/admin/im/conversations/group", post(im::create_group))
        .add(
            "/api/admin/im/conversations/{id}",
            get(im::get).put(im::rename).delete(im::dissolve),
        )
        .add("/api/admin/im/conversations/{id}/claurst", put(im::configure_bot))
        .add("/api/admin/im/conversations/{id}/members", post(im::invite))
        .add(
            "/api/admin/im/conversations/{id}/members/{user_id}",
            delete(im::remove_member),
        )
        .add(
            "/api/admin/im/conversations/{id}/messages",
            get(im::messages).post(im::send_text),
        )
        .add(
            "/api/admin/im/conversations/{id}/files",
            post(im::send_file).layer(DefaultBodyLimit::disable()),
        )
        .add("/api/admin/im/conversations/{id}/read", post(im::mark_read))
        .add("/api/admin/im/messages/{id}/file", get(im::file))
}

fn certificate_routes(routes: Routes) -> Routes {
    routes
        .add(
            "/api/admin/certificates",
            get(certificates::list_certificates).post(certificates::create_certificate),
        )
        .add(
            "/api/admin/certificates/settings",
            get(certificates::get_settings).put(certificates::update_settings),
        )
        .add(
            "/api/admin/certificates/{id}",
            put(certificates::update_certificate).delete(certificates::delete_certificate),
        )
        .add(
            "/api/admin/certificates/{id}/issue",
            post(certificates::issue_certificate),
        )
        .add(
            "/api/admin/domain-mappings",
            get(certificates::list_mappings).post(certificates::create_mapping),
        )
        .add(
            "/api/admin/domain-mappings/runtime",
            get(certificates::runtime),
        )
        .add(
            "/api/admin/domain-mappings/tunnel/restart",
            post(certificates::restart_tunnel),
        )
        .add(
            "/api/admin/domain-mappings/{id}",
            put(certificates::update_mapping).delete(certificates::delete_mapping),
        )
        .add(
            "/api/admin/domain-mappings/{id}/sync",
            post(certificates::sync_mapping),
        )
}

fn log_setting_routes(routes: Routes) -> Routes {
    routes
        .add("/api/admin/logs", get(logs::list))
        .add("/api/admin/runtime-history/{module}", get(logs::runtime_history))
        .add("/api/admin/logs/export", get(logs::export))
        .add(
            "/api/admin/logs/retention",
            get(logs::retention).put(logs::save_retention),
        )
        .add("/api/admin/logs/retention/run", post(logs::run_retention))
        .add("/api/admin/logs/{id}", get(logs::get).delete(logs::delete))
        .add(
            "/api/admin/audit-rules",
            get(logs::audit_rules).put(logs::save_audit_rules),
        )
        .add(
            "/api/admin/settings",
            get(settings::list).post(settings::create),
        )
        .add(
            "/api/admin/settings/{id}",
            get(settings::get)
                .put(settings::update)
                .delete(settings::delete),
        )
        .add(
            "/api/admin/email-templates",
            get(email_templates::list).post(email_templates::create),
        )
        .add(
            "/api/admin/email-templates/{id}",
            get(email_templates::get)
                .put(email_templates::update)
                .delete(email_templates::delete),
        )
        .add(
            "/api/admin/email-templates/{id}/preview",
            post(email_templates::preview),
        )
        .add("/api/admin/email-templates/{id}/send", post(email_templates::send))
        .add(
            "/api/admin/email-templates/{id}/test-send",
            post(email_templates::test_send),
        )
}

fn content_data_routes(routes: Routes) -> Routes {
    routes
        .add(
            "/api/admin/chat-messages",
            get(chat_messages::list).post(chat_messages::create),
        )
        .add(
            "/api/admin/chat-messages/{id}",
            get(chat_messages::get)
                .put(chat_messages::update)
                .delete(chat_messages::delete),
        )
        .add(
            "/api/admin/chat-messages/{id}/mark-sent",
            post(chat_messages::mark_sent),
        )
        .add(
            "/api/admin/chat-messages/{id}/copy",
            post(chat_messages::copy),
        )
        .add(
            "/api/admin/dict-types",
            get(dicts::list_types).post(dicts::create_type),
        )
        .add(
            "/api/admin/dict-types/{id}",
            get(dicts::get_type)
                .put(dicts::update_type)
                .delete(dicts::delete_type),
        )
        .add("/api/admin/dict-types/{id}/items", get(dicts::list_items))
        .add("/api/admin/dict-items", post(dicts::create_item))
        .add(
            "/api/admin/dict-items/{id}",
            put(dicts::update_item).delete(dicts::delete_item),
        )
        .add(
            "/api/admin/storage-profiles",
            get(storage_profiles::list).post(storage_profiles::create),
        )
        .add(
            "/api/admin/storage-profiles/{id}",
            get(storage_profiles::get)
                .put(storage_profiles::update)
                .delete(storage_profiles::delete),
        )
        .add(
            "/api/admin/storage-profiles/{id}/buckets",
            get(storage_profiles::list_buckets).post(storage_profiles::create_bucket),
        )
        .add(
            "/api/admin/storage-profiles/{id}/test",
            post(storage_profiles::test),
        )
        .add(
            "/api/admin/storage-buckets/{id}",
            put(storage_profiles::update_bucket).delete(storage_profiles::delete_bucket),
        )
}

fn file_manager_routes(routes: Routes) -> Routes {
    routes
        .add("/api/admin/files/roots", get(file_manager::roots))
        .add("/api/admin/files/browser", get(file_manager::browser))
        .add(
            "/api/admin/files/folders",
            post(file_manager::create_folder),
        )
        .add(
            "/api/admin/files/upload",
            post(file_manager::upload).layer(DefaultBodyLimit::disable()),
        )
        .add("/api/admin/files/rename", put(file_manager::rename))
        .add("/api/admin/files/invitation", post(file_manager::invitation))
        .add("/api/admin/files/access", put(file_manager::update_access))
        .add(
            "/api/admin/files/content",
            get(file_manager::read_content).put(file_manager::update_content),
        )
        .add(
            "/api/admin/files",
            post(file_manager::create_file).delete(file_manager::delete),
        )
        .add("/api/admin/files/preview", get(file_manager::preview))
        .add("/api/admin/files/download", get(file_manager::download))
}

fn static_hosting_routes(routes: Routes) -> Routes {
    routes
        .add(
            "/api/admin/static-sites",
            get(static_hosting::list).post(static_hosting::create),
        )
        .add(
            "/api/admin/static-sites/browser",
            get(static_hosting::browser),
        )
        .add(
            "/api/admin/static-sites/folders",
            post(static_hosting::create_folder),
        )
        .add(
            "/api/admin/static-sites/upload",
            post(static_hosting::upload).layer(DefaultBodyLimit::disable()),
        )
        .add(
            "/api/admin/static-sites/files",
            delete(static_hosting::delete_file),
        )
        .add(
            "/api/admin/static-sites/{key}",
            put(static_hosting::update).delete(static_hosting::delete_site),
        )
}

/// 远程音频: listening to this machine's sound, with traffic per session.
fn remote_audio_routes(routes: Routes) -> Routes {
    // Only the anonymous metadata and ticket APIs can be read by other sites.
    // Neither endpoint uses cookies or admin credentials.
    let public_radio_cors = tower_http::cors::CorsLayer::new()
        .allow_origin(tower_http::cors::Any)
        .allow_methods([axum::http::Method::GET, axum::http::Method::POST])
        .allow_headers([axum::http::header::CONTENT_TYPE]);
    routes
        .add("/api/admin/remote-audio/status", get(remote_audio::status))
        .add(
            "/api/admin/remote-audio/music",
            get(music_radio::list).post(music_radio::create),
        )
        .add(
            "/api/admin/remote-audio/music/{slug}",
            put(music_radio::update).delete(music_radio::remove),
        )
        .add(
            "/api/admin/remote-audio/music-materials",
            get(music_radio::materials),
        )
        .add(
            "/api/admin/remote-audio/music-materials/locations",
            get(music_radio::material_locations),
        )
        .add(
            "/api/public/remote-audio/music/{slug}",
            get(music_radio::info).layer(public_radio_cors.clone()),
        )
        .add(
            "/api/public/remote-audio/music/{slug}/tune",
            get(music_radio::now)
                .post(music_radio::tune)
                .layer(public_radio_cors.clone()),
        )
        .add(
            "/api/public/remote-audio/music/{slug}/media/{id}",
            get(music_radio::media),
        )
        .add(
            "/api/admin/remote-audio/public-settings",
            get(remote_audio::public_settings).put(remote_audio::update_public_settings),
        )
        .add(
            "/api/admin/remote-audio/tickets",
            post(remote_audio::create_ticket),
        )
        .add(
            "/api/admin/remote-audio/sessions",
            get(remote_audio::list_sessions),
        )
        .add(
            "/api/admin/remote-audio/ws/{ticket}",
            get(remote_audio::listen),
        )
        .add(
            "/api/public/remote-audio/ws/{ticket}",
            get(remote_audio::listen),
        )
        .add(
            "/api/public/remote-audio/{slug}",
            get(remote_audio::public_page).layer(public_radio_cors.clone()),
        )
        .add(
            "/api/public/remote-audio/{slug}/tickets",
            post(remote_audio::create_public_ticket).layer(public_radio_cors),
        )
}

/// 数据库管理: saved connections, object browser, data grid and SQL editor.
fn db_manager_routes(routes: Routes) -> Routes {
    const BASE: &str = "/api/admin/db-manager";
    let path = |suffix: &str| format!("{BASE}{suffix}");
    routes
        .add(
            &path("/connections"),
            get(db_manager::list_connections).post(db_manager::create_connection),
        )
        .add(
            &path("/connections/test"),
            post(db_manager::test_connection),
        )
        .add(
            &path("/connections/{id}"),
            put(db_manager::update_connection).delete(db_manager::delete_connection),
        )
        .add(
            &path("/connections/{id}/connect"),
            post(db_manager::connect),
        )
        .add(
            &path("/connections/{id}/disconnect"),
            post(db_manager::disconnect),
        )
        .add(&path("/connections/{id}/schemas"), get(db_manager::schemas))
        .add(&path("/connections/{id}/objects"), get(db_manager::objects))
        .add(
            &path("/connections/{id}/structure"),
            get(db_manager::structure),
        )
        .add(&path("/connections/{id}/routine"), get(db_manager::routine))
        .add(
            &path("/connections/{id}/completion"),
            get(db_manager::completion),
        )
        .add(&path("/connections/{id}/rows"), get(db_manager::rows))
        .add(&path("/connections/{id}/export"), get(db_manager::export))
        .add(
            &path("/connections/{id}/changes"),
            post(db_manager::apply_changes),
        )
        .add(
            &path("/connections/{id}/execute"),
            post(db_manager::execute).layer(DefaultBodyLimit::max(16 * 1024 * 1024)),
        )
        .add(
            &path("/connections/{id}/sessions/{key}"),
            delete(db_manager::close_session),
        )
        .add(
            &path("/connections/{id}/sessions/{key}/cancel"),
            post(db_manager::cancel),
        )
        .add(
            &path("/history"),
            get(db_manager::history).delete(db_manager::clear_history),
        )
        .add(
            &path("/saved-queries"),
            get(db_manager::list_saved_queries).post(db_manager::create_saved_query),
        )
        .add(
            &path("/saved-queries/{id}"),
            put(db_manager::update_saved_query).delete(db_manager::delete_saved_query),
        )
}

/// 在线会话 → 远程连接: every user's SSH / VNC / RDP sessions.
fn remote_session_routes(routes: Routes) -> Routes {
    routes
        .add("/api/admin/sessions/remote", get(remote_sessions::list))
        .add(
            "/api/admin/sessions/remote/{kind}/{id}",
            delete(remote_sessions::close),
        )
}

fn ssh_routes(routes: Routes) -> Routes {
    routes
        .add("/api/admin/claurst/workspace", get(claurst::workspace).put(claurst::preferences::select))
        .add("/api/admin/claurst/settings", get(claurst::preferences::get).put(claurst::preferences::save))
        .add("/api/admin/claurst/models", get(claurst::models).post(claurst::discovery::list))
        .add("/api/admin/claurst/sessions/{id}", get(claurst::history))
        .add("/api/admin/claurst/tickets", post(claurst::ticket))
        .add("/api/admin/claurst/ws", get(claurst::connect))
        .add("/api/admin/ssh/targets", get(ssh::targets))
        .add(
            "/api/admin/ssh/sessions",
            get(ssh::sessions).post(ssh::create_session),
        )
        .add(
            "/api/admin/ssh/sessions/{id}",
            delete(ssh::close_session).put(ssh::rename_session),
        )
        .add(
            "/api/admin/ssh/sessions/{id}/files",
            get(ssh::session_files),
        )
        .add(
            "/api/admin/ssh/sessions/{id}/files/preview",
            get(ssh::preview_session_file),
        )
        .add(
            "/api/admin/ssh/sessions/{id}/tickets",
            post(ssh::create_session_ticket),
        )
        .add(
            "/api/admin/ssh/sessions/{id}/ws/{ticket}",
            get(ssh::session_ws),
        )
        .add("/api/admin/ssh/tickets", post(ssh::create_ticket))
        .add("/api/admin/ssh/sessions/{ticket}/ws", get(ssh::terminal_ws))
}

fn vnc_routes(routes: Routes) -> Routes {
    routes
        .add(
            "/api/admin/remote-browser/status",
            get(remote_browser::status),
        )
        .add(
            "/api/admin/remote-browser/install",
            post(remote_browser::install),
        )
        .add(
            "/api/admin/remote-browser/tickets",
            post(remote_browser::ticket),
        )
        .add(
            "/api/admin/remote-browser/workspace",
            get(remote_browser::workspace),
        )
        .add(
            "/api/admin/remote-browser/diagnostics",
            post(remote_browser::diagnostics),
        )
        .add(
            "/api/admin/remote-browser/settings",
            axum::routing::put(remote_browser::save_settings),
        )
        .add(
            "/api/admin/remote-browser/instances/{id}/close",
            post(remote_browser::close_instance),
        )
        .add(
            "/api/admin/remote-browser/instances/{id}",
            axum::routing::delete(remote_browser::remove_instance),
        )
        .add("/api/admin/remote-browser/ws", get(remote_browser::connect))
        .add("/api/admin/vnc/targets", get(vnc::targets))
        .add(
            "/api/admin/rdp/targets",
            get(rdp::targets).put(rdp::save_targets),
        )
        .add("/api/admin/rdp/tickets", post(rdp::create_ticket))
        .add("/api/admin/rdp/sessions", get(rdp::sessions))
        .add("/api/admin/rdp/sessions/{id}", delete(rdp::close_session))
        .add("/api/admin/rdp/gateway", get(rdp::gateway_status))
        .add(
            "/api/admin/rdp/credentials/{key}",
            get(rdp::credential_status).delete(rdp::delete_credentials),
        )
        .add("/api/admin/rdp/ws/{token}", get(rdp::connect))
        .add(
            "/api/admin/vnc/credentials",
            put(vnc::save_credentials).delete(vnc::delete_credentials),
        )
        .add(
            "/api/admin/vnc/sessions",
            get(vnc::sessions).post(vnc::create_session),
        )
        .add("/api/admin/vnc/sessions/{id}", delete(vnc::close_session))
        .add(
            "/api/admin/vnc/sessions/{id}/tickets",
            post(vnc::create_session_ticket),
        )
        .add(
            "/api/admin/vnc/sessions/{id}/ws/{ticket}",
            get(vnc::session_ws),
        )
}

fn ai_image_routes(routes: Routes) -> Routes {
    routes
        .add("/api/image-api/generations", post(image_api::generate))
        .add(
            "/api/image-api/images/generations",
            post(image_api::generate_direct),
        )
        .add(
            "/api/image-api/images/edits",
            post(image_api::edit_direct).layer(DefaultBodyLimit::disable()),
        )
        .add(
            "/api/admin/ai-images/configs",
            get(ai_images::list_configs).post(ai_images::create_config),
        )
        .add(
            "/api/admin/ai-images/configs/{key}",
            put(ai_images::update_config).delete(ai_images::delete_config),
        )
        .add(
            "/api/admin/ai-images/generations",
            get(ai_images::list_generations)
                .post(ai_images::create_generation)
                .layer(DefaultBodyLimit::disable()),
        )
        .add(
            "/api/admin/ai-images/generations/{id}/preview",
            get(ai_images::preview_generation),
        )
        .add(
            "/api/admin/ai-images/generations/{id}/download",
            get(ai_images::download_generation),
        )
}

fn http_client_routes(routes: Routes) -> Routes {
    routes
        .add(
            "/api/admin/http-client/config",
            get(http_client::get_config).put(http_client::update_config),
        )
        .add(
            "/api/admin/http-client/test",
            post(http_client::test_request),
        )
        .add(
            "/api/admin/http-client/requests",
            get(http_client::list_requests).post(http_client::create_request),
        )
        .add(
            "/api/admin/http-client/requests/{id}",
            get(http_client::get_request)
                .put(http_client::update_request)
                .delete(http_client::delete_request),
        )
        .add(
            "/api/admin/http-client/requests/{id}/send",
            post(http_client::send_request),
        )
        .add(
            "/api/admin/http-client/runs",
            get(http_client::list_runs).post(http_client::send_ad_hoc_request),
        )
        .add(
            "/api/admin/http-client/runs/{id}",
            get(http_client::get_run),
        )
        .add(
            "/api/admin/http-client/runs/{id}/download",
            get(http_client::download_run_result),
        )
        .add(
            "/api/admin/http-client/parse-import",
            post(http_client::parse_import),
        )
}

fn upload_routes(routes: Routes) -> Routes {
    routes
        .add(
            "/api/file-api/uploads",
            post(uploads::file_api_create).layer(DefaultBodyLimit::disable()),
        )
        .add(
            "/api/admin/uploads",
            get(uploads::list)
                .post(uploads::create)
                .layer(DefaultBodyLimit::disable()),
        )
        .add(
            "/api/admin/uploads/tasks",
            get(uploads::list_tasks).post(uploads::create_task),
        )
        .add(
            "/api/admin/uploads/tasks/{id}/chunks/{chunk_index}",
            post(uploads::upload_task_chunk).layer(DefaultBodyLimit::disable()),
        )
        .add(
            "/api/admin/uploads/tasks/{id}/complete",
            post(uploads::complete_task),
        )
        .add(
            "/api/admin/uploads/{id}",
            get(uploads::get)
                .put(uploads::update)
                .delete(uploads::delete),
        )
        .add("/api/admin/uploads/browser", get(uploads::browser))
        .add(
            "/api/admin/uploads/local-content",
            get(uploads::local_content),
        )
        .add("/api/admin/uploads/folders", post(uploads::create_folder))
        .add("/api/admin/uploads/files", post(uploads::create_file))
        .add(
            "/api/admin/uploads/import-object",
            post(uploads::import_object),
        )
        .add(
            "/api/admin/uploads/import-objects",
            post(uploads::import_objects),
        )
        .add("/api/admin/uploads/{id}/rename", put(uploads::rename))
        .add(
            "/api/admin/uploads/{id}/content",
            get(uploads::read_content).put(uploads::update_content),
        )
        .add("/api/admin/uploads/{id}/preview", get(uploads::preview))
        .add("/api/admin/uploads/{id}/download", get(uploads::download))
}
