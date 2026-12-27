use crate::data::{count, exists, insert_with_fixture_id};
use sea_orm_migration::prelude::*;
#[derive(DeriveMigrationName)]
pub struct Migration;
const ITEMS: &[(i32, &str, &str, &str)] = &[
    (
        191,
        "system:claurst:list",
        "查看Claurst",
        "查看个人编程会话与模型目录",
    ),
    (
        192,
        "system:claurst:connect",
        "使用Claurst",
        "在服务器上运行 Claurst 命令和工具，仅限超级管理员",
    ),
];
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        if count(m, "permissions").await? > 0 {
            for (id, code, name, desc) in ITEMS {
                if !exists(m, "permissions", "code", *code).await? {
                    insert_with_fixture_id(
                        m,
                        "permissions",
                        *id,
                        vec!["name", "code", "group_name", "description"],
                        vec![
                            (*name).into(),
                            (*code).into(),
                            "system:claurst".into(),
                            (*desc).into(),
                        ],
                    )
                    .await?;
                }
            }
        }
        if exists(m, "menus", "id", 43).await?
            && !exists(m, "menus", "path", "/admin/system/claurst").await?
        {
            insert_with_fixture_id(
                m,
                "menus",
                53,
                vec![
                    "parent_id",
                    "title",
                    "path",
                    "icon",
                    "permission_code",
                    "sort_order",
                    "visible",
                    "enabled",
                ],
                vec![
                    43.into(),
                    "Claurst".into(),
                    "/admin/system/claurst".into(),
                    "code".into(),
                    "system:claurst:list".into(),
                    33.into(),
                    true.into(),
                    true.into(),
                ],
            )
            .await?;
        }
        Ok(())
    }
    async fn down(&self, m: &SchemaManager) -> Result<(), DbErr> {
        m.exec_stmt(
            Query::delete()
                .from_table(Alias::new("menus"))
                .and_where(Expr::col(Alias::new("path")).eq("/admin/system/claurst"))
                .to_owned(),
        )
        .await?;
        m.exec_stmt(
            Query::delete()
                .from_table(Alias::new("permissions"))
                .and_where(
                    Expr::col(Alias::new("code"))
                        .is_in(ITEMS.iter().map(|x| x.1).collect::<Vec<_>>()),
                )
                .to_owned(),
        )
        .await
    }
}
