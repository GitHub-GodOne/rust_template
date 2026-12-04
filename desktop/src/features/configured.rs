use crate::{
    api::{Identity, ReauthRequired},
    catalog::Entry,
    features::records::Row,
    worker::{Task, Worker},
};
use anyhow::{Context, Result, ensure};
#[cfg(test)]
use desktop_schema::Field;
use desktop_schema::{Action, FieldType, Operation, Verb};
use eframe::egui::{self, Ui};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
type Inputs = BTreeMap<String, String>;
mod lookup;
use desktop_schema::layout::{Form, Region};
use lookup::{FormInput, Scope};
#[cfg(test)]
mod tests;

#[derive(Default)]
pub struct Controls {
    query_input: FormInput,
    edit_input: FormInput,
    query: Inputs,
    pub parameters: Vec<(String, String)>,
    dialog: Option<Dialog>,
    pending: Option<Task<Value>>,
    loading_details: bool,
    prefill: bool,
    note: Option<String>,
}
struct Dialog {
    action: Action,
    path: String,
    values: Inputs,
    record: Option<Value>,
    edit_keys: Vec<String>,
    detail_path: Option<String>,
    password: Option<String>,
    error: Option<String>,
}
fn payload(entry: &Entry, action: &Action, values: &Inputs) -> Result<Value> {
    let fields = || entry.fields.iter().filter(|f| action.includes_input(f));
    desktop_theme::form::check(fields().filter(|f| f.required).map(|f| {
        let value = values.get(&f.key).map_or("", String::as_str);
        (
            f.label.as_str(),
            if f.kind == FieldType::Password {
                value.is_empty()
            } else {
                value.trim().is_empty()
            },
        )
    }))?;
    let mut out = Map::new();
    for f in fields() {
        let v = values.get(&f.key).map_or("", String::as_str);
        let v = if matches!(f.kind, FieldType::Integer | FieldType::Number) {
            v.trim()
        } else {
            v
        };
        if v.is_empty() {
            continue;
        }
        let val = match f.kind {
            FieldType::Integer => Value::from(
                v.parse::<i64>()
                    .with_context(|| format!("{} 应为整数", f.label))?,
            ),
            FieldType::Number => {
                let n = v
                    .parse::<f64>()
                    .with_context(|| format!("{} 应为数字", f.label))?;
                ensure!(n.is_finite(), "数字超出范围");
                Value::from(n)
            }
            FieldType::Boolean => Value::Bool(v.parse().context("请选择是或否")?),
            _ => Value::String(v.into()),
        };
        out.insert(f.key.clone(), val);
    }
    Ok(Value::Object(out))
}
fn as_input(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        _ => v.to_string(),
    }
}
fn execute(server: &mut crate::api::Server, verb: Verb, path: &str, body: Value) -> Result<Value> {
    if verb == Verb::Get {
        let query = body
            .as_object()
            .into_iter()
            .flatten()
            .map(|(k, v)| (k.as_str(), as_input(v)))
            .collect::<Vec<_>>();
        server.get(path, &query)
    } else {
        server.write(
            reqwest::Method::from_bytes(verb.name().as_bytes())?,
            path,
            body,
        )
    }
}
impl Controls {
    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }
    pub fn clear_query(&mut self) {
        self.query_input = Default::default();
        self.query.clear();
        self.parameters.clear();
    }
    pub fn check_parameters(page: &Entry, params: &[(String, String)]) -> Result<()> {
        if page.native.is_some() {
            return Ok(());
        }
        desktop_theme::form::check(
            page.fields
                .iter()
                .filter(|f| !f.query.is_empty() && f.query_required)
                .map(|f| {
                    (
                        f.label.as_str(),
                        !params
                            .iter()
                            .any(|(k, v)| k == &f.query && !v.trim().is_empty()),
                    )
                }),
        )
    }

    pub fn apply_query(&mut self, page: &Entry) -> Result<()> {
        let params: Vec<_> = self
            .query
            .iter()
            .filter(|(_, v)| !v.trim().is_empty())
            .map(|(k, v)| (k.clone(), v.trim().into()))
            .collect();
        Self::check_parameters(page, &params)?;
        self.parameters = params;
        Ok(())
    }
    pub fn query_fields(&mut self, ui: &mut Ui, page: &Entry, worker: &Worker) -> bool {
        let mut enter = false;
        let fields = Region::Inputs(Form::Query).fields(&page.fields);
        desktop_theme::form::arrange(ui, &fields, Form::Query, |ui, f| {
            enter |= self.query_input.field(
                ui,
                f,
                self.query.entry(f.query.clone()).or_default(),
                Form::Query,
                worker,
            );
        });
        !self
            .query_input
            .modal(ui, worker, &fields, &mut self.query, Scope::Query)
            && enter
    }
    pub fn poll(&mut self) -> bool {
        let Some(result) = Task::poll(&mut self.pending) else {
            return false;
        };
        let Some(d) = &mut self.dialog else {
            return false;
        };
        let read = std::mem::take(&mut self.loading_details);
        match result {
            Ok(v) if self.prefill => {
                self.prefill = false;
                for k in &d.edit_keys {
                    if let Some(value) = v.get(k) {
                        d.values.insert(k.clone(), as_input(value));
                    }
                }
                d.detail_path = None;
            }
            Ok(v) if read => {
                d.record = Some(v);
            }
            Ok(_) => {
                self.note = Some(format!("{}成功", d.action.title));
                self.dialog = None;
                return true;
            }
            Err(e) => {
                self.prefill = false;
                if e.is::<ReauthRequired>() {
                    d.password = Some(String::new());
                }
                d.error = Some(crate::failure("ACTION", &d.action.title, &e));
            }
        }
        false
    }
    pub fn editor_title(&self) -> Option<&str> {
        self.dialog
            .as_ref()
            .filter(|d| matches!(d.action.operation, Operation::Create | Operation::Update))
            .map(|d| d.action.title.as_str())
    }

    pub fn actions(
        &mut self,
        ui: &mut Ui,
        worker: &Worker,
        page: &Entry,
        user: &Identity,
        row: Option<&Row>,
    ) {
        ui.horizontal_wrapped(|ui| {
            for a in page
                .actions
                .iter()
                .filter(|a| user.permits(&a.permission) && user.in_roles(&a.roles))
            {
                let id = row.and_then(|r| r.id.as_deref());
                let enabled = self.dialog.is_none() && (!a.path.contains("{id}") || id.is_some());
                if ui
                    .add_enabled(enabled, egui::Button::new(&a.title))
                    .clicked()
                {
                    match a.render_path(id) {
                        Err(e) => self.note = Some(crate::failure("RECORD_ID", &a.title, &e)),
                        Ok(path) => {
                            self.edit_input = Default::default();
                            let mut values = Inputs::new();
                            if a.operation == Operation::Update
                                && let Some(row) = row
                            {
                                values.extend(
                                    row.edit_values
                                        .iter()
                                        .map(|(k, v)| (k.clone(), as_input(v))),
                                );
                            }
                            let detail_path = if a.operation == Operation::Update {
                                page.actions
                                    .iter()
                                    .find(|detail| {
                                        detail.operation == Operation::Detail
                                            && user.permits(&detail.permission)
                                            && user.in_roles(&detail.roles)
                                    })
                                    .and_then(|detail| detail.render_path(id).ok())
                            } else {
                                None
                            };
                            if let Some(target) = detail_path.clone() {
                                self.prefill = true;
                                self.pending = Some(worker.request(move |s| s.get(&target, &[])));
                            } else if a.method == Verb::Get && a.fields.is_empty() {
                                let target = path.clone();
                                self.pending = Some(worker.request(move |s| s.get(&target, &[])));
                                self.loading_details = true;
                            }
                            self.dialog = Some(Dialog {
                                action: a.clone(),
                                path,
                                values,
                                record: None,
                                detail_path,
                                edit_keys: page
                                    .fields
                                    .iter()
                                    .filter(|f| {
                                        a.includes_input(f) && f.kind != FieldType::Password
                                    })
                                    .map(|f| f.key.clone())
                                    .collect(),
                                password: None,
                                error: None,
                            });
                        }
                    }
                }
            }
        });
        if let Some(note) = &self.note {
            ui.label(note);
        }
        if self.editor_title().is_none()
            && let Some(d) = &self.dialog
        {
            egui::Window::new(d.action.title.clone())
                .id(ui.id().with("configured-action"))
                .default_width(360.)
                .resizable(true)
                .vscroll(true)
                .show(ui.ctx(), |ui| self.form(ui, worker, page));
        }
    }

    pub fn form(&mut self, ui: &mut Ui, worker: &Worker, page: &Entry) {
        let Some(d) = &mut self.dialog else { return };
        let mut close = false;
        let read = d.action.method == Verb::Get;
        if read && (d.record.is_some() || d.action.fields.is_empty()) {
            if let Some(record) = &d.record {
                if record.is_object() {
                    for f in page.fields.iter().filter(|f| f.column) {
                        let val = f
                            .key
                            .split('.')
                            .try_fold(record, |v, k| v.get(k))
                            .map_or_else(|| "—".into(), as_input);
                        ui.horizontal_wrapped(|ui| {
                            ui.strong(&f.label);
                            ui.label(val);
                        });
                    }
                } else {
                    ui.label(as_input(record));
                }
            }
        } else {
            if d.action.operation == Operation::Delete {
                ui.label(format!("确认删除所选记录？（{}）", d.path));
            }
            let fields: Vec<_> = d
                .action
                .input_indices(&page.fields)
                .into_iter()
                .map(|i| &page.fields[i])
                .collect();
            desktop_theme::form::arrange(ui, &fields, Form::Edit, |ui, f| {
                ui.add_enabled_ui(self.pending.is_none() && d.detail_path.is_none(), |ui| {
                    self.edit_input.field(
                        ui,
                        f,
                        d.values.entry(f.key.clone()).or_default(),
                        Form::Edit,
                        worker,
                    )
                });
            });
            if self
                .edit_input
                .modal(ui, worker, &fields, &mut d.values, Scope::Edit)
            {
                return;
            }
        }
        if let Some(pass) = &mut d.password {
            ui.label("当前账户密码");
            desktop_theme::form::text(ui, egui::TextEdit::singleline(pass).password(true), true);
        }
        if let Some(e) = &d.error {
            ui.colored_label(egui::Color32::DARK_RED, e);
        }
        if self.pending.is_some() {
            ui.spinner();
            return;
        }
        ui.horizontal(|ui| {
            if (!read || d.record.is_none())
                && ui
                    .button(if d.detail_path.is_some() {
                        "重新读取详情"
                    } else if read {
                        "查询"
                    } else {
                        "确认提交"
                    })
                    .clicked()
            {
                let load_detail = d.detail_path.is_some();
                let body = if d.password.as_ref().is_some_and(String::is_empty) {
                    Err(anyhow::anyhow!("请填写必填项：当前账户密码"))
                } else if load_detail {
                    Ok(Value::Null)
                } else {
                    payload(page, &d.action, &d.values)
                };
                match body {
                    Err(e) => desktop_theme::diagnostics::hint(e.to_string()),
                    Ok(body) => {
                        let verb = if load_detail {
                            Verb::Get
                        } else {
                            d.action.method
                        };
                        let path = d.detail_path.clone().unwrap_or_else(|| d.path.clone());
                        let pwd = d.password.as_mut().map(std::mem::take);
                        self.prefill = load_detail;
                        d.error = None;
                        self.loading_details = read;
                        self.pending = Some(worker.request(move |s| {
                            if let Some(password) = pwd {
                                s.confirm_password(password)?;
                            }
                            execute(s, verb, &path, body)
                        }));
                    }
                }
            }
            if ui
                .button(
                    if matches!(d.action.operation, Operation::Create | Operation::Update) {
                        "取消"
                    } else {
                        "关闭"
                    },
                )
                .clicked()
            {
                close = true;
            }
        });
        if close {
            self.dialog = None;
        }
    }
}
