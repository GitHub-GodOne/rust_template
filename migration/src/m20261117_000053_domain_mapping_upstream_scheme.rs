use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

/// Allows domain mappings to forward to either HTTP or HTTPS upstreams.
/// Existing mappings keep their previous HTTP behaviour.
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .alter_table(
                Table::alter()
                    .table(Alias::new("domain_mappings"))
                    .add_column(
                        ColumnDef::new(Alias::new("upstream_scheme"))
                            .string_len(8)
                            .not_null()
                            .default("http")
                            .to_owned(),
                    )
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .alter_table(
                Table::alter()
                    .table(Alias::new("domain_mappings"))
                    .drop_column(Alias::new("upstream_scheme"))
                    .to_owned(),
            )
            .await
    }
}
