use desktop_schema::{
    Field, FieldType,
    lookup::{Column, Lookup, Mapping},
};
use eframe::egui::{self, Ui};

fn field_select(
    ui: &mut Ui,
    id: &str,
    value: &mut String,
    targets: &[(String, String)],
    empty: &str,
) {
    let label = targets.iter().find(|(k, _)| k == value).map_or_else(
        || {
            if value.is_empty() {
                empty
            } else {
                value.as_str()
            }
        },
        |(_, l)| l,
    );
    egui::ComboBox::from_id_salt(id)
        .selected_text(label)
        .show_ui(ui, |ui| {
            ui.selectable_value(value, String::new(), empty);
            for (key, label) in targets {
                ui.selectable_value(value, key.clone(), format!("{label}（{key}）"));
            }
        });
}
pub fn show(ui: &mut Ui, f: &mut Field, targets: &[(String, String)]) {
    if !f.edit && f.query.is_empty() && f.lookup.is_none() && f.next_focus.is_empty() {
        return;
    }
    ui.collapsing("回车、查找与回写", |ui| {
        ui.horizontal(|ui| {
            ui.label("回车后焦点");
            field_select(ui, "next-focus", &mut f.next_focus, targets, "默认");
        });
        let mut enabled = f.lookup.is_some();
        if ui
            .add_enabled(
                f.kind != FieldType::Password || enabled,
                egui::Checkbox::new(&mut enabled, "回车查找并选择记录"),
            )
            .changed()
        {
            f.lookup = enabled.then(Lookup::default);
        }
        let Some(rule) = &mut f.lookup else { return };
        egui::Grid::new("lookup-api").show(ui, |ui| {
            super::line(ui, "GET 查找接口", &mut rule.endpoint, true);
            super::line(ui, "查询参数名", &mut rule.parameter, true);
        });
        ui.checkbox(&mut rule.paged, "服务端分页");
        ui.strong("候选表格列");
        let mut remove = None;
        for (i, c) in rule.columns.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut c.source)
                        .hint_text("返回字段，如 department.name")
                        .desired_width(180.),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut c.label)
                        .hint_text("列标题")
                        .desired_width(100.),
                );
                if ui.button("移除").clicked() {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = remove {
            rule.columns.remove(i);
        }
        if ui.button("添加候选列").clicked() {
            rule.columns.push(Column::default());
        }
        ui.checkbox(&mut rule.response_rules, "使用接口返回的 writeback 规则");
        if rule.response_rules {
            return;
        }
        ui.strong("返回字段 → 表单字段");
        let mut remove = None;
        for (i, m) in rule.mappings.iter_mut().enumerate() {
            ui.push_id(i, |ui| {
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut m.source)
                            .hint_text("返回字段路径")
                            .desired_width(160.),
                    );
                    field_select(ui, "writeback", &mut m.target, targets, "选择目标字段");
                    if ui.button("移除").clicked() {
                        remove = Some(i);
                    }
                })
            });
        }
        if let Some(i) = remove {
            rule.mappings.remove(i);
        }
        if ui.button("添加回写字段").clicked() {
            rule.mappings.push(Mapping::default());
        }
    });
}
