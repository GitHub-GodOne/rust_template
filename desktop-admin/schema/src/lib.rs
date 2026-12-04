pub mod builtin;
pub mod codes;
#[path = "../../../src/views/home_transactions.rs"]
pub mod home_transactions;
pub mod layout;
pub mod lookup;
pub mod native_form;
pub mod query;
use anyhow::{Result, bail, ensure};
use builtin::{GROUPS, RESOURCES, Resource, Shape};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const PUBLISHED: &str = "desktop.catalog.published.v1";
pub const DRAFT: &str = "desktop.catalog.draft.v1";
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Manifest {
    pub version: u32,
    pub pages: Vec<Page>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Page {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub transaction_code: String,
    pub key: String,
    pub title: String,
    pub group: String,
    pub enabled: bool,
    pub native: bool,
    pub permission: String,
    pub roles: Vec<i32>,
    pub endpoint: String,
    pub paged: bool,
    pub id_field: String,
    pub fields: Vec<Field>,
    pub actions: Vec<Action>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Field {
    #[serde(default, skip_serializing_if = "layout::FieldLayout::is_default")]
    pub layout: layout::FieldLayout,
    pub key: String,
    pub label: String,
    pub column: bool,
    pub query: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub disabled_query: String,
    pub edit: bool,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub query_required: bool,
    pub kind: FieldType,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub next_focus: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lookup: Option<lookup::Lookup>,
}
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum FieldType {
    #[default]
    Text,
    Integer,
    Number,
    Boolean,
    Multiline,
    Password,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Operation {
    Create,
    Detail,
    Update,
    Delete,
    Custom,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Verb {
    Get,
    Post,
    Put,
    Patch,
    Delete,
}
impl Verb {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
            Self::Put => "PUT",
            Self::Patch => "PATCH",
            Self::Delete => "DELETE",
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Action {
    #[serde(default)]
    pub fields: Vec<String>,
    pub title: String,
    pub operation: Operation,
    pub method: Verb,
    pub path: String,
    pub permission: String,
    pub roles: Vec<i32>,
}
impl Action {
    pub fn includes_input(&self, field: &Field) -> bool {
        field.edit
            && if self.fields.is_empty() {
                matches!(self.operation, Operation::Create | Operation::Update)
            } else {
                self.fields.contains(&field.key)
            }
    }

    pub fn input_indices(&self, fields: &[Field]) -> Vec<usize> {
        layout::Region::Inputs(layout::Form::Edit)
            .indices(fields)
            .into_iter()
            .filter(|&i| self.includes_input(&fields[i]))
            .collect()
    }

    pub fn new(op: Operation, path: &str) -> Self {
        let (title, method, row) = match op {
            Operation::Create => ("新增", Verb::Post, false),
            Operation::Detail => ("查看", Verb::Get, true),
            Operation::Update => ("编辑", Verb::Put, true),
            Operation::Delete => ("删除", Verb::Delete, true),
            Operation::Custom => ("执行", Verb::Post, true),
        };
        Self {
            fields: vec![],
            title: title.into(),
            operation: op,
            method,
            path: if row {
                format!("{path}/{{id}}")
            } else {
                path.into()
            },
            permission: String::new(),
            roles: vec![],
        }
    }
    pub fn render_path(&self, id: Option<&str>) -> Result<String> {
        validate_path(&self.path, true)?;
        if !self.path.contains("{id}") {
            return Ok(self.path.clone());
        }
        let id = id
            .filter(|v| !v.is_empty())
            .ok_or_else(|| anyhow::anyhow!("请选择有主键的记录"))?;
        ensure!(
            !matches!(id, "." | "..")
                && !id.contains(['/', '\\', '%'])
                && !id.chars().any(char::is_control),
            "主键不适合作为 URL 路径段"
        );
        Ok(self.path.replace(
            "{id}",
            &percent_encoding::utf8_percent_encode(id, percent_encoding::NON_ALPHANUMERIC)
                .to_string(),
        ))
    }
}
/// A missing designer input can be fixed directly in the form.
#[derive(Debug)]
pub struct MissingInputs(String);
impl std::fmt::Display for MissingInputs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for MissingInputs {}

impl Page {
    fn check_required(&self, index: usize) -> Result<()> {
        let mut missing = Vec::new();
        let mut check = |label: &str, value: &str| {
            if value.trim().is_empty() {
                missing.push(label.to_owned());
            }
        };
        check("菜单编码", &self.key);
        check("显示名称", &self.title);
        if !self.native {
            check("查询接口", &self.endpoint);
            check("主键字段", &self.id_field);
            for (i, field) in self.fields.iter().enumerate() {
                check(&format!("字段 {} 的数据字段", i + 1), &field.key);
                check(&format!("字段 {} 的显示名称", i + 1), &field.label);
            }
            for (i, action) in self.actions.iter().enumerate() {
                check(&format!("按钮 {} 的文字", i + 1), &action.title);
                check(&format!("按钮 {} 的接口路径", i + 1), &action.path);
            }
        }
        if !missing.is_empty() {
            return Err(MissingInputs(format!(
                "第 {} 个页面「{}」请填写必填项：{}",
                index + 1,
                self.title,
                missing.join("、")
            ))
            .into());
        }
        Ok(())
    }

    pub fn code(&self) -> String {
        if self.transaction_code.is_empty() {
            codes::default_code(&self.key)
        } else {
            self.transaction_code.clone()
        }
    }
    pub fn menu_label(&self) -> String {
        format!("{}-{}", self.code(), self.title)
    }
    pub fn blank() -> Self {
        Self {
            transaction_code: String::new(),
            key: String::new(),
            title: "新页面".into(),
            group: GROUPS[2].into(),
            enabled: true,
            native: false,
            permission: String::new(),
            roles: vec![],
            endpoint: String::new(),
            paged: true,
            id_field: "id".into(),
            fields: vec![Field {
                key: "name".into(),
                label: "名称".into(),
                column: true,
                edit: true,
                ..Default::default()
            }],
            actions: vec![],
        }
    }
    pub fn builtin(r: &Resource) -> Self {
        Self {
            key: r.key.into(),
            title: r.title.into(),
            group: r.group.into(),
            native: true,
            permission: r.permission.into(),
            endpoint: r.endpoint.into(),
            paged: r.shape == Shape::Page,
            fields: r
                .fields
                .iter()
                .map(|(key, label)| Field {
                    key: (*key).into(),
                    label: (*label).into(),
                    column: true,
                    ..Default::default()
                })
                .collect(),
            ..Self::blank()
        }
    }
}
impl Default for Manifest {
    fn default() -> Self {
        Self {
            version: 1,
            pages: RESOURCES.iter().map(Page::builtin).collect(),
        }
    }
}
pub fn ident(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}
fn field_path(s: &str) -> bool {
    s.split('.').all(ident)
}
pub fn validate_path(path: &str, with_id: bool) -> Result<()> {
    ensure!(
        path.split('/')
            .all(|part| ident(part) || (with_id && part == "{id}")),
        "接口应为 API 下的相对路径，例如 admin/orders 或 admin/orders/{{id}}"
    );
    Ok(())
}
impl Manifest {
    pub fn validate(&self) -> Result<()> {
        ensure!(self.version == 1, "不支持的配置格式版本 {}", self.version);
        let mut keys = HashSet::new();
        let mut numbers = HashSet::new();
        for (index, p) in self.pages.iter().enumerate() {
            p.check_required(index)?;
            let code = p.code();
            ensure!(
                code.len() == 6 && code.bytes().all(|c| c.is_ascii_digit()),
                "{} 的交易码必须为六位数字",
                p.title
            );
            ensure!(
                !codes::reserved(&code) || codes::builtin(&p.key) == Some(code.as_str()),
                "交易码 {code} 已保留给内置菜单"
            );
            ensure!(numbers.insert(code.clone()), "交易码 {code} 重复");
            ensure!(
                ident(&p.key) && keys.insert(&p.key),
                "菜单编码为空、包含特殊字符或重复：{}",
                p.key
            );
            ensure!(
                !p.title.trim().is_empty() && GROUPS.contains(&p.group.as_str()),
                "{} 的标题或分组无效",
                p.key
            );
            for f in &p.fields {
                ensure!(
                    f.layout.validate(),
                    "{} · {} 的布局尺寸超出范围",
                    p.title,
                    f.label
                );
            }
            if p.native {
                ensure!(
                    RESOURCES.iter().any(|r| r.key == p.key),
                    "找不到原生页面 {}",
                    p.key
                );
                continue;
            }
            validate_path(&p.endpoint, false)?;
            ensure!(
                field_path(&p.id_field) && p.fields.iter().any(|f| f.column),
                "{} 需要记录主键和至少一个显示列",
                p.title
            );
            let mut fields = HashSet::new();
            let mut params = HashSet::new();
            for f in &p.fields {
                lookup::validate_field(f, p)?;
                ensure!(
                    field_path(&f.key) && fields.insert(&f.key) && !f.label.trim().is_empty(),
                    "{} 有无效或重复的字段 {}",
                    p.title,
                    f.key
                );
                ensure!(
                    f.query.is_empty()
                        || (ident(&f.query)
                            && !matches!(f.query.as_str(), "page" | "page_size")
                            && params.insert(&f.query)),
                    "查询参数无效或重复：{}",
                    f.query
                );
                ensure!(
                    !f.edit || ident(&f.key),
                    "编辑字段需使用顶层 JSON 键：{}",
                    f.key
                );
                ensure!(
                    f.kind != FieldType::Password || (!f.column && f.query.is_empty()),
                    "密码字段仅可作为表单输入"
                );
            }
            for a in &p.actions {
                ensure!(!a.title.trim().is_empty(), "按钮名称必填");
                validate_path(&a.path, true)?;
                ensure!(
                    a.fields
                        .iter()
                        .all(|key| p.fields.iter().any(|f| f.key == *key && f.edit)),
                    "按钮 {} 引用了不存在的编辑字段",
                    a.title
                );
                let row = a.path.split('/').any(|v| v == "{id}");
                match (a.operation, a.method, row) {
                    (Operation::Create, Verb::Post, false)
                    | (Operation::Detail, Verb::Get, true)
                    | (Operation::Update, Verb::Put | Verb::Patch, true)
                    | (Operation::Delete, Verb::Delete, true)
                    | (Operation::Custom, _, _) => {}
                    _ => bail!("{} 的操作类型、HTTP 方法和主键占位符不匹配", a.title),
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod required_tests {
    use super::*;
    #[test]
    fn legacy_field_retains_submit_rule_and_query_stays_optional() {
        let json = r#"{"key":"name","label":"名称","kind":"Text","column":true,"query":"q","edit":true,"required":true}"#;
        let mut f: Field = serde_json::from_str(json).unwrap();
        assert!(f.required && !f.query_required);
        f.query_required = true;
        assert_eq!(
            serde_json::from_value::<Field>(serde_json::to_value(&f).unwrap()).unwrap(),
            f
        );
    }
    #[test]
    fn incomplete_designer_fields_are_identified_together() {
        let mut page = Page::blank();
        page.fields[0].label.clear();
        let error = page.check_required(0).unwrap_err();
        assert!(error.is::<MissingInputs>());
        for label in ["菜单编码", "查询接口", "字段 1 的显示名称"] {
            assert!(error.to_string().contains(label));
        }
    }
}
