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
            CREATE TABLE public_spaces (
                id SERIAL PRIMARY KEY,
                name TEXT NOT NULL,
                slug TEXT NOT NULL UNIQUE,
                kind TEXT NOT NULL CHECK(kind IN ('chat','library','files')),
                target TEXT NOT NULL,
                fingerprint TEXT NOT NULL,
                include_private BOOLEAN NOT NULL DEFAULT FALSE,
                password_hash TEXT,
                on_main BOOLEAN NOT NULL DEFAULT TRUE,
                port INTEGER CHECK(port BETWEEN 1024 AND 65535),
                enabled BOOLEAN NOT NULL DEFAULT TRUE,
                revision INTEGER NOT NULL DEFAULT 1,
                created_by INTEGER NOT NULL,
                created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
                updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
                CHECK (port IS NOT NULL OR on_main)
            );
            CREATE UNIQUE INDEX public_spaces_active_port ON public_spaces(port) WHERE enabled;
            CREATE TABLE public_space_messages (
                id SERIAL PRIMARY KEY,
                space_id INTEGER NOT NULL REFERENCES public_spaces(id) ON DELETE CASCADE,
                sender_id INTEGER NOT NULL,
                sender_name TEXT NOT NULL,
                content TEXT NOT NULL,
                created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
            );
            CREATE INDEX public_space_messages_history ON public_space_messages(space_id,id);
        "#,
        )
        .await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared(
                "DROP TABLE IF EXISTS public_space_messages; DROP TABLE IF EXISTS public_spaces;",
            )
            .await?;
        Ok(())
    }
}
