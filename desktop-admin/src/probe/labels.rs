use desktop_schema::builtin::RESOURCES;
use serde_json::Value;
use std::io::Read;

pub fn read_spec(response: impl Read) -> Option<Value> {
    let mut bytes = Vec::new();
    let limit = 8 * 1024 * 1024;
    response.take(limit + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() <= limit as usize).then(|| serde_json::from_slice(&bytes).ok())?
}

/// Follow only local schema references and the fields on the sampled record's path.
fn title<'a>(spec: &'a Value, schema: &'a Value, path: &[&str], depth: usize) -> Option<&'a str> {
    if depth > 28 {
        return None;
    }
    if let Some((key, tail)) = path.split_first() {
        if let Some(label) = schema
            .pointer("/properties")
            .and_then(|v| v.get(key))
            .and_then(|prop| title(spec, prop, tail, depth + 1))
        {
            return Some(label);
        }
    } else {
        for key in ["x-label-zh", "x-display-name", "title", "description"] {
            if let Some(text) = schema
                .get(key)
                .and_then(Value::as_str)
                .and_then(|s| s.lines().next())
                .map(str::trim)
                .filter(|s| s.chars().any(|c| ('\u{3400}'..='\u{9fff}').contains(&c)))
            {
                return Some(text);
            }
        }
    }
    if let Some(target) = schema["$ref"]
        .as_str()
        .and_then(|s| s.strip_prefix('#'))
        .and_then(|p| spec.pointer(p))
        && let Some(label) = title(spec, target, path, depth + 1)
    {
        return Some(label);
    }
    if let Some(items) = schema.get("items")
        && let Some(label) = title(spec, items, path, depth + 1)
    {
        return Some(label);
    }
    for key in ["allOf", "oneOf", "anyOf"] {
        if let Some(label) = schema[key]
            .as_array()
            .and_then(|parts| parts.iter().find_map(|p| title(spec, p, path, depth + 1)))
        {
            return Some(label);
        }
    }
    None
}

pub fn documented(spec: &Value, endpoint: &str, key: &str) -> Option<String> {
    let paths = spec["paths"].as_object()?;
    let operation = paths
        .get(&format!("/api/{endpoint}"))
        .or_else(|| paths.get(&format!("/{endpoint}")))?;
    let schema = operation.pointer("/get/responses/200/content/application~1json/schema")?;
    for prefix in [&["data", "items"][..], &["data"], &["items"], &[]] {
        let path: Vec<_> = prefix.iter().copied().chain(key.split('.')).collect();
        if let Some(label) = title(spec, schema, &path, 0) {
            return Some(label.to_owned());
        }
    }
    None
}

pub fn suggest(endpoint: &str, key: &str) -> String {
    if let Some((_, label)) = RESOURCES
        .iter()
        .find(|r| r.endpoint == endpoint)
        .and_then(|r| r.fields.iter().find(|(k, _)| *k == key))
    {
        return (*label).into();
    }
    let mut matches = RESOURCES
        .iter()
        .flat_map(|r| r.fields.iter())
        .filter_map(|(field, label)| (*field == key).then_some(*label));
    if let Some(first) = matches.next()
        && matches.all(|label| label == first)
    {
        return first.into();
    }
    let mut path = String::new();
    let mut previous_lower = false;
    for c in key.chars() {
        if c.is_ascii_uppercase() && previous_lower {
            path.push('_');
        }
        path.push(if c == '.' || c == '-' {
            '_'
        } else {
            c.to_ascii_lowercase()
        });
        previous_lower = c.is_ascii_lowercase() || c.is_ascii_digit();
    }
    if let Some(label) = match path.as_str() {
        "api_key" => Some("接口密钥"),
        "sort_order" => Some("排序序号"),
        "parent_id" => Some("上级编号"),
        "data_scope" => Some("数据范围"),
        "work_order" => Some("工单"),
        "stats_work_orders_assigned_to_me" => Some("分配给我的工单"),
        "stats_work_orders_unassigned" => Some("待分配工单"),
        "stats_work_orders_overdue" => Some("逾期工单"),
        "system_uptime_seconds" => Some("服务运行时长（秒）"),
        _ => None,
    } {
        return label.into();
    }
    let words: Option<String> = path
        .split('_')
        .map(|word| {
            Some(match word {
                "id" => "编号",
                "pid" => "用户标识",
                "name" => "名称",
                "code" => "编码",
                "no" => "号",
                "type" | "kind" => "类型",
                "title" => "标题",
                "description" => "说明",
                "status" => "状态",
                "enabled" => "启用",
                "active" => "有效",
                "email" => "邮箱",
                "phone" => "电话",
                "address" => "地址",
                "number" => "号码",
                "count" | "quantity" => "数量",
                "total" => "总数",
                "amount" => "金额",
                "price" => "价格",
                "balance" => "余额",
                "currency" => "币种",
                "first" => "首次",
                "last" => "最近",
                "created" => "创建",
                "updated" => "更新",
                "deleted" => "删除",
                "verified" => "验证",
                "expires" => "到期",
                "at" | "time" => "时间",
                "date" => "日期",
                "by" => "人",
                "is" => "是否",
                "has" => "有无",
                "user" | "users" => "用户",
                "role" => "角色",
                "customer" => "客户",
                "account" => "账户",
                "org" => "组织",
                "tenant" => "租户",
                "department" => "部门",
                "parent" => "上级",
                "order" => "订单",
                "payment" | "payments" => "支付",
                "product" => "产品",
                "file" => "文件",
                "size" => "大小",
                "mime" => "媒体",
                "path" => "路径",
                "url" => "链接",
                "host" => "主机",
                "port" => "端口",
                "ip" => "IP",
                "version" => "版本",
                "category" => "分类",
                "level" => "级别",
                "sort" => "排序",
                "key" => "键",
                "value" => "值",
                "label" => "标签",
                "remark" | "note" => "备注",
                "message" => "消息",
                "login" | "logins" => "登录",
                "auth" => "认证",
                "locked" => "锁定",
                "system" => "系统",
                "stats" => "统计",
                "environment" => "环境",
                "generated" => "生成",
                "uptime" => "运行时长",
                "seconds" => "秒数",
                "activity" => "活动",
                "today" => "今日",
                "new" => "新增",
                "operations" => "操作",
                "errors" => "错误",
                "notifications" => "通知",
                "unread" => "未读",
                "paid" => "已支付",
                "pending" => "待处理",
                "orders" => "订单",
                "work" => "工作",
                "unassigned" => "未分配",
                "overdue" => "逾期",
                "assigned" => "分配",
                "to" => "给",
                "me" => "我",
                "success" => "成功",
                "priority" => "优先级",
                _ => return None,
            })
        })
        .collect();
    words.unwrap_or_else(|| key.into())
}
