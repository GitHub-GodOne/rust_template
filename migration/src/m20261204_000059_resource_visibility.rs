use crate::data::{count, exists, insert_with_fixture_id};
use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;
const SETTING: &str = "im.max_message_chars";

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let table = Alias::new("resource_visibility_rules");
        manager
            .create_table(
                Table::create()
                    .table(table.clone())
                    .col(ColumnDef::new(Alias::new("role_id")).integer().not_null())
                    .col(ColumnDef::new(Alias::new("resource")).string().not_null())
                    .col(ColumnDef::new(Alias::new("scope")).string().not_null())
                    .primary_key(
                        Index::create()
                            .col(Alias::new("role_id"))
                            .col(Alias::new("resource")),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .from(table, Alias::new("role_id"))
                            .to(Alias::new("roles"), Alias::new("id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;
        if count(manager, "system_settings").await? != 0
            && !exists(manager, "system_settings", "key", SETTING).await?
        {
            insert_with_fixture_id(
                manager,
                "system_settings",
                51,
                vec![
                    "key",
                    "name",
                    "group_key",
                    "value",
                    "value_type",
                    "default_value",
                    "description",
                    "is_public",
                    "is_builtin",
                    "is_encrypted",
                    "sort_order",
                ],
                vec![
                    SETTING.into(),
                    "在线聊天单条消息字数上限".into(),
                    "im".into(),
                    "5000".into(),
                    "number".into(),
                    "5000".into(),
                    "可设置 1 至 100000 个字符".into(),
                    false.into(),
                    true.into(),
                    false.into(),
                    200.into(),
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
                    .from_table(Alias::new("system_settings"))
                    .and_where(Expr::col(Alias::new("key")).eq(SETTING))
                    .to_owned(),
            )
            .await?;
        manager
            .drop_table(
                Table::drop()
                    .table(Alias::new("resource_visibility_rules"))
                    .to_owned(),
            )
            .await
    }
}
