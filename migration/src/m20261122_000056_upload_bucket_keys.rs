use sea_orm_migration::{
    prelude::*,
    sea_orm::{DatabaseBackend, Statement},
};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let db = manager.get_connection();
        if db.get_database_backend() == DatabaseBackend::Postgres {
            db.execute_unprepared(
                "ALTER TABLE upload_files DROP CONSTRAINT upload_files_object_key_key;
                 CREATE UNIQUE INDEX idx_upload_files_active_bucket_key
                 ON upload_files (COALESCE(storage_bucket_id, 0), object_key) WHERE status <> 'deleted';"
            ).await?;
        }
        rewrite_uploaded_keys(manager, false).await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let db = manager.get_connection();
        rewrite_uploaded_keys(manager, true).await?;
        if db.get_database_backend() == DatabaseBackend::Postgres {
            db.execute_unprepared(
                "ALTER TABLE upload_files ADD CONSTRAINT upload_files_object_key_key UNIQUE (object_key);
                 DROP INDEX idx_upload_files_active_bucket_key;"
            ).await?;
        }
        Ok(())
    }
}

// Older uploads used Path::from, which encodes punctuation and non-ASCII text
// into the key itself. Imported objects already contain the literal bucket key.
async fn rewrite_uploaded_keys(manager: &SchemaManager<'_>, downgrade: bool) -> Result<(), DbErr> {
    use object_store::path::Path;
    let db = manager.get_connection();
    let backend = db.get_database_backend();
    let select = Statement::from_string(
        backend,
        "SELECT id, object_key FROM upload_files WHERE storage = 's3_compatible' AND sha256 <> ''",
    );
    for row in db.query_all(select).await? {
        let key: String = row.try_get("", "object_key")?;
        let id: i32 = row.try_get("", "id")?;
        let new_key = if downgrade {
            let decoded = Path::from_url_path(&key).map_err(|e| DbErr::Migration(e.to_string()))?;
            if Path::from(decoded.as_ref()).as_ref() != key {
                return Err(DbErr::Migration(format!(
                    "The previous storage format cannot address material {id}"
                )));
            }
            decoded.to_string()
        } else {
            Path::from(key.as_str()).to_string()
        };
        if new_key == key {
            continue;
        }
        let (prefix, name) = new_key
            .rsplit_once('/')
            .map_or((None, new_key.as_str()), |(dir, name)| {
                (Some(format!("{dir}/")), name)
            });
        let mut update = Query::update();
        update
            .table(Alias::new("upload_files"))
            .values([
                (Alias::new("object_key"), new_key.clone().into()),
                (Alias::new("prefix"), prefix.into()),
                (Alias::new("filename"), name.into()),
            ])
            .and_where(Expr::col(Alias::new("id")).eq(id));
        db.execute(backend.build(&update)).await?;
    }
    Ok(())
}
