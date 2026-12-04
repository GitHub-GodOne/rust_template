use super::{field_lookup, kind, line, order, reorder};
use desktop_schema::{Field, FieldType, Page, ident};
use eframe::egui::{self, Ui};
use std::collections::HashSet;

fn available_parameter(base: &str, used: impl Fn(&str) -> bool) -> String {
    let base = if ident(base) && !matches!(base, "page" | "page_size") {
        base
    } else {
        "keyword"
    };
    let mut name = base.to_owned();
    let mut suffix = 2;
    while used(&name) {
        name = format!("{base}{suffix}");
        suffix += 1;
    }
    name
}

fn query_checkbox(ui: &mut Ui, field: &mut Field, parameters: &HashSet<String>) {
    let mut enabled = !field.query.is_empty();
    if !ui
        .add_enabled(
            field.kind != FieldType::Password || enabled,
            egui::Checkbox::new(&mut enabled, "查询条件"),
        )
        .changed()
    {
        return;
    }
    if enabled {
        let previous = std::mem::take(&mut field.disabled_query);
        let base = if previous.is_empty() {
            field.key.rsplit('.').next().unwrap_or_default()
        } else {
            &previous
        };
        field.query = available_parameter(base, |s| parameters.contains(s));
    } else {
        field.disabled_query = std::mem::take(&mut field.query);
        field.query_required = false;
    }
}

pub(super) fn show(ui: &mut Ui, p: &mut Page) {
    crate::style::card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            crate::style::section(ui, "字段列表");
            if ui.button("添加查询条件").clicked() {
                let key = available_parameter("keyword", |candidate| {
                    p.fields
                        .iter()
                        .any(|f| f.key == candidate || f.query == candidate)
                });
                p.fields.push(Field {
                    key: key.clone(),
                    query: key,
                    label: "关键词".into(),
                    ..Field::default()
                });
            }
            if ui.button("添加字段").clicked() {
                p.fields.push(Field {
                    column: true,
                    ..Default::default()
                });
            }
        });
        let mut change = None;
        let count = p.fields.len();
        let targets: Vec<_> = p
            .fields
            .iter()
            .filter(|f| f.edit || !f.query.is_empty())
            .map(|f| (f.key.clone(), f.label.clone()))
            .collect();
        let parameters: HashSet<_> = p.fields.iter().map(|f| f.query.clone()).collect();
        for (i, f) in p.fields.iter_mut().enumerate() {
            ui.push_id(i, |ui| {
                let label = if f.label.is_empty() {
                    "新字段"
                } else {
                    &f.label
                };
                let heading = format!("{label}     {}  ·  {}", f.key, kind(f.kind));
                let state = egui::collapsing_header::CollapsingState::load_with_default_open(
                    ui.ctx(),
                    ui.make_persistent_id("field-properties"),
                    f.key.is_empty(),
                );
                let mut toggle = false;
                let mut header = state.show_header(ui, |ui| {
                    let size = egui::vec2(
                        (ui.available_width() - 96.).max(40.),
                        ui.spacing().interact_size.y,
                    );
                    ui.allocate_ui_with_layout(
                        size,
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.set_min_width(size.x);
                            toggle = ui
                                .add(egui::Button::selectable(false, heading).truncate())
                                .clicked();
                        },
                    );
                    query_checkbox(ui, f, &parameters);
                });
                if toggle {
                    header.toggle();
                }
                header.body(|ui| {
                    egui::Grid::new(ui.id().with("field")).show(ui, |ui| {
                        line(ui, "数据字段", &mut f.key, true);
                        line(ui, "显示名称", &mut f.label, true);
                        ui.label("GET 查询参数");
                        let param = ui.add_enabled(
                            f.kind != FieldType::Password,
                            egui::TextEdit::singleline(&mut f.query).desired_width(360.),
                        );
                        if param.changed() {
                            f.disabled_query.clear();
                            if f.query.is_empty() {
                                f.query_required = false;
                            }
                        }
                        ui.end_row();
                        ui.label("字段类型");
                        egui::ComboBox::from_id_salt("kind")
                            .selected_text(kind(f.kind))
                            .show_ui(ui, |ui| {
                                for k in [
                                    FieldType::Text,
                                    FieldType::Integer,
                                    FieldType::Number,
                                    FieldType::Boolean,
                                    FieldType::Multiline,
                                    FieldType::Password,
                                ] {
                                    ui.selectable_value(&mut f.kind, k, kind(k));
                                }
                            });
                        ui.end_row();
                    });
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut f.column, "结果列");
                        ui.checkbox(&mut f.edit, "操作表单");
                        ui.add_enabled_ui(f.edit, |ui| ui.checkbox(&mut f.required, "提交必填"));
                        ui.add_enabled_ui(!f.query.trim().is_empty(), |ui| {
                            ui.checkbox(&mut f.query_required, "查询必填")
                        });
                    });
                    field_lookup::show(ui, f, &targets);
                    ui.horizontal(|ui| order(ui, i, count, &mut change));
                });
            });
        }
        reorder(&mut p.fields, change);
    });
}
