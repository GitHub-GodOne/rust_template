use sea_orm_migration::{prelude::*, sea_orm::DatabaseBackend};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        let db = m.get_connection();
        if db.get_database_backend() != DatabaseBackend::Postgres {
            // Non-PostgreSQL installations only use the legacy admin content endpoints.
            for table in ["content_categories", "content_articles"] {
                db.execute_unprepared(&format!(
                    "ALTER TABLE {table} ADD COLUMN site_id INTEGER NOT NULL DEFAULT 1"
                ))
                .await?;
            }
            return Ok(());
        }
        db.execute_unprepared(r#"
            CREATE TABLE blog_sites (
                id serial PRIMARY KEY,
                name varchar(80) NOT NULL CHECK (length(btrim(name))>0),
                theme text NOT NULL DEFAULT 'journal',
                binding text,
                port integer UNIQUE CHECK(port BETWEEN 1 AND 65535),
                public_url text,
                enabled boolean,
                CHECK ((id=1 AND port IS NULL AND binding IS NULL AND enabled IS NULL)
                    OR (port IS NOT NULL AND binding IS NOT NULL AND enabled IS NOT NULL))
            );
            -- The first site inherits the actual environment file, not a hardcoded port.
            INSERT INTO blog_sites(name,theme)
                VALUES ('时序手记',coalesce((SELECT theme FROM blog_preferences WHERE id=1),'journal'));
            DROP TABLE blog_preferences;
            ALTER TABLE content_categories ADD COLUMN site_id integer NOT NULL DEFAULT 1 REFERENCES blog_sites(id);
            ALTER TABLE content_articles ADD COLUMN site_id integer NOT NULL DEFAULT 1 REFERENCES blog_sites(id);
            ALTER TABLE content_categories DROP CONSTRAINT IF EXISTS content_categories_slug_key,
                ADD CONSTRAINT category_site_slug UNIQUE(site_id,slug),
                ADD CONSTRAINT category_site_id UNIQUE(site_id,id);
            ALTER TABLE content_articles DROP CONSTRAINT IF EXISTS content_articles_slug_key,
                ADD CONSTRAINT article_site_slug UNIQUE(site_id,slug),
                ADD CONSTRAINT article_site_category FOREIGN KEY(site_id,category_id)
                    REFERENCES content_categories(site_id,id);
            CREATE INDEX article_site_publication ON content_articles(site_id,status,published_at DESC,id DESC);
        "#).await?;
        Ok(())
    }

    async fn down(&self, m: &SchemaManager) -> Result<(), DbErr> {
        let db = m.get_connection();
        if db.get_database_backend() == DatabaseBackend::Postgres {
            // Never silently merge multiple sites during a downgrade.
            db.execute_unprepared(r#"
                DO $$ BEGIN
                    IF EXISTS (SELECT 1 FROM blog_sites WHERE id<>1) THEN
                        RAISE EXCEPTION 'Cannot downgrade with multiple blogs';
                    END IF;
                END $$;
                CREATE TABLE blog_preferences(id integer PRIMARY KEY CHECK(id=1),theme text NOT NULL DEFAULT 'journal');
                INSERT INTO blog_preferences SELECT id,theme FROM blog_sites WHERE id=1;
                ALTER TABLE content_articles DROP COLUMN site_id, ADD UNIQUE(slug);
                ALTER TABLE content_categories DROP COLUMN site_id, ADD UNIQUE(slug);
                DROP TABLE blog_sites;
            "#).await?;
        } else {
            for table in ["content_articles", "content_categories"] {
                db.execute_unprepared(&format!("ALTER TABLE {table} DROP COLUMN site_id"))
                    .await?;
            }
        }
        Ok(())
    }
}
