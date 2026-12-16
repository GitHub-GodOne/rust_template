use crate::data::{count, exists, insert_with_fixture_id};
use sea_orm_migration::prelude::*;
#[derive(DeriveMigrationName)]
pub struct Migration;
const ITEMS: &[(i32, &str, &str, &str)] = &[
    (
        189,
        "system:remote_browser:list",
        "查看远程浏览器",
        "查看服务器浏览器的可用状态",
    ),
    (
        190,
        "system:remote_browser:connect",
        "使用远程浏览器",
        "使用服务器的网络访问网页并操作独立浏览器",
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
                            "system:remote_browser".into(),
                            (*desc).into(),
                        ],
                    )
                    .await?;
                }
            }
        }
        if exists(m, "menus", "id", 43).await?
            && !exists(m, "menus", "path", "/admin/system/remote-browser").await?
        {
            insert_with_fixture_id(
                m,
                "menus",
                52,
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
                    "远程浏览器".into(),
                    "/admin/system/remote-browser".into(),
                    "global".into(),
                    "system:remote_browser:list".into(),
                    32.into(),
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
                .and_where(Expr::col(Alias::new("path")).eq("/admin/system/remote-browser"))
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
