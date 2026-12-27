//! SeaORM derives names from the build host's file!() path using the target's
//! path rules. On Linux, backslashes in Windows build paths survive file_stem().
//! Normalize only the compiled names and keep SeaORM's database checks intact.
use sea_orm_migration::prelude::*;

fn basename(name: &str) -> &str {
    name.rsplit(['/', '\\']).next().unwrap_or(name)
}

pub(super) fn portable(migration: Box<dyn MigrationTrait>) -> Box<dyn MigrationTrait> {
    if migration.name().contains(['/', '\\']) {
        Box::new(PortableMigration(migration))
    } else {
        migration
    }
}

struct PortableMigration(Box<dyn MigrationTrait>);

impl MigrationName for PortableMigration {
    fn name(&self) -> &str {
        basename(self.0.name())
    }
}

#[async_trait::async_trait]
impl MigrationTrait for PortableMigration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        self.0.up(manager).await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        self.0.down(manager).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Migrator;
    use std::collections::HashSet;

    #[test]
    fn build_directory_is_never_part_of_a_version() {
        let version = "m20261216_000063_remote_browser";
        for prefix in [
            "",
            "migration/src/",
            r"migration\src\",
            r"C:\build/migration\src\",
        ] {
            let path = format!("{prefix}{version}.rs");
            assert_eq!(
                basename(sea_orm_migration::util::get_file_stem(&path)),
                version
            );
        }
    }

    #[test]
    fn registry_preserves_unique_database_versions() {
        let migrations = Migrator::migrations();
        let mut names = HashSet::new();
        for migration in &migrations {
            let name = migration.name();
            assert!(
                !name.contains(['/', '\\']),
                "unexpected migration path {name}"
            );
            assert!(names.insert(name), "duplicate migration {name}");
        }
        for version in [
            "m20220101_000001_users",
            "m20261122_000056_upload_bucket_keys",
            "m20261208_000060_rathole_activation",
            "m20261216_000063_remote_browser",
        ] {
            assert!(names.contains(version), "missing migration {version}");
        }
    }
}
