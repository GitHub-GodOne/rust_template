use super::{Confirm, Event, Studio, store};
use crate::style;
use desktop_theme as theme;
use eframe::egui::{self, Align, Ui};

impl Studio {
    pub(super) fn permissions(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            style::title(ui, "角色权限");
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                if let Some(pool) = self.db.clone() {
                    let open = ui.button("注册权限码");
                    egui::Popup::menu(&open)
                        .align(egui::RectAlign::BOTTOM_END)
                        .width(320.)
                        .layout(egui::Layout::top_down(Align::Min))
                        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                        .show(|ui| {
                            ui.set_width(300.);
                            for (value, label) in self.new_permission.iter_mut().zip([
                                "权限码",
                                "显示名称",
                                "权限分组",
                            ]) {
                                style::caption(ui, label);
                                theme::form::text(
                                    ui,
                                    style::edit(value)
                                        .id(egui::Id::new(("register-permission", label))),
                                    true,
                                );
                            }
                            if crate::style::primary(ui, "注册").clicked() {
                                if !theme::form::accepts(theme::form::check(
                                    ["权限码", "显示名称", "权限分组"]
                                        .into_iter()
                                        .zip(&self.new_permission)
                                        .map(|(label, value)| (label, value.trim().is_empty())),
                                )) {
                                    return;
                                }
                                ui.close();
                                let [code, name, group] = self.new_permission.clone();
                                self.task(ui.ctx(), "注册接口权限码", async move {
                                    Ok(Event::Registered(
                                        store::register_permission(
                                            &pool,
                                            code.trim().into(),
                                            name,
                                            group,
                                        )
                                        .await?,
                                    ))
                                });
                            }
                        });
                }
            });
        });
        ui.add_space(14.);
        let dirty = self.role_dirty();
        let Some(snapshot) = self.snapshot.as_ref() else {
            ui.label("连接数据库后可管理角色权限");
            return;
        };
        let list_width = (ui.available_width() * 0.24).clamp(172., 252.);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 16.;
            ui.allocate_ui_with_layout(
                egui::vec2(list_width, 0.),
                egui::Layout::top_down(Align::Min),
                |ui| {
                    style::card(ui, |ui| {
                        style::section(ui, "角色");
                        ui.add_space(3.);
                        ui.add_enabled_ui(!dirty, |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("roles-list")
                                .max_height((ui.available_height() - 12.).max(120.))
                                .show(ui, |ui| {
                                    ui.spacing_mut().item_spacing.y = 2.;
                                    for role in &snapshot.roles {
                                        let tenant = role.tenant.map_or_else(
                                            || "全局".into(),
                                            |id| format!("租户 {id}"),
                                        );
                                        if ui
                                            .push_id(role.id, |ui| {
                                                style::role_row(
                                                    ui,
                                                    &role.name,
                                                    self.role == Some(role.id),
                                                )
                                            })
                                            .inner
                                            .on_hover_text(format!(
                                                "{} · {} · #{}",
                                                role.code, tenant, role.id
                                            ))
                                            .clicked()
                                        {
                                            self.role = Some(role.id);
                                            self.grants = snapshot
                                                .grants
                                                .get(&role.id)
                                                .cloned()
                                                .unwrap_or_default();
                                        }
                                    }
                                });
                        })
                        .response
                        .on_disabled_hover_text("保存或撤销修改后可切换角色");
                    });
                },
            );
            ui.vertical(|ui| {
                style::card(ui, |ui| {
                    let Some(role) = snapshot.roles.iter().find(|r| Some(r.id) == self.role) else {
                        ui.label("请选择角色");
                        return;
                    };
                    ui.horizontal(|ui| {
                        style::section(ui, &role.name);
                        if dirty {
                            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                                if style::primary(ui, "保存权限").clicked() {
                                    self.confirm = Some(Confirm::Grant);
                                }
                                if ui.button("撤销更改").clicked() {
                                    self.grants =
                                        snapshot.grants.get(&role.id).cloned().unwrap_or_default();
                                }
                            });
                        }
                    });
                    if role.code == "super_admin" {
                        ui.label("超级管理员拥有全部权限");
                        return;
                    }
                    ui.add(style::edit(&mut self.perm_search).hint_text("搜索权限名称或权限码"));
                    let mut groups =
                        std::collections::BTreeMap::<&str, Vec<&store::Permission>>::new();
                    for p in &snapshot.permissions {
                        if p.name.contains(&self.perm_search) || p.code.contains(&self.perm_search)
                        {
                            groups.entry(&p.group).or_default().push(p);
                        }
                    }
                    if groups.is_empty() {
                        ui.weak("没有匹配的权限");
                    }
                    egui::ScrollArea::vertical()
                        .id_salt(("grants", role.id))
                        .max_height((ui.available_height() - 18.).max(100.))
                        .show(ui, |ui| {
                            let widgets = &mut ui.visuals_mut().widgets;
                            for widget in [
                                &mut widgets.inactive,
                                &mut widgets.hovered,
                                &mut widgets.active,
                            ] {
                                widget.corner_radius = 3.into();
                            }
                            for (group, perms) in groups {
                                egui::CollapsingHeader::new(
                                    egui::RichText::new(group).font(style::heading(14.)),
                                )
                                .id_salt((role.id, group, !self.perm_search.is_empty()))
                                .default_open(!self.perm_search.is_empty() || perms.len() <= 5)
                                .show(ui, |ui| {
                                    for p in perms {
                                        let mut checked = self.grants.contains(&p.id);
                                        ui.horizontal(|ui| {
                                            if ui.checkbox(&mut checked, &p.name).changed() {
                                                if checked {
                                                    self.grants.insert(p.id);
                                                } else {
                                                    self.grants.remove(&p.id);
                                                }
                                            }
                                            ui.with_layout(
                                                egui::Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    ui.add(
                                                        egui::Label::new(
                                                            egui::RichText::new(&p.code)
                                                                .monospace()
                                                                .size(12.)
                                                                .color(style::MUTED),
                                                        )
                                                        .truncate(),
                                                    )
                                                    .on_hover_text(&p.code);
                                                },
                                            );
                                        });
                                    }
                                });
                            }
                        });
                });
            });
        });
    }
}
