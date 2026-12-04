use sea_orm_migration::{prelude::*, sea_orm::DatabaseBackend};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let db = manager.get_connection();
        // The public blog uses the application's PostgreSQL pool.
        if db.get_database_backend() == DatabaseBackend::Postgres {
            db.execute_unprepared(
                "CREATE TABLE IF NOT EXISTS blog_comments (
                    id bigserial PRIMARY KEY,
                    article_id integer NOT NULL REFERENCES content_articles(id) ON DELETE CASCADE,
                    author varchar(48) NOT NULL,
                    body varchar(2000) NOT NULL,
                    state text NOT NULL DEFAULT 'pending' CHECK (state IN ('pending','approved','rejected')),
                    created_at timestamptz NOT NULL DEFAULT now()
                 );
                 CREATE INDEX IF NOT EXISTS blog_comments_article_state
                    ON blog_comments(article_id, state, id DESC);
                 CREATE INDEX IF NOT EXISTS blog_comments_review_order ON blog_comments(state, id DESC);
                 CREATE TABLE IF NOT EXISTS blog_preferences (
                    id integer PRIMARY KEY CHECK (id = 1),
                    theme text NOT NULL DEFAULT 'journal'
                 );
                 INSERT INTO blog_preferences(id) VALUES (1) ON CONFLICT (id) DO NOTHING;",
            )
            .await?;
        }
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let db = manager.get_connection();
        if db.get_database_backend() == DatabaseBackend::Postgres {
            // The standalone blog may have created blog_comments and its article index.
            db.execute_unprepared(
                "DROP INDEX IF EXISTS blog_comments_review_order;
                 DROP TABLE IF EXISTS blog_preferences;",
            )
            .await?;
        }
        Ok(())
    }
}
