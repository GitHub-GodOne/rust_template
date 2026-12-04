use anyhow::{Context, Result, ensure};
use desktop_schema::{
    Field, FieldType, Page, ident,
    layout::{Form, Region},
    validate_path,
};
use desktop_theme as theme;
use eframe::egui::{self, Ui};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
mod labels;

const SAMPLE_SIZE: usize = 40;

pub struct Request {
    server: String,
    endpoint: String,
    token: String,
    params: Vec<(String, String)>,
}

impl Request {
    pub fn run(self) -> Result<Sample> {
        validate_path(&self.endpoint, false)?;
        let base = desktop_http::api_base(&self.server)?;
        let url = base.join(&self.endpoint)?;
        let client = desktop_http::client("gpt-images-desktop-admin")?;
        let mut sample =
            desktop_http::send(client.get(url).bearer_auth(&self.token).query(&self.params))?
                .sample(Sample::from_response)?;
        if sample.columns.iter().any(|c| c.label.is_empty()) {
            // Documentation is optional. Lack of docs access must not invalidate a successful query.
            let spec = DocsRequest {
                server: self.server,
                token: self.token,
            }
            .fetch()
            .ok();
            for column in &mut sample.columns {
                if column.label.is_empty() {
                    column.label = spec
                        .as_ref()
                        .and_then(|s| labels::documented(s, &self.endpoint, &column.key))
                        .unwrap_or_else(|| labels::suggest(&self.endpoint, &column.key));
                }
            }
        }
        Ok(sample)
    }
}

pub struct DocsRequest {
    server: String,
    token: String,
}

impl DocsRequest {
    pub fn fetch(&self) -> Result<Value> {
        let base = desktop_http::api_base(&self.server)?;
        let client = desktop_http::client("gpt-images-desktop-admin")?;
        let timeout = std::time::Duration::from_secs(4);
        let mut url = base.join("../api-docs/openapi.json")?;
        let mut request = client.get(url.clone()).timeout(timeout);
        if !self.token.is_empty() {
            request = request.bearer_auth(&self.token);
        }
        let mut reply = desktop_http::send(request)?;
        if matches!(reply.response.status().as_u16(), 401 | 403) {
            ensure!(
                !self.token.is_empty(),
                "接口文档需要授权，请在「字段与查询 → 接口凭据」保存有文档权限的密钥"
            );
            let ticket: Value = desktop_http::send(
                client
                    .post(base.join("admin/docs/ticket")?)
                    .bearer_auth(&self.token)
                    .timeout(timeout),
            )?
            .unpack()?;
            url.query_pairs_mut().append_pair(
                "ticket",
                ticket["ticket"]
                    .as_str()
                    .context("服务端未提供接口文档访问票据")?,
            );
            reply = desktop_http::send(client.get(url).timeout(timeout))?;
        }
        let status = reply.response.status();
        if !status.is_success() {
            reply.request.code = format!("HTTP_{}", status.as_u16());
            reply.request.message = format!("读取接口文档失败（HTTP {status}）");
            return Err(reply.request.into());
        }
        labels::read_spec(reply.response).context("接口文档不是有效的 OpenAPI JSON，或超过 8 MiB")
    }
}

struct Column {
    key: String,
    label: String,
    kind: FieldType,
    selected: bool,
}

pub struct Sample {
    columns: Vec<Column>,
    rows: usize,
    paged: bool,
}

fn collect(
    obj: &serde_json::Map<String, Value>,
    parent: &str,
    fields: &mut BTreeMap<String, Option<FieldType>>,
) {
    for (name, value) in obj {
        if !ident(name) {
            continue;
        }
        let path = if parent.is_empty() {
            name.to_owned()
        } else {
            format!("{parent}.{name}")
        };
        let kind = match value {
            Value::Object(child) => {
                collect(child, &path, fields);
                continue;
            }
            Value::Array(_) => continue,
            Value::Null => None,
            Value::Bool(_) => Some(FieldType::Boolean),
            Value::Number(n) if n.is_i64() || n.is_u64() => Some(FieldType::Integer),
            Value::Number(_) => Some(FieldType::Number),
            Value::String(_) => Some(FieldType::Text),
        };
        let current = fields.entry(path).or_default();
        *current = match (*current, kind) {
            (None, k) | (k, None) => k,
            (Some(a), Some(b)) if a == b => Some(a),
            (Some(FieldType::Integer), Some(FieldType::Number))
            | (Some(FieldType::Number), Some(FieldType::Integer)) => Some(FieldType::Number),
            _ => Some(FieldType::Text),
        };
    }
}

impl Sample {
    pub(crate) fn from_response(data: &Value) -> Result<Self> {
        let response = desktop_schema::query::QueryRows::parse(data)?;
        let rows = response.items;
        let paged = response.server_total.is_some();
        let mut fields = BTreeMap::new();
        for record in rows.iter().take(SAMPLE_SIZE) {
            collect(
                record.as_object().context("结果中的记录应为 JSON 对象")?,
                "",
                &mut fields,
            );
        }
        Ok(Self {
            columns: fields
                .into_iter()
                .map(|(key, kind)| Column {
                    label: if paged {
                        data["field_labels"]
                            .get(&key)
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .trim()
                            .to_owned()
                    } else {
                        String::new()
                    },
                    key,
                    kind: kind.unwrap_or(FieldType::Text),
                    selected: false,
                })
                .collect(),
            rows: rows.len().min(SAMPLE_SIZE),
            paged,
        })
    }

    fn apply(&self, page: &mut Page) {
        page.paged = self.paged;
        for c in &self.columns {
            if let Some(f) = page.fields.iter_mut().find(|f| f.key == c.key) {
                f.column = c.selected && f.kind != FieldType::Password;
                if c.selected && !c.label.trim().is_empty() {
                    f.label = c.label.trim().to_owned();
                }
            } else if c.selected {
                page.fields.push(Field {
                    key: c.key.clone(),
                    label: if c.label.trim().is_empty() {
                        c.key.clone()
                    } else {
                        c.label.trim().to_owned()
                    },
                    kind: c.kind,
                    column: true,
                    ..Field::default()
                });
            }
        }
    }
}

#[derive(Default)]
pub struct Probe {
    server: String,
    token: String,
    page: Option<(usize, String, String, bool)>,
    values: BTreeMap<String, String>,
    sample: Option<Sample>,
    key_change: Option<String>,
}

impl Probe {
    pub fn new(server: String, token: String) -> Self {
        Self {
            server,
            token,
            ..Self::default()
        }
    }

    pub fn forget_page(&mut self) {
        self.page = None;
    }
    pub fn select_page(&mut self, index: usize, page: &Page) {
        let key = (index, page.key.clone(), page.endpoint.clone(), page.paged);
        if self.page.as_ref() != Some(&key) {
            self.page = Some(key);
            self.values.clear();
            self.sample = None;
        }
    }

    pub fn received(&mut self, mut sample: Sample, page: &Page) {
        sample.columns.retain(|c| {
            !page
                .fields
                .iter()
                .any(|f| f.key == c.key && f.kind == FieldType::Password)
        });
        for c in &mut sample.columns {
            if let Some(f) = page.fields.iter().find(|f| f.key == c.key) {
                c.selected = f.column;
                if !f.label.trim().is_empty() && f.label != f.key {
                    c.label.clone_from(&f.label);
                }
            }
            if c.label.is_empty() {
                c.label = labels::suggest(&page.endpoint, &c.key);
            }
        }
        self.sample = Some(sample);
    }

    pub fn persist_change(&mut self, path: &std::path::Path) -> Option<Result<()>> {
        let token = self.key_change.take()?;
        let result = crate::store::credentials::save(path, &self.server, &token);
        if result.is_ok() {
            self.token = token;
        }
        Some(result)
    }

    pub fn docs(&self) -> Result<DocsRequest> {
        let token = if self.token.trim().is_empty() {
            ""
        } else {
            self.normalized_token()?
        };
        Ok(DocsRequest {
            server: self.server.clone(),
            token: token.to_owned(),
        })
    }

    fn normalized_token(&self) -> Result<&str> {
        let token = self.token.trim();
        let token = token
            .split_once(' ')
            .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
            .map_or(token, |(_, value)| value.trim());
        ensure!(
            !token.is_empty() && token.bytes().all(|b| b.is_ascii_graphic()),
            "请输入有效的后端 Bearer 令牌或 API Key"
        );
        Ok(token)
    }

    fn request(&self, page: &Page) -> Result<Request> {
        validate_path(&page.endpoint, false)?;
        let token = self.normalized_token()?;
        let filters: Vec<_> = page.fields.iter().filter(|f| !f.query.is_empty()).collect();
        theme::form::check(filters.iter().map(|f| {
            (
                f.label.as_str(),
                f.query_required
                    && self
                        .values
                        .get(&f.query)
                        .is_none_or(|v| v.trim().is_empty()),
            )
        }))?;
        let mut params = Vec::new();
        let mut names = HashSet::new();
        for f in filters {
            ensure!(
                ident(&f.query) && !matches!(f.query.as_str(), "page" | "page_size"),
                "无效的查询参数名：{}",
                f.query
            );
            ensure!(names.insert(&f.query), "重复的查询参数名：{}", f.query);
            if let Some(v) = self
                .values
                .get(&f.query)
                .map(|v| v.trim())
                .filter(|v| !v.is_empty())
            {
                params.push((f.query.clone(), v.to_owned()));
            }
        }
        if page.paged {
            params.extend([
                ("page".into(), "1".into()),
                ("page_size".into(), SAMPLE_SIZE.to_string()),
            ]);
        }
        Ok(Request {
            server: self.server.clone(),
            endpoint: page.endpoint.clone(),
            token: token.to_owned(),
            params,
        })
    }

    pub fn show(&mut self, ui: &mut Ui, page: &mut Page) -> Option<Request> {
        let mut request = None;
        if self.sample.is_some() && ui.available_width() >= 920. {
            ui.columns(2, |cols| {
                request = crate::style::card(&mut cols[0], |ui| self.request_controls(ui, page));
                crate::style::card(&mut cols[1], |ui| self.result_controls(ui, page));
            });
        } else {
            request = crate::style::card(ui, |ui| self.request_controls(ui, page));
            if self.sample.is_some() {
                crate::style::card(ui, |ui| self.result_controls(ui, page));
            }
        }
        request
    }

    fn request_controls(&mut self, ui: &mut Ui, page: &Page) -> Option<Request> {
        let mut request = None;
        crate::style::section(ui, "接口试查");
        ui.add(
            egui::Label::new(
                egui::RichText::new(format!("GET  /api/{}", page.endpoint))
                    .monospace()
                    .size(13.)
                    .color(crate::style::MUTED),
            )
            .truncate(),
        )
        .on_hover_text(format!(
            "{}/api/{}",
            self.server.trim_end_matches('/'),
            page.endpoint
        ));
        egui::CollapsingHeader::new("接口凭据")
            .default_open(self.token.is_empty())
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    theme::form::text(
                        ui,
                        crate::style::edit(&mut self.token)
                            .password(true)
                            .hint_text("Bearer 令牌或 API Key")
                            .desired_width((ui.available_width() - 204.).clamp(90., 350.)),
                        true,
                    );
                    if ui.button("保存密钥").clicked() {
                        match self.normalized_token() {
                            Ok(key) => self.key_change = Some(key.to_owned()),
                            Err(e) => theme::diagnostics::hint(e.to_string()),
                        }
                    }
                    if ui.button("清除密钥").clicked() {
                        self.key_change = Some(String::new());
                    }
                });
            });
        let fields = Region::Inputs(Form::Query).fields(&page.fields);
        theme::form::arrange(ui, &fields, Form::Query, |ui, f| {
            theme::form::input(
                ui,
                f,
                self.values.entry(f.query.clone()).or_default(),
                Form::Query,
            )
            .on_hover_text(&f.query);
        });
        if ui
            .horizontal(|ui| crate::style::primary(ui, "试查并读取字段"))
            .inner
            .clicked()
        {
            match self.request(page) {
                Ok(r) => {
                    self.sample = None;
                    request = Some(r);
                }
                Err(e) => theme::diagnostics::hint(e.to_string()),
            }
        }
        request
    }

    fn result_controls(&mut self, ui: &mut Ui, page: &mut Page) {
        let Some(s) = self.sample.as_mut() else {
            return;
        };
        if s.rows == 0 {
            ui.label("未查到记录");
            return;
        }
        if s.columns.is_empty() {
            ui.label("样本中没有可显示的字段");
            return;
        }
        ui.horizontal(|ui| {
            crate::style::section(ui, "试查结果");
            ui.weak(format!("{} 条样本", s.rows))
                .on_hover_text(if s.paged { "服务端分页" } else { "列表" });
        });
        egui::ScrollArea::vertical()
            .id_salt("sample-columns")
            .max_height(190.)
            .show(ui, |ui| {
                egui::Grid::new("sample-fields")
                    .striped(true)
                    .show(ui, |ui| {
                        for title in ["结果字段", "显示名称", "类型"] {
                            ui.strong(title);
                        }
                        ui.end_row();
                        for c in &mut s.columns {
                            ui.checkbox(&mut c.selected, &c.key);
                            ui.add(
                                egui::TextEdit::singleline(&mut c.label)
                                    .desired_width(175.)
                                    .min_size(egui::vec2(165., 0.))
                                    .hint_text("填写显示名称"),
                            );
                            ui.weak(crate::designer::kind(c.kind));
                            ui.end_row();
                        }
                    });
            });
        if ui
            .horizontal(|ui| ui.button("应用到结果列"))
            .inner
            .clicked()
        {
            s.apply(page);
            self.sample = None;
        }
    }
}

#[cfg(test)]
mod tests;
