use crate::{
    api::Server,
    catalog::{Resource, Shape},
};
use anyhow::{Context, Result, ensure};
use serde_json::Value;

pub const PAGE_SIZE: usize = 40;
pub type Fields<'a> = &'a [(&'a str, &'a str)];
use desktop_schema::builtin::FILE_FIELDS;

#[derive(Clone, Default)]
pub struct Location {
    pub root: String,
    pub path: String,
}

#[derive(Clone)]
pub struct Row {
    pub id: Option<String>,
    pub edit_values: serde_json::Map<String, Value>,
    pub values: Vec<String>,
    pub location: Option<Location>,
    pub numeric: Vec<bool>,
}

#[derive(Default)]
pub struct Records {
    pub rows: Vec<Row>,
    pub total: usize,
}

fn field<'a>(record: &'a Value, key: &str) -> Option<&'a Value> {
    key.split('.')
        .try_fold(record, |current, key| current.get(key))
}
fn display(record: &Value, key: &str) -> String {
    match field(record, key) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => if *b { "是" } else { "否" }.into(),
        _ => "—".into(),
    }
}

fn row(record: &Value, fields: Fields, location: Option<Location>) -> Row {
    Row {
        id: None,
        edit_values: Default::default(),
        values: fields
            .iter()
            .map(|(field, _)| display(record, field))
            .collect(),
        location,
        numeric: fields
            .iter()
            .map(|(key, _)| field(record, key).is_some_and(Value::is_number))
            .collect(),
    }
}

fn flatten_menu(record: &Value, fields: Fields, depth: usize, rows: &mut Vec<Row>) {
    let mut menu = row(record, fields, None);
    if depth > 0
        && let Some(title) = fields.iter().position(|(key, _)| *key == "title")
    {
        menu.values[title] = format!("{}{}", "　".repeat(depth), menu.values[title]);
    }
    rows.push(menu);
    if let Some(children) = record["children"].as_array() {
        for child in children {
            flatten_menu(child, fields, depth + 1, rows);
        }
    }
}

pub fn load(
    server: &mut Server,
    resource: &Resource,
    columns: Fields,
    page: usize,
    location: &Location,
) -> Result<Records> {
    if resource.shape == Shape::Roots && !location.root.is_empty() {
        let data: Value = server.get(
            "admin/files/browser",
            &[
                ("root_key", location.root.clone()),
                ("path", location.path.clone()),
            ],
        )?;
        let dirs = data["directories"].as_array().context("目录列表缺失")?;
        let files = data["files"].as_array().context("文件列表缺失")?;
        let mut rows = Vec::with_capacity(dirs.len() + files.len());
        for dir in dirs {
            let next = Location {
                root: location.root.clone(),
                path: dir["path"].as_str().context("目录路径缺失")?.into(),
            };
            rows.push(row(dir, FILE_FIELDS, Some(next)));
        }
        rows.extend(files.iter().map(|f| row(f, FILE_FIELDS, None)));
        return Ok(Records {
            total: rows.len(),
            rows,
        });
    }
    let paging = [
        ("page", page.to_string()),
        ("page_size", PAGE_SIZE.to_string()),
    ];
    if resource.key == "docs" {
        return decode(resource, columns, server.documentation(resource.endpoint)?);
    }
    let data: Value = server.get(
        resource.endpoint,
        if resource.shape == Shape::Page {
            &paging
        } else {
            &[]
        },
    )?;
    if resource.shape == Shape::Page
        && let Some(received) = data["page"].as_u64()
    {
        ensure!(
            received == page as u64,
            "服务器返回了错误的页码，无法读取完整结果"
        );
    }
    decode(resource, columns, data)
}

pub fn load_entry(
    server: &mut Server,
    entry: &crate::catalog::Entry,
    page: usize,
    location: &Location,
    params: &[(String, String)],
) -> Result<Records> {
    if let Some(native) = entry.native {
        return load(server, native, &entry.columns(false), page, location);
    }
    let mut query: Vec<_> = params
        .iter()
        .map(|(k, v)| (k.as_str(), v.clone()))
        .collect();
    if entry.paged {
        query.extend([
            ("page", page.to_string()),
            ("page_size", PAGE_SIZE.to_string()),
        ]);
    }
    let data: Value = server.get(&entry.endpoint, &query)?;
    let result = desktop_schema::query::QueryRows::parse(&data)?;
    ensure!(
        entry.paged == result.server_total.is_some(),
        "响应与页面分页配置不符，请在管理端试查并应用结果列"
    );
    let columns = entry.columns(false);
    let rows = result
        .items
        .iter()
        .map(|item| {
            let mut r = row(item, &columns, None);
            r.id = field(item, &entry.id_field).and_then(|v| match v {
                Value::String(s) => Some(s.clone()),
                Value::Number(n) => Some(n.to_string()),
                _ => None,
            });
            r.edit_values = entry
                .fields
                .iter()
                .filter(|f| f.edit && f.kind != desktop_schema::FieldType::Password)
                .filter_map(|f| Some((f.key.clone(), field(item, &f.key)?.clone())))
                .collect();
            r
        })
        .collect::<Vec<_>>();
    let total = result.server_total.unwrap_or(rows.len());
    if entry.paged
        && let Some(received) = data["page"].as_u64()
    {
        ensure!(received == page as u64, "分页响应页码错误");
    }
    Ok(Records { rows, total })
}

fn decode(resource: &Resource, columns: Fields, data: Value) -> Result<Records> {
    let rows = match resource.shape {
        Shape::Page | Shape::List | Shape::Tree | Shape::Roots => {
            let list = if resource.shape == Shape::Page {
                &data["items"]
            } else {
                &data
            };
            let mut rows = Vec::new();
            for item in list.as_array().context("服务器列表结构与客户端约定不符")? {
                if resource.shape == Shape::Tree {
                    flatten_menu(item, columns, 0, &mut rows);
                } else {
                    let location = if resource.shape == Shape::Roots && item["enabled"] != false {
                        item["key"].as_str().map(|key| Location {
                            root: key.into(),
                            path: String::new(),
                        })
                    } else {
                        None
                    };
                    rows.push(row(item, columns, location));
                }
            }
            rows
        }
        Shape::One => {
            ensure!(data.is_object(), "服务器详情结构与客户端约定不符");
            vec![row(&data, columns, None)]
        }
    };
    let total = if resource.shape == Shape::Page {
        usize::try_from(data["total"].as_u64().context("服务器未返回总数")?)?
    } else {
        rows.len()
    };
    Ok(Records { total, rows })
}

/// Assemble one page per worker job so other tabs can use the connection between pages.
#[derive(Default)]
pub struct PageScan {
    pub data: Records,
    pub pages: usize,
}
impl PageScan {
    pub fn append(&mut self, part: Records) -> Result<bool> {
        if self.pages == 0 {
            self.data.total = part.total;
        }
        ensure!(
            self.data.total == part.total,
            "读取期间记录总数发生变化，请刷新后重试"
        );
        ensure!(
            !part.rows.is_empty() || self.data.rows.len() == part.total,
            "服务器提前结束分页，未取得全部结果"
        );
        self.data.rows.extend(part.rows);
        ensure!(
            self.data.rows.len() <= part.total,
            "分页记录数与总数不一致，请刷新后重试"
        );
        self.pages += 1;
        Ok(self.data.rows.len() == part.total)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::RESOURCES;
    #[test]
    fn decodes_safe_columns_and_server_total() {
        let r = RESOURCES.iter().find(|r| r.key == "api-keys").unwrap();
        let data = serde_json::json!({"items":[{"name":"key","token":"secret","enabled":true}],"total":91});
        let result = decode(r, r.fields, data).unwrap();
        assert_eq!(result.total, 91);
        assert_eq!(result.rows[0].values, ["key", "—", "是", "—"]);
    }
    #[test]
    fn reordered_native_columns_keep_values_and_tree_indentation_with_their_keys() {
        let resource = RESOURCES.iter().find(|r| r.key == "menus").unwrap();
        let mut page = desktop_schema::Page::builtin(resource);
        desktop_schema::layout::Region::Columns.move_field(&mut page.fields, 0, 1);
        let entry = crate::catalog::Entry::from_page(page);
        let columns = entry.columns(false);
        assert_eq!(columns[1].0, "title");
        let nodes = serde_json::json!([{"title":"系统","children":[{"title":"日志"}]}]);
        let data = decode(resource, &columns, nodes).unwrap();
        assert_eq!(data.rows[1].values[1], "　日志");
        assert_eq!(data.rows[1].values[0], "—");
    }
    #[test]
    fn menu_lists_include_children() {
        let r = RESOURCES.iter().find(|r| r.key == "menus").unwrap();
        let result = decode(
            r,
            r.fields,
            serde_json::json!([{"title":"系统","children":[{"title":"日志"}]}]),
        )
        .unwrap();
        assert_eq!(result.rows[1].values[0], "　日志");
    }
}
