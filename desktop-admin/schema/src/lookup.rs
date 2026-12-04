use crate::{Field, FieldType, Page, field_path, ident, validate_path};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Column {
    pub source: String,
    pub label: String,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Mapping {
    pub source: String,
    pub target: String,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lookup {
    pub endpoint: String,
    pub parameter: String,
    pub paged: bool,
    pub columns: Vec<Column>,
    pub response_rules: bool,
    pub mappings: Vec<Mapping>,
}
impl Default for Lookup {
    fn default() -> Self {
        Self {
            endpoint: String::new(),
            parameter: "keyword".into(),
            paged: true,
            columns: vec![Column::default()],
            response_rules: false,
            mappings: vec![],
        }
    }
}
pub fn validate_field(field: &Field, page: &Page) -> Result<()> {
    if field.next_focus.is_empty() && field.lookup.is_none() {
        return Ok(());
    }
    ensure!(
        field.edit || !field.query.is_empty(),
        "{} 未加入输入表单",
        field.label
    );
    let can_target = |key: &str| {
        page.fields.iter().any(|f| {
            f.key == key
                && (!field.edit || f.edit)
                && (field.query.is_empty() || !f.query.is_empty())
                && page.actions.iter().all(|action| {
                    !action.fields.contains(&field.key) || action.fields.contains(&f.key)
                })
        })
    };
    ensure!(
        field.next_focus.is_empty()
            || (field.next_focus != field.key && can_target(&field.next_focus)),
        "{} 的下一焦点字段无效",
        field.label
    );
    if let Some(rule) = &field.lookup {
        ensure!(
            field.kind != FieldType::Password,
            "密码字段不能作为查找条件"
        );
        validate_path(&rule.endpoint, false)?;
        ensure!(
            ident(&rule.parameter) && !matches!(rule.parameter.as_str(), "page" | "page_size"),
            "无效的查找参数名"
        );
        ensure!(
            !rule.columns.is_empty()
                && rule
                    .columns
                    .iter()
                    .all(|c| field_path(&c.source) && !c.label.trim().is_empty()),
            "请配置候选表格的来源字段与列名"
        );
        if !rule.response_rules {
            validate_mappings(&rule.mappings, |key| {
                can_target(key)
                    && page
                        .fields
                        .iter()
                        .any(|f| f.key == key && f.kind != FieldType::Password)
            })?;
        }
    }
    Ok(())
}
pub fn validate_mappings(rules: &[Mapping], allowed: impl Fn(&str) -> bool) -> Result<()> {
    let mut targets = HashSet::new();
    ensure!(!rules.is_empty(), "缺少字段回写规则");
    for m in rules {
        ensure!(
            field_path(&m.source) && allowed(&m.target) && targets.insert(&m.target),
            "无效或重复的回写目标：{}",
            m.target
        );
    }
    Ok(())
}
