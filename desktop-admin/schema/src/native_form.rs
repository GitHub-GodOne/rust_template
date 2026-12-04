#[derive(Clone, Copy)]
pub enum Input {
    Text,
    Note,
    Password,
    Optional,
    OptionalId,
}
use Input::{Note, Optional, OptionalId, Password, Text};
pub type Field = (&'static str, &'static str, Input);
pub struct Form {
    pub title: &'static str,
    pub permission: &'static str,
    pub fields: &'static [Field],
}

pub fn for_resource(key: &str) -> Option<Form> {
    let (title, permission, fields): (_, _, &'static [Field]) = match key {
        "work-orders" => (
            "新建工单",
            "system:work_order:create",
            &[("title", "标题", Text), ("description", "问题描述", Note)],
        ),
        "users" => (
            "新建用户",
            "system:user:create",
            &[
                ("name", "用户名", Text),
                ("email", "邮箱", Text),
                ("password", "初始密码", Password),
                ("tenant_id", "租户 ID（可选）", OptionalId),
            ],
        ),
        "roles" => (
            "新建角色",
            "system:role:create",
            &[
                ("name", "角色名称", Text),
                ("code", "角色编码", Text),
                ("description", "说明（可选）", Optional),
                ("tenant_id", "租户 ID（可选）", OptionalId),
            ],
        ),
        "tenants" => (
            "新建租户",
            "system:tenant:create",
            &[
                ("name", "租户名称", Text),
                ("code", "租户编码", Text),
                ("description", "说明（可选）", Optional),
            ],
        ),
        "departments" => (
            "新建部门",
            "system:department:create",
            &[
                ("name", "部门名称", Text),
                ("code", "部门编码", Text),
                ("tenant_id", "租户 ID（可选）", OptionalId),
                ("parent_id", "上级部门 ID（可选）", OptionalId),
            ],
        ),
        "permissions" => (
            "新建权限",
            "system:permission:create",
            &[
                ("name", "权限名称", Text),
                ("code", "权限编码", Text),
                ("group_name", "权限组", Text),
                ("description", "说明（可选）", Optional),
            ],
        ),
        "menus" => (
            "新建菜单",
            "system:menu:create",
            &[
                ("title", "菜单标题", Text),
                ("path", "页面路径（可选）", Optional),
                ("permission_code", "所需权限（可选）", Optional),
                ("parent_id", "上级菜单 ID（可选）", OptionalId),
            ],
        ),
        "chat-messages" => (
            "新建消息素材",
            "system:chat:create",
            &[("title", "标题", Text), ("content", "内容", Note)],
        ),
        _ => return None,
    };
    Some(Form {
        title,
        permission,
        fields,
    })
}
