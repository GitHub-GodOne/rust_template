//! The server owns authorization. This catalog describes native views and their display fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Page,
    List,
    Tree,
    One,
    Roots,
}

pub struct Resource {
    pub group: &'static str,
    pub key: &'static str,
    pub title: &'static str,
    pub permission: &'static str,
    pub endpoint: &'static str,
    pub shape: Shape,
    pub fields: &'static [(&'static str, &'static str)],
}

pub const FILE_FIELDS: &[(&str, &str)] = &[
    ("name", "文件名称"),
    ("size_bytes", "字节数"),
    ("visibility", "可见性"),
    ("updated_at", "修改时间"),
];

impl Resource {
    pub fn columns(
        &self,
        fields: &[crate::Field],
        in_directory: bool,
    ) -> Vec<(&'static str, &'static str)> {
        if self.shape == Shape::Roots && in_directory {
            return FILE_FIELDS.to_vec();
        }
        let mut columns = self.fields.to_vec();
        columns.sort_by_key(|(key, _)| {
            let order = fields
                .iter()
                .find(|f| f.key == *key)
                .and_then(|f| f.layout.column_order);
            (order.is_none(), order)
        });
        columns
    }

    pub fn export_permission(&self) -> &'static str {
        match self.key {
            "work-orders" => "system:work_order:export",
            "users" => "system:user:export",
            "payments" => "system:payment_order:export",
            "logs" => "system:log:export",
            _ => self.permission,
        }
    }
}

macro_rules! resource {
    ($group:literal, $key:literal, $title:literal, $permission:literal, $endpoint:literal, $shape:ident, [$($field:literal => $label:literal),+]) => {
        Resource { group: $group, key: $key, title: $title, permission: $permission, endpoint: $endpoint, shape: Shape::$shape, fields: &[$(($field, $label)),+] }
    };
}

pub const GROUPS: &[&str] = &[
    "工作台",
    "组织权限",
    "业务协作",
    "文件资源",
    "系统运维",
    "网络与设备",
];

#[rustfmt::skip]
pub static RESOURCES: &[Resource] = &[
    resource!("工作台", "dashboard", "运行概览", "dashboard:view", "admin/dashboard/overview", One, ["system.environment" => "运行环境", "system.version" => "服务版本", "system.db_ok" => "数据库就绪", "stats.users.total" => "用户总数", "stats.work_orders.active" => "处理中工单", "stats.notifications.unread" => "未读通知"]),
    resource!("工作台", "profile", "个人资料", "", "user/profile", One, ["name" => "姓名", "email" => "邮箱", "status" => "状态", "last_login_at" => "上次登录"]),
    resource!("工作台", "docs", "接口文档", "system:docs:view", "admin/docs/ticket", List, ["method" => "方法", "path" => "接口路径", "summary" => "说明", "group" => "分组"]),
    resource!("组织权限", "users", "用户管理", "system:user:list", "admin/users", Page, ["name" => "用户名", "email" => "邮箱", "status" => "状态", "last_login_at" => "上次登录"]),
    resource!("组织权限", "roles", "角色管理", "system:role:list", "admin/roles", Page, ["name" => "名称", "code" => "角色编码", "description" => "说明", "enabled" => "启用"]),
    resource!("组织权限", "tenants", "租户管理", "system:tenant:list", "admin/tenants", Page, ["name" => "名称", "code" => "租户编码", "enabled" => "启用", "created_at" => "创建时间"]),
    resource!("组织权限", "departments", "部门管理", "system:department:list", "admin/departments", Page, ["name" => "名称", "code" => "部门编码", "tenant_id" => "租户", "enabled" => "启用"]),
    resource!("组织权限", "menus", "菜单管理", "system:menu:list", "admin/menus", Tree, ["title" => "菜单名称", "path" => "路径", "permission_code" => "所需权限", "enabled" => "启用"]),
    resource!("组织权限", "permissions", "权限管理", "system:permission:list", "admin/permissions", Page, ["name" => "名称", "code" => "权限编码", "group_name" => "分组", "description" => "说明"]),
    resource!("组织权限", "sessions", "登录会话", "system:session:list", "admin/sessions", Page, ["user_name" => "用户", "ip" => "来源地址", "active" => "有效", "last_seen_at" => "最近活动"]),
    resource!("业务协作", "work-orders", "工单管理", "system:work_order:list", "admin/work-orders", Page, ["title" => "标题", "order_no" => "工单号", "priority" => "优先级", "status" => "状态", "updated_at" => "更新时间"]),
    resource!("业务协作", "notifications", "通知公告", "system:notification:list", "admin/notifications", Page, ["title" => "标题", "level" => "级别", "category" => "分类", "created_at" => "发布时间"]),
    resource!("业务协作", "im", "即时通信", "system:im:chat", "admin/im/conversations", List, ["name" => "会话", "kind" => "类型", "member_count" => "成员", "unread_count" => "未读"]),
    resource!("业务协作", "chat-messages", "消息素材", "system:chat:list", "admin/chat-messages", Page, ["title" => "标题", "status" => "状态", "attachment_count" => "附件数", "updated_at" => "更新时间"]),
    resource!("业务协作", "payments", "支付订单", "system:payment_order:list", "admin/payment-orders", Page, ["subject" => "订单标题", "order_no" => "订单号", "amount" => "金额", "currency" => "币种", "status" => "状态"]),
    resource!("业务协作", "content", "内容管理", "system:content_article:list", "admin/content-articles", Page, ["title" => "标题", "status" => "状态", "updated_at" => "更新时间"]),
    resource!("业务协作", "email-templates", "邮件模板", "system:email_template:list", "admin/email-templates", Page, ["name" => "模板", "code" => "编码", "subject" => "主题", "enabled" => "启用"]),
    resource!("文件资源", "files", "文件管理", "system:file:list", "admin/files/roots", Roots, ["name" => "根目录", "url_path" => "访问路径", "enabled" => "启用"]),
    resource!("文件资源", "uploads", "素材库", "system:upload:list", "admin/uploads", Page, ["original_name" => "文件名", "bucket" => "存储桶", "size_bytes" => "字节数", "visibility" => "可见性", "updated_at" => "更新时间"]),
    resource!("文件资源", "upload-tasks", "上传任务", "system:upload:list", "admin/uploads/tasks", List, ["original_name" => "文件名", "uploaded_bytes" => "已传字节", "size_bytes" => "文件字节", "status" => "状态"]),
    resource!("文件资源", "storage", "存储配置", "system:storage:list", "admin/storage-profiles", Page, ["name" => "名称", "provider" => "提供方", "code" => "编码", "enabled" => "启用"]),
    resource!("文件资源", "static-hosting", "静态托管", "system:static_host:list", "admin/static-sites", List, ["name" => "名称", "key" => "标识", "url_path" => "路径", "enabled" => "启用"]),
    resource!("文件资源", "recycle-bin", "回收站", "system:recycle:list", "admin/recycle-bin", Page, ["title" => "名称", "resource_label" => "来源", "deleted_by_name" => "操作人", "deleted_at" => "删除时间"]),
    resource!("文件资源", "ai-images", "图像生成记录", "system:ai_image:list", "admin/ai-images/generations", Page, ["config_name" => "配置", "model" => "模型", "size" => "尺寸", "created_at" => "生成时间"]),
    resource!("系统运维", "monitoring", "运行监控", "system:monitor:view", "admin/monitoring/overview", One, ["db_ok" => "数据库就绪", "task_success_count" => "成功任务", "task_failed_count" => "失败任务", "backup_success_count" => "成功备份", "error_log_count" => "错误日志"]),
    resource!("系统运维", "logs", "审计日志", "system:log:list", "admin/logs", Page, ["module" => "模块", "action" => "操作", "operator" => "操作人", "level" => "级别", "created_at" => "时间"]),
    resource!("系统运维", "settings", "系统设置", "system:setting:list", "admin/settings", Page, ["name" => "名称", "key" => "设置键", "group_key" => "分组", "value_type" => "类型"]),
    resource!("系统运维", "scheduled-tasks", "定时任务", "system:scheduled_task:list", "admin/scheduled-tasks", Page, ["name" => "名称", "cron_expr" => "执行计划", "enabled" => "启用", "status" => "状态"]),
    resource!("系统运维", "startup-commands", "启动命令", "system:scheduled_task:list", "admin/scheduled-tasks?task_type=startup_command", Page, ["name" => "名称", "code" => "编码", "enabled" => "启用", "last_run_at" => "上次运行"]),
    resource!("系统运维", "backups", "数据库备份", "system:backup:list", "admin/backups", Page, ["filename" => "文件名", "database_label" => "数据库", "status" => "状态", "started_at" => "开始时间"]),
    resource!("系统运维", "database", "数据库连接", "system:database:list", "admin/db-manager/connections", List, ["name" => "名称", "host" => "主机", "port" => "端口", "database_name" => "数据库"]),
    resource!("系统运维", "commands", "命令管理", "system:command:list", "admin/commands", Page, ["name" => "名称", "code" => "编码", "enabled" => "启用", "updated_at" => "更新时间"]),
    resource!("系统运维", "project-cli", "项目命令记录", "system:project_cli:view", "admin/project-cli/runs", Page, ["id" => "运行编号", "environment" => "环境", "status" => "状态", "started_at" => "开始时间"]),
    resource!("网络与设备", "ssh", "SSH 目标", "system:ssh:list", "admin/ssh/targets", List, ["name" => "名称", "host" => "主机", "port" => "端口", "enabled" => "启用"]),
    resource!("网络与设备", "rdp", "RDP 目标", "system:rdp:list", "admin/rdp/targets", List, ["name" => "名称", "host" => "主机", "port" => "端口", "enabled" => "启用"]),
    resource!("网络与设备", "vnc", "VNC 目标", "system:vnc:list", "admin/vnc/targets", List, ["name" => "名称", "host" => "主机", "port" => "端口", "enabled" => "启用"]),
    resource!("网络与设备", "remote-audio", "远程音频", "system:remote_audio:list", "admin/remote-audio/status", One, ["supported" => "可用", "backend" => "音频驱动", "device" => "设备", "default_quality" => "默认音质"]),
    resource!("网络与设备", "music-radio", "音乐电台", "system:remote_audio:list", "admin/remote-audio/music", List, ["title" => "电台名称", "slug" => "地址标识", "enabled" => "启用"]),
    resource!("网络与设备", "rathole", "隧道配置", "system:rathole:list", "admin/rathole/profiles", List, ["name" => "名称", "mode" => "模式", "enabled" => "启用", "status" => "状态"]),
    resource!("网络与设备", "ddns", "动态域名", "system:ddns:view", "admin/ddns/status", One, ["enabled" => "启用", "current_ipv6" => "当前地址", "last_synced_ipv6" => "已同步地址", "last_synced_at" => "上次同步"]),
    resource!("网络与设备", "http-client", "HTTP 请求", "system:http_client:config", "admin/http-client/requests", Page, ["name" => "名称", "method" => "方法", "code" => "编码", "enabled" => "启用"]),
    resource!("网络与设备", "api-keys", "接口密钥", "system:api_key:list", "admin/api-keys", Page, ["name" => "名称", "description" => "说明", "enabled" => "启用", "last_used_at" => "最近使用"]),
    resource!("网络与设备", "certificates", "证书管理", "system:certificate:list", "admin/certificates", List, ["domain" => "域名", "status" => "状态", "not_after" => "到期时间", "auto_renew" => "自动续期"]),
];
