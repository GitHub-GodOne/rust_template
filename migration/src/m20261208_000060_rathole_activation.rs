use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .alter_table(
                Table::alter()
                    .table(Alias::new("rathole_profiles"))
                    .add_column(
                        ColumnDef::new(Alias::new("activate_at")).timestamp_with_time_zone(),
                    )
                    .add_column(ColumnDef::new(Alias::new("pending_config")).json_binary())
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("idx_rathole_activate_at")
                    .table(Alias::new("rathole_profiles"))
                    .col(Alias::new("activate_at"))
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .alter_table(
                Table::alter()
                    .table(Alias::new("rathole_profiles"))
                    .drop_column(Alias::new("pending_config"))
                    .drop_column(Alias::new("activate_at"))
                    .to_owned(),
            )
            .await
    }
}
