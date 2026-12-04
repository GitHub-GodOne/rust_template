use super::{Inputs, as_input};
use crate::worker::{Task, Worker};
use anyhow::{Context, Result, ensure};
use desktop_schema::{
    Field, FieldType,
    lookup::{Lookup, Mapping, validate_mappings},
    query::QueryRows,
};
use eframe::egui::{self, Ui};
use serde_json::Value;
use std::collections::HashMap;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Default)]
pub(super) enum Scope {
    #[default]
    Edit,
    Query,
}
impl Scope {
    fn key(self, f: &Field) -> &str {
        match self {
            Self::Edit => &f.key,
            Self::Query => &f.query,
        }
    }
}
fn at<'a>(row: &'a Value, path: &str) -> Option<&'a Value> {
    path.split('.').try_fold(row, |v, segment| v.get(segment))
}
fn writeback(row: &Value, mappings: &[Mapping], fields: &[&Field], scope: Scope) -> Result<Inputs> {
    let target = |key: &str| {
        fields
            .iter()
            .copied()
            .find(|f| f.key == key && f.kind != FieldType::Password)
    };
    validate_mappings(mappings, |key| target(key).is_some())?;
    let mut changes = Inputs::new();
    for m in mappings {
        let f = target(&m.target).context("当前表单没有该回写字段")?;
        let value = at(row, &m.source).with_context(|| format!("选中记录缺少字段 {}", m.source))?;
        ensure!(
            !value.is_array() && !value.is_object(),
            "{} 需要标量值",
            m.source
        );
        let text = as_input(value);
        let valid = text.is_empty()
            || match f.kind {
                FieldType::Integer => text.parse::<i64>().is_ok(),
                FieldType::Number => text.parse::<f64>().is_ok_and(f64::is_finite),
                FieldType::Boolean => text.parse::<bool>().is_ok(),
                _ => true,
            };
        ensure!(valid, "{} 的值与字段类型不符", f.label);
        changes.insert(scope.key(f).to_owned(), text);
    }
    Ok(changes)
}

const PAGE_SIZE: usize = 40;
struct Results {
    rows: Vec<Value>,
    total: usize,
    rules: Vec<Mapping>,
}
struct Picker {
    source: String,
    next: String,
    label: String,
    term: String,
    rule: Lookup,
    page: usize,
    task: Option<Task<Results>>,
    result: Option<Results>,
    error: Option<String>,
}
impl Picker {
    fn fetch(&mut self, page: usize, worker: &Worker) {
        self.page = page;
        self.error = None;
        self.result = None;
        let rule = self.rule.clone();
        let term = self.term.clone();
        self.task = Some(worker.request(move |server| {
            let mut params = vec![(rule.parameter.as_str(), term)];
            if rule.paged {
                params.extend([
                    ("page", page.to_string()),
                    ("page_size", PAGE_SIZE.to_string()),
                ]);
            }
            let data: Value = server.get(&rule.endpoint, &params)?;
            let records = if !rule.paged && data.get("total").is_none() {
                data.get("items").unwrap_or(&data)
            } else {
                &data
            };
            let query = QueryRows::parse(records)?;
            if rule.paged {
                ensure!(
                    query.server_total.is_some(),
                    "该查找接口未返回分页结果，请检查分页配置"
                );
                ensure!(
                    data.get("page")
                        .is_none_or(|p| p.as_u64() == Some(page as u64)),
                    "接口返回了错误页码"
                );
            } else {
                ensure!(
                    query.server_total.is_none(),
                    "该查找接口返回分页结果，请启用服务端分页"
                );
            }
            let rules = if rule.response_rules {
                serde_json::from_value(
                    data.get("writeback")
                        .context("接口响应缺少 writeback 回写规则")?
                        .clone(),
                )?
            } else {
                rule.mappings
            };
            Ok(Results {
                total: query.server_total.unwrap_or(query.items.len()),
                rows: query.items.to_vec(),
                rules,
            })
        }));
    }
}

#[derive(Default)]
pub(super) struct FormInput {
    widgets: HashMap<String, egui::Id>,
    composing: Option<egui::Id>,
    focus: Option<String>,
    picker: Option<Picker>,
}
impl FormInput {
    /// Consume configured Enter actions before TextEdit inserts a newline or drops focus.
    pub fn field(
        &mut self,
        ui: &mut Ui,
        f: &Field,
        value: &mut String,
        form: desktop_schema::layout::Form,
        worker: &Worker,
    ) -> bool {
        let configured = f.lookup.is_some() || !f.next_focus.is_empty();
        let focused = self
            .widgets
            .get(&f.key)
            .copied()
            .filter(|id| ui.memory(|m| m.has_focus(*id)));
        let mut ime_enter = focused.is_some() && self.composing == focused;
        if let Some(id) = focused {
            ui.input(|i| {
                for event in &i.events {
                    match event {
                        egui::Event::Ime(egui::ImeEvent::Preedit(_)) => {
                            self.composing = Some(id);
                            ime_enter = true;
                        }
                        egui::Event::Ime(egui::ImeEvent::Commit(_) | egui::ImeEvent::Disabled) => {
                            self.composing = None;
                            ime_enter = true;
                        }
                        _ => {}
                    }
                }
            });
        } else if self
            .widgets
            .get(&f.key)
            .is_some_and(|id| self.composing == Some(*id))
        {
            self.composing = None;
        }
        let enter = ui.is_enabled()
            && self.picker.is_none()
            && configured
            && focused.is_some()
            && !ime_enter
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        let r = desktop_theme::form::input(ui, f, value, form);
        self.widgets.insert(f.key.clone(), r.id);
        if self.focus.as_deref() == Some(&f.key) && ui.is_enabled() {
            r.request_focus();
            r.scroll_to_me(None);
            self.focus = None;
        }
        if enter {
            if let Some(rule) = &f.lookup {
                if value.trim().is_empty() {
                    desktop_theme::diagnostics::hint(format!("请先输入{}", f.label));
                } else {
                    let mut picker = Picker {
                        source: f.key.clone(),
                        next: f.next_focus.clone(),
                        label: f.label.clone(),
                        term: value.trim().into(),
                        rule: rule.clone(),
                        page: 1,
                        task: None,
                        result: None,
                        error: None,
                    };
                    picker.fetch(1, worker);
                    self.picker = Some(picker);
                }
            } else {
                self.focus = Some(f.next_focus.clone());
            }
            ui.ctx().request_repaint();
        }
        !configured && !ime_enter && r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
    }

    pub fn modal(
        &mut self,
        ui: &Ui,
        worker: &Worker,
        fields: &[&Field],
        values: &mut Inputs,
        scope: Scope,
    ) -> bool {
        let Some(picker) = &mut self.picker else {
            return false;
        };
        if let Some(result) = Task::poll(&mut picker.task) {
            match result {
                Ok(result) => picker.result = Some(result),
                Err(e) => {
                    picker.error = Some(crate::failure(
                        "FIELD_LOOKUP",
                        &format!("字段查找 · {}", picker.label),
                        &e,
                    ))
                }
            }
        }
        let mut close = false;
        let mut next_page = None;
        let mut selected = None;
        egui::Modal::new(ui.id().with(("field-lookup", &picker.source))).show(ui.ctx(), |ui| {
            ui.set_width(540_f32.min(ui.ctx().screen_rect().width() - 50.).max(220.));
            ui.heading(format!("选择{}", picker.label));
            ui.label(format!("查询条件　{}", picker.term));
            if picker.task.is_some() {
                ui.spinner();
            }
            if let Some(err) = &picker.error {
                ui.colored_label(egui::Color32::DARK_RED, err);
                if ui.button("重新查询").clicked() {
                    next_page = Some(picker.page);
                }
            }
            if let Some(rows) = &picker.result {
                if rows.rows.is_empty() {
                    ui.label("没有匹配的记录，可返回修改查询条件。");
                }
                egui::ScrollArea::both().max_height(300.).show(ui, |ui| {
                    egui::Grid::new("candidates").striped(true).show(ui, |ui| {
                        ui.label("");
                        for col in &picker.rule.columns {
                            ui.strong(&col.label);
                        }
                        ui.end_row();
                        for (i, row) in rows.rows.iter().enumerate() {
                            if ui.button("选择").clicked() {
                                selected = Some(i);
                            }
                            for col in &picker.rule.columns {
                                let label =
                                    at(row, &col.source).map_or_else(|| "—".into(), as_input);
                                if ui.selectable_label(false, label).clicked() {
                                    selected = Some(i);
                                }
                            }
                            ui.end_row();
                        }
                    });
                });
                if picker.rule.paged {
                    ui.horizontal(|ui| {
                        let pages = rows.total.div_ceil(PAGE_SIZE).max(1);
                        if ui
                            .add_enabled(picker.page > 1, egui::Button::new("上一页"))
                            .clicked()
                        {
                            next_page = Some(picker.page - 1);
                        }
                        ui.label(format!("{} / {pages}", picker.page));
                        if ui
                            .add_enabled(picker.page < pages, egui::Button::new("下一页"))
                            .clicked()
                        {
                            next_page = Some(picker.page + 1);
                        }
                    });
                }
            }
            close = ui.button("返回表单").clicked()
                || ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        });
        if let Some(page) = next_page {
            picker.fetch(page, worker);
        }
        if let (Some(i), Some(rows)) = (selected, &picker.result) {
            match writeback(&rows.rows[i], &rows.rules, fields, scope) {
                Ok(changes) => {
                    values.extend(changes);
                    self.focus = Some(if picker.next.is_empty() {
                        picker.source.clone()
                    } else {
                        picker.next.clone()
                    });
                    close = true;
                }
                Err(e) => picker.error = Some(crate::failure("FIELD_MAPPING", &picker.label, &e)),
            }
        }
        if close {
            if selected.is_none() {
                self.focus = Some(picker.source.clone());
            }
            self.picker = None;
            ui.ctx().request_repaint();
        }
        true
    }
}
