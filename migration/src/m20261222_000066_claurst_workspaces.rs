use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        m.create_table(
            Table::create()
                .table(Alias::new("claurst_preferences"))
                .col(
                    ColumnDef::new(Alias::new("id"))
                        .string_len(64)
                        .primary_key()
                        .not_null(),
                )
                .col(ColumnDef::new(Alias::new("value")).text().not_null())
                .to_owned(),
        )
        .await?;
        m.alter_table(
            Table::alter()
                .table(Alias::new("im_conversations"))
                .add_column(
                    ColumnDef::new(Alias::new("claurst_enabled"))
                        .boolean()
                        .not_null()
                        .default(false),
                )
                .to_owned(),
        )
        .await
    }
    async fn down(&self, m: &SchemaManager) -> Result<(), DbErr> {
        m.alter_table(
            Table::alter()
                .table(Alias::new("im_conversations"))
                .drop_column(Alias::new("claurst_enabled"))
                .to_owned(),
        )
        .await?;
        m.drop_table(
            Table::drop()
                .table(Alias::new("claurst_preferences"))
                .to_owned(),
        )
        .await
    }
}
