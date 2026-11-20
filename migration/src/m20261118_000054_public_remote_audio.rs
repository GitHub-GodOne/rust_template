use sea_orm_migration::prelude::*;

use crate::data::{count, exists, insert_with_fixture_id};

#[derive(DeriveMigrationName)]
pub struct Migration;

const PATH: &str = "/api/public/remote-audio/";

/// Protects public ticket/password attempts without changing the audio schema;
/// page settings are stored as built-in system settings on first save.
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        if count(manager, "rate_limit_rules").await? > 0
            && !exists(
                manager,
                "rate_limit_rules",
                "path_pattern",
                format!("{PATH}*"),
            )
            .await?
        {
            insert_with_fixture_id(
                manager,
                "rate_limit_rules",
                2,
                vec![
                    "name",
                    "scope",
                    "path_pattern",
                    "method",
                    "limit_count",
                    "window_seconds",
                    "enabled",
                    "description",
                ],
                vec![
                    "公开音频访问保护".into(),
                    "ip".into(),
                    format!("{PATH}*").into(),
                    "POST".into(),
                    10.into(),
                    60.into(),
                    true.into(),
                    "同一 IP 每分钟最多申请 10 次公开音频票据".into(),
                ],
            )
            .await?;
        }
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .exec_stmt(
                Query::delete()
                    .from_table(Alias::new("rate_limit_rules"))
                    .and_where(Expr::col(Alias::new("path_pattern")).eq(format!("{PATH}*")))
                    .to_owned(),
            )
            .await
    }
}
