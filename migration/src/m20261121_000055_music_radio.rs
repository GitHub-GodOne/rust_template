use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(Radio::Table)
                    .if_not_exists()
                    .col(
                        ColumnDef::new(Radio::Slug)
                            .string_len(64)
                            .not_null()
                            .primary_key(),
                    )
                    .col(ColumnDef::new(Radio::Title).string_len(80).not_null())
                    .col(ColumnDef::new(Radio::Enabled).boolean().not_null())
                    .col(ColumnDef::new(Radio::PasswordHash).text().not_null())
                    .col(ColumnDef::new(Radio::Playlist).text().not_null())
                    .col(ColumnDef::new(Radio::StartedMs).big_integer().not_null())
                    .col(ColumnDef::new(Radio::Revision).string_len(36).not_null())
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(Table::drop().table(Radio::Table).to_owned())
            .await
    }
}

#[derive(DeriveIden)]
enum Radio {
    #[sea_orm(iden = "music_radio_stations")]
    Table,
    Slug,
    Title,
    Enabled,
    PasswordHash,
    Playlist,
    StartedMs,
    Revision,
}
