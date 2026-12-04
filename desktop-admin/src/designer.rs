use crate::{reference::Kind, store::Role};
use desktop_schema::{
    Action, FieldType, Operation, Page, Verb,
    builtin::{GROUPS, RESOURCES},
};
use desktop_theme as theme;
use eframe::egui::{self, Ui};
mod field_lookup;
mod fields;
mod preview;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Pane {
    #[default]
    Menu,
    Fields,
    Actions,
    Preview,
}
fn line(ui: &mut Ui, label: &str, value: &mut String, required: bool) {
    ui.label(label);
    theme::form::text(
        ui,
        egui::TextEdit::singleline(value)
            .desired_width(360.)
            .min_size(egui::vec2(205., 0.)),
        required,
    );
    ui.end_row();
}
fn roles(ui: &mut Ui, ids: &mut Vec<i32>, available: &[Role]) {
    ui.collapsing(
        format!(
            "可见角色 · {}",
            if ids.is_empty() {
                "全部".into()
            } else {
                format!("{} 个", ids.len())
            }
        ),
        |ui| {
            for role in available {
                let mut on = ids.contains(&role.id);
                if ui
                    .checkbox(
                        &mut on,
                        format!("{} · {} · #{}", role.name, role.code, role.id),
                    )
                    .changed()
                {
                    if on {
                        ids.push(role.id);
                    } else {
                        ids.retain(|id| *id != role.id);
                    }
                }
            }
        },
    );
}

pub fn page(
    ui: &mut Ui,
    p: &mut Page,
    pane: &mut Pane,
    available: &[Role],
    probe: &mut crate::probe::Probe,
    lookup: &mut Option<Kind>,
) -> Option<crate::probe::Request> {
    let mut request = None;
    crate::style::segments(ui, |ui| {
        for (v, label) in [
            (Pane::Menu, "菜单与接口"),
            (Pane::Fields, "字段与查询"),
            (Pane::Actions, "操作按钮"),
            (Pane::Preview, "页面预览"),
        ] {
            if crate::style::segment(ui, label, *pane == v).clicked() {
                *pane = v;
            }
        }
    });
    ui.add_space(12.);
    if p.native && matches!(pane, Pane::Fields | Pane::Actions) {
        crate::style::section(ui, "内置原生页面");
        if ui
            .button("切换为接口配置页面")
            .on_hover_text("切换后可自定义字段和操作")
            .clicked()
        {
            p.native = false;
        }
        return None;
    }
    match pane {
        Pane::Menu => {
            if ui.available_width() >= 860. {
                ui.spacing_mut().item_spacing.x = 16.;
                ui.columns(2, |columns| {
                    menu_details(&mut columns[0], p);
                    access_details(&mut columns[1], p, available, lookup);
                });
            } else {
                menu_details(ui, p);
                access_details(ui, p, available, lookup);
            }
        }
        Pane::Fields => {
            request = probe.show(ui, p);
            ui.add_space(8.);
            fields::show(ui, p);
        }
        Pane::Actions => {
            crate::style::card(ui, |ui| {
                ui.horizontal(|ui| {
                    crate::style::section(ui, "已配置的操作");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.menu_button("添加操作", |ui| {
                            for op in [
                                Operation::Create,
                                Operation::Detail,
                                Operation::Update,
                                Operation::Delete,
                                Operation::Custom,
                            ] {
                                if ui.button(format!("＋ {}", operation(op))).clicked() {
                                    p.actions.push(Action::new(op, &p.endpoint));
                                    ui.close();
                                }
                            }
                        })
                    });
                });
                let mut change = None;
                let count = p.actions.len();
                for (i, a) in p.actions.iter_mut().enumerate() {
                    ui.push_id(i, |ui| {
                        let heading = format!("{}     {}  {}", a.title, a.method.name(), a.path);
                        egui::CollapsingHeader::new(heading)
                            .id_salt("action-properties")
                            .show(ui, |ui| {
                                ui.horizontal(|ui| order(ui, i, count, &mut change));
                                egui::Grid::new(ui.id().with("action")).show(ui, |ui| {
                                    line(ui, "按钮文字", &mut a.title, true);
                                    line(ui, "接口路径", &mut a.path, true);
                                    ui.label("请求方法");
                                    egui::ComboBox::from_id_salt("verb")
                                        .selected_text(a.method.name())
                                        .show_ui(ui, |ui| {
                                            for v in [
                                                Verb::Get,
                                                Verb::Post,
                                                Verb::Put,
                                                Verb::Patch,
                                                Verb::Delete,
                                            ] {
                                                ui.selectable_value(&mut a.method, v, v.name());
                                            }
                                        });
                                    ui.end_row();
                                    line(ui, "操作权限码", &mut a.permission, false);
                                });
                                roles(ui, &mut a.roles, available);
                                if matches!(
                                    a.operation,
                                    Operation::Create | Operation::Update | Operation::Custom
                                ) {
                                    let field_summary = if a.fields.is_empty()
                                        && matches!(
                                            a.operation,
                                            Operation::Create | Operation::Update
                                        ) {
                                        "全部".to_owned()
                                    } else {
                                        a.fields.len().to_string()
                                    };
                                    ui.collapsing(
                                        format!("提交字段 · {field_summary}"),
                                        |ui| {
                                            for f in p.fields.iter().filter(|f| f.edit) {
                                                let mut on = a.fields.contains(&f.key);
                                                if ui.checkbox(&mut on, &f.label).changed() {
                                                    if on {
                                                        a.fields.push(f.key.clone());
                                                    } else {
                                                        a.fields.retain(|k| *k != f.key);
                                                    }
                                                }
                                            }
                                        },
                                    );
                                }
                            });
                    });
                }
                reorder(&mut p.actions, change);
            });
        }
        Pane::Preview => preview::show(ui, p),
    }
    request
}
fn operation(op: Operation) -> &'static str {
    match op {
        Operation::Create => "新增",
        Operation::Detail => "详情",
        Operation::Update => "编辑",
        Operation::Delete => "删除",
        Operation::Custom => "自定义",
    }
}
pub(crate) fn kind(k: FieldType) -> &'static str {
    match k {
        FieldType::Text => "文本",
        FieldType::Integer => "整数",
        FieldType::Number => "数值",
        FieldType::Boolean => "是 / 否",
        FieldType::Multiline => "多行文本",
        FieldType::Password => "密码",
    }
}
pub enum Change {
    Move(usize, usize),
    Remove(usize),
}
pub fn order(ui: &mut Ui, i: usize, count: usize, change: &mut Option<Change>) {
    if ui.add_enabled(i > 0, egui::Button::new("上移")).clicked() {
        *change = Some(Change::Move(i, i - 1));
    }
    if ui
        .add_enabled(i + 1 < count, egui::Button::new("下移"))
        .clicked()
    {
        *change = Some(Change::Move(i, i + 1));
    }
    if ui.button("移除").clicked() {
        *change = Some(Change::Remove(i));
    }
}
pub fn reorder<T>(items: &mut Vec<T>, change: Option<Change>) {
    match change {
        Some(Change::Move(a, b)) => items.swap(a, b),
        Some(Change::Remove(i)) => {
            items.remove(i);
        }
        None => {}
    }
}

fn menu_details(ui: &mut Ui, p: &mut Page) {
    use crate::style;
    style::card(ui, |ui| {
        style::section(ui, "菜单信息");
        ui.add_space(4.);
        style::caption(ui, "显示名称");
        theme::form::text(ui, style::edit(&mut p.title), true);
        ui.columns(2, |cols| {
            cols[0].vertical(|ui| {
                style::caption(ui, "菜单编码");
                ui.add_enabled_ui(!p.native, |ui| {
                    theme::form::text(ui, style::edit(&mut p.key), true)
                });
            });
            cols[1].vertical(|ui| {
                style::caption(ui, "交易码");
                ui.add(
                    style::edit(&mut p.transaction_code)
                        .hint_text(desktop_schema::codes::default_code(&p.key))
                        .char_limit(6),
                )
                .on_hover_text("留空使用默认交易码");
            });
        });
        style::caption(ui, "菜单分组");
        egui::ComboBox::from_id_salt("section")
            .width(ui.available_width())
            .selected_text(&p.group)
            .show_ui(ui, |ui| {
                for &group in GROUPS {
                    ui.selectable_value(&mut p.group, group.to_owned(), group);
                }
            });
        ui.add_space(4.);
        ui.separator();
        style::toggle(ui, &mut p.enabled, "在客户端显示");
    });
}

fn access_details(ui: &mut Ui, p: &mut Page, available: &[Role], lookup: &mut Option<Kind>) {
    use crate::style;
    style::card(ui, |ui| {
        style::section(ui, "接口与权限");
        ui.add_space(4.);
        if Kind::Permission.field(ui, &mut p.permission) {
            *lookup = Some(Kind::Permission);
        }
        if !p.native {
            if Kind::Endpoint.field(ui, &mut p.endpoint) {
                *lookup = Some(Kind::Endpoint);
            }
            style::caption(ui, "主键字段");
            ui.horizontal_wrapped(|ui| {
                theme::form::text(ui, style::edit(&mut p.id_field).desired_width(112.), true);
                style::toggle(ui, &mut p.paged, "服务端分页")
                    .on_hover_text("分页响应使用 items 和 total");
            });
        }
        if RESOURCES.iter().any(|r| r.key == p.key) {
            style::toggle(ui, &mut p.native, "使用内置原生页面");
        }
        ui.add_space(4.);
        ui.separator();
        roles(ui, &mut p.roles, available);
    });
}
