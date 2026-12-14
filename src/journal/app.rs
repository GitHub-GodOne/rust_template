use super::{
    config::BlogConfig,
    controllers,
    sites::{self, Registry},
};
use crate::errors::{ApiError, ApiResult};
use loco_rs::app::AppContext;
use sqlx::PgPool;

/// Build one public router. The admin middleware and routes are never mounted.
pub async fn router_for(ctx: &AppContext, site_id: i32) -> ApiResult<axum::Router> {
    let db = sites::pool(ctx)?;
    let site = sites::load(db, &sites::defaults(ctx)?)
        .await?
        .into_iter()
        .find(|s| s.id == site_id)
        .ok_or_else(|| ApiError::not_found("站点不存在"))?;
    let (_, rx) = tokio::sync::watch::channel(Some(controllers::context(db, &site)));
    Ok(controllers::configure(rx))
}

pub async fn router(ctx: &AppContext) -> ApiResult<axum::Router> {
    router_for(ctx, 1).await
}

/// The optional reader-only process observes site edits made by the admin server.
pub async fn serve(db: &PgPool, config: &BlogConfig) -> anyhow::Result<()> {
    let mut running = Registry::default();
    let mut ticks = tokio::time::interval(std::time::Duration::from_secs(3));
    let shutdown = loco_rs::boot::shutdown_signal();
    tokio::pin!(shutdown);
    loop {
        tokio::select! {
            ()=&mut shutdown=>break,
            _=ticks.tick()=>match sites::load(db,config).await{
                Ok(sites)=>running.sync(db,sites).await,
                Err(err)=>tracing::error!(reason=err.message(),"could not reload blog sites"),
            }
        }
    }
    running.shutdown().await;
    Ok(())
}
