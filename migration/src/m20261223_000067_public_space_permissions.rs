use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let db = manager.get_connection();
        if db.get_database_backend() != sea_orm::DatabaseBackend::Postgres {
            return Ok(());
        }
        db.execute_unprepared(
            r#"
            ALTER TABLE public_spaces ADD COLUMN permissions JSONB NOT NULL DEFAULT '{}';
            ALTER TABLE public_space_messages
                ADD COLUMN kind TEXT NOT NULL DEFAULT 'text',
                ADD COLUMN file_name TEXT,
                ADD COLUMN size_bytes BIGINT;
            CREATE TABLE public_space_attachments (
                message_id INTEGER PRIMARY KEY REFERENCES public_space_messages(id) ON DELETE CASCADE,
                media_type TEXT NOT NULL,
                body BYTEA NOT NULL
            );
            CREATE TABLE public_space_entries (
                space_id INTEGER NOT NULL REFERENCES public_spaces(id) ON DELETE CASCADE,
                fingerprint TEXT NOT NULL,
                path TEXT NOT NULL,
                directory BOOLEAN NOT NULL,
                identity TEXT NOT NULL DEFAULT '',
                PRIMARY KEY(space_id, fingerprint, path)
            );
        "#,
        ).await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let db = manager.get_connection();
        if db.get_database_backend() != sea_orm::DatabaseBackend::Postgres {
            return Ok(());
        }
        db.execute_unprepared(
            "DROP TABLE public_space_entries;
             DROP TABLE public_space_attachments;
             ALTER TABLE public_space_messages DROP COLUMN kind, DROP COLUMN file_name, DROP COLUMN size_bytes;
             ALTER TABLE public_spaces DROP COLUMN permissions;",
        ).await?;
        Ok(())
    }
}
