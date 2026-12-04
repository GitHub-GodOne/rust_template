use async_trait::async_trait;
use loco_rs::{
    app::{AppContext, Hooks},
    bgworker::Queue,
    boot::{create_app, run_app, BootResult, StartMode},
    config::Config,
    controller::{middleware::MiddlewareLayer, AppRoutes},
    environment::Environment,
    Result,
};
use migration::Migrator;
use std::path::Path;

use crate::controllers;

/// Embedded and standalone listeners use the same Loco hooks and public routes.
pub async fn router(ctx: &AppContext) -> Result<axum::Router> {
    run_app::<App>(&StartMode::ServerOnly, ctx.clone())
        .await?
        .router
        .ok_or_else(|| loco_rs::Error::Message("博客路由未初始化".into()))
}

pub struct App;
#[async_trait]
impl Hooks for App {
    fn app_name() -> &'static str {
        env!("CARGO_CRATE_NAME")
    }

    fn app_version() -> String {
        format!(
            "{} ({})",
            env!("CARGO_PKG_VERSION"),
            option_env!("BUILD_SHA")
                .or(option_env!("GITHUB_SHA"))
                .unwrap_or("dev")
        )
    }

    async fn boot(
        mode: StartMode,
        environment: &Environment,
        mut config: Config,
    ) -> Result<BootResult> {
        config.database.dangerously_recreate = false;
        config.database.dangerously_truncate = false;
        config.queue = None;
        config.mailer = None;
        config.cache = Default::default();
        create_app::<Self, Migrator>(mode, environment, config).await
    }

    fn middlewares(_ctx: &AppContext) -> Vec<Box<dyn MiddlewareLayer>> {
        // The shared config can contain admin-only middleware and static directories.
        Vec::new()
    }

    fn routes(_ctx: &AppContext) -> AppRoutes {
        AppRoutes::empty().add_route(controllers::routes())
    }
    async fn after_routes(router: axum::Router, ctx: &AppContext) -> Result<axum::Router> {
        controllers::configure(router, ctx)
    }
    async fn connect_workers(_ctx: &AppContext, _queue: &Queue) -> Result<()> {
        Ok(())
    }
    fn register_tasks(_tasks: &mut loco_rs::task::Tasks) {}

    async fn truncate(_ctx: &AppContext) -> Result<()> {
        Ok(())
    }
    async fn seed(_ctx: &AppContext, _base: &Path) -> Result<()> {
        Ok(())
    }
}
