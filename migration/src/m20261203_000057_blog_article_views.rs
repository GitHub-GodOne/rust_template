use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let table = Alias::new("blog_article_views");
        let article_id = Alias::new("article_id");
        manager
            .create_table(
                Table::create()
                    .if_not_exists()
                    .table(table.clone())
                    .col(ColumnDef::new(article_id.clone()).integer().primary_key())
                    .col(ColumnDef::new(Alias::new("views")).big_integer().not_null())
                    .foreign_key(
                        ForeignKey::create()
                            .from(table, article_id)
                            .to(Alias::new("content_articles"), Alias::new("id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(
                Table::drop()
                    .table(Alias::new("blog_article_views"))
                    .to_owned(),
            )
            .await
    }
}
