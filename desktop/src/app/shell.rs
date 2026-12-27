use super::*;
use crate::ui::chrome::{self, avatar, key_value, section};
use crate::ui::navigation::{MenuSource, group_resources};
use chrono::Local;
use eframe::egui::{Align2, FontId, Sense, Stroke, StrokeKind};

impl Desktop {
    fn route(&mut self, key: &str) {
        if let Some(r) = self.entries.iter().find(|r| r.key == key).cloned() {
            self.open(r);
        }
    }
    fn menu_trigger(&mut self, source: MenuSource, response: &egui::Response) {
        if self.menu.trigger(source, response) {
            self.search = Default::default();
            response
                .ctx
                .memory_mut(|m| m.surrender_focus(egui::Id::new("menu-search")));
            egui::Popup::close_all(&response.ctx);
        }
    }
    pub(super) fn toolbar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("tools")
            .exact_height(45.)
            .show_separator_line(false)
            .frame(theme::frame(chrome::BAR, 0))
            .show(ctx, |ui| {
                let area = ui.max_rect();
                ui.painter().hline(
                    area.x_range(),
                    area.bottom() - 1.,
                    Stroke::new(2., chrome::RAIL_BLUE),
                );
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.;
                    let (_, r) = ui.allocate_space(egui::vec2(chrome::RAIL, 45.));
                    let click = ui.interact(r, MenuSource::All.id(), Sense::click());
                    ui.painter().rect_filled(r, 0., chrome::RAIL_BLUE);
                    for dy in [-5., 0., 5.] {
                        ui.painter().hline(
                            r.center().x - 6. ..=r.center().x + 6.,
                            r.center().y + dy,
                            Stroke::new(1.4, Color32::WHITE),
                        );
                    }
                    click.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "全部功能菜单")
                    });
                    self.menu_trigger(MenuSource::All, &click);
                    if let Some(r) = self.search.show(ui, &self.entries) {
                        self.open(r);
                    }
                    if ui.memory(|m| m.has_focus(egui::Id::new("menu-search"))) {
                        self.menu.close();
                    }
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        ui.add_space(8.);
                        self.account_menu(ui);
                        ui.add_space(14.);
                        if chrome::tool(ui, "锁屏", 7, true) {
                            self.lock_screen(ctx);
                        }
                        for (name, key, icon) in [
                            ("任务", "scheduled-tasks", 2),
                            ("工单", "work-orders", 8),
                            ("消息", "im", 6),
                        ] {
                            let allowed = self.entries.iter().any(|r| r.key == key);
                            if chrome::tool(ui, name, icon, allowed) {
                                self.route(key);
                            }
                        }
                    });
                });
            });
    }
    fn account_menu(&mut self, ui: &mut egui::Ui) {
        let (_, r) = ui.allocate_space(egui::vec2(134., 40.));
        let response = ui.interact(r, egui::Id::new("account-menu"), Sense::click());
        let Some(user) = self.identity.as_ref() else {
            return;
        };
        let p = ui.painter();
        avatar(ui, egui::pos2(r.left() + 19., r.center().y), 16.);
        let x = r.left() + 42.;
        let name = &user.name;
        let shown: String = name.chars().take(8).collect();
        let info = user
            .current_department
            .as_ref()
            .map_or("当前账户", |d| d.name.as_str());
        p.text(
            egui::pos2(x, r.center().y - 7.),
            Align2::LEFT_CENTER,
            shown,
            FontId::proportional(13.),
            theme::INK,
        );
        p.text(
            egui::pos2(x, r.center().y + 8.),
            Align2::LEFT_CENTER,
            info,
            FontId::proportional(11.),
            theme::MUTED,
        );
        let c = egui::pos2(r.right() - 4., r.center().y);
        p.add(egui::Shape::convex_polygon(
            vec![
                c + egui::vec2(-3.5, -2.),
                c + egui::vec2(3.5, -2.),
                c + egui::vec2(0., 2.5),
            ],
            theme::MUTED,
            Stroke::NONE,
        ));
        response
            .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "账户菜单"));
        egui::Popup::menu(&response)
            .id(egui::Id::new("account-actions"))
            .show(|ui| {
                ui.set_min_width(142.);
                if let Some(id) = &self.identity {
                    ui.strong(&id.name);
                    ui.small(&id.email);
                }
                ui.separator();
                if ui.button("个人资料").clicked() {
                    self.route("profile");
                    ui.close();
                }
                if ui.button("错误日志").clicked() {
                    desktop_theme::diagnostics::open_logs("桌面客户端");
                    ui.close();
                }
                if ui.button("锁定工作台").clicked() {
                    self.lock_screen(ui.ctx());
                    ui.close();
                }
                ui.separator();
                if ui
                    .add_enabled(
                        self.logout.is_none() && !self.tabs.iter().any(Tab::writing),
                        egui::Button::new("退出登录"),
                    )
                    .clicked()
                {
                    self.logout = Some(self.worker.request(|s| s.logout()));
                    ui.close();
                }
            });
    }
    pub(super) fn navigation(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("rail")
            .exact_width(chrome::RAIL)
            .resizable(false)
            .show_separator_line(false)
            .frame(theme::frame(chrome::RAIL_BLUE, 0))
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 1.;
                for (n, &group) in GROUPS.iter().enumerate() {
                    let enabled = group_resources(&self.entries, group).next().is_some();
                    let (_, rect) = ui.allocate_space(egui::vec2(chrome::RAIL, 44.));
                    let resp = ui.interact(rect, MenuSource::Group(group).id(), Sense::click());
                    if self.group == group
                        || self.menu.is_open(MenuSource::Group(group))
                        || (enabled && resp.hovered())
                    {
                        ui.painter()
                            .rect_filled(rect, 0., Color32::from_rgb(35, 141, 229));
                    }
                    let color = if enabled {
                        Color32::WHITE
                    } else {
                        Color32::from_rgb(154, 192, 220)
                    };
                    theme::symbol(ui, n, rect.center() - egui::vec2(0., 6.), color);
                    ui.painter().text(
                        rect.center() + egui::vec2(0., 12.),
                        Align2::CENTER_CENTER,
                        ["首页", "组织", "业务", "资源", "运维", "网络"][n],
                        FontId::proportional(10.),
                        color,
                    );
                    resp.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, group)
                    });
                    if enabled {
                        self.menu_trigger(MenuSource::Group(group), &resp);
                    }
                }
                ui.with_layout(egui::Layout::bottom_up(Align::Center), |ui| {
                    for (key, label, n) in [
                        ("settings", "系统设置", 4),
                        ("im", "即时通信", 6),
                        ("notifications", "通知", 9),
                    ] {
                        let (r, resp) =
                            ui.allocate_exact_size(egui::vec2(chrome::RAIL, 36.), Sense::click());
                        theme::symbol(ui, n, r.center(), Color32::from_rgb(169, 209, 239));
                        if resp.on_hover_text(label).clicked() && self.identity.is_some() {
                            self.route(key);
                        }
                    }
                });
            });

        let width = self
            .information_width
            .unwrap_or_else(|| (ctx.screen_rect().width() * 0.215).clamp(200., 278.));
        if !self.information_collapsed {
            self.information(ctx, width);
        }
        self.information_divider(ctx, width);
    }
    fn information(&self, ctx: &egui::Context, width: f32) {
        let Some(user) = &self.identity else {
            return;
        };
        egui::SidePanel::left("information")
            .exact_width(width)
            .resizable(false)
            .frame(theme::frame(Color32::WHITE, 7))
            .show(ctx, |ui| {
                ui.set_min_width(ui.available_width());
                egui::ScrollArea::vertical()
                    .id_salt("inspector-content")
                    .show(ui, |ui| {
                        section(ui, "账户信息");
                        ui.horizontal(|ui| {
                            let (r, _) =
                                ui.allocate_exact_size(egui::vec2(49., 60.), Sense::hover());
                            ui.painter().rect_filled(r, 0., chrome::BAR);
                            ui.painter().rect_stroke(
                                r,
                                0.,
                                Stroke::new(1., chrome::RAIL_BLUE),
                                StrokeKind::Inside,
                            );
                            avatar(ui, r.center(), 15.);
                            ui.vertical(|ui| {
                                ui.strong(&user.name);
                                ui.add(
                                    egui::Label::new(RichText::new(&user.email).size(11.))
                                        .truncate(),
                                )
                                .on_hover_text(&user.email);
                                ui.small("已登录工作台");
                            });
                        });
                        key_value(ui, "账户标识", user.pid.as_deref().unwrap_or("—"));
                        key_value(
                            ui,
                            "所属租户",
                            user.tenant.as_ref().map_or("—", |t| &t.name),
                        );
                        key_value(
                            ui,
                            "当前部门",
                            user.current_department.as_ref().map_or("—", |t| &t.name),
                        );
                        key_value(ui, "角色", &user.role_names());
                        key_value(ui, "服务地址", &self.connection.address);
                        if !self.connection.environment.is_empty() {
                            key_value(ui, "运行环境", &self.connection.environment);
                        }
                        ui.add_space(7.);
                        section(ui, "当前记录");
                        if let Some((fields, row)) = self
                            .active
                            .and_then(|i| self.tabs.get(i))
                            .and_then(Tab::selection)
                        {
                            for ((_, label), v) in fields.iter().zip(&row.values) {
                                key_value(ui, label, v);
                            }
                        } else {
                            ui.small("尚未选择记录");
                        }
                    });
            });
    }
    fn information_divider(&mut self, ctx: &egui::Context, width: f32) {
        egui::SidePanel::left("information-divider")
            .exact_width(12.)
            .resizable(false)
            .show_separator_line(false)
            .frame(theme::frame(theme::PAPER, 0))
            .show(ctx, |ui| {
                let strip = ui.max_rect();
                ui.set_min_width(strip.width());
                let center = strip.center();
                if !self.information_collapsed {
                    let drag = ui
                        .interact(strip, egui::Id::new("information-resize"), Sense::drag())
                        .on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
                    if drag.dragged()
                        && let Some(pointer) = drag.interact_pointer_pos()
                    {
                        self.information_width =
                            Some((width + pointer.x - center.x).clamp(175., 340.));
                    }
                }
                let hit = egui::Rect::from_center_size(center, egui::vec2(strip.width(), 54.));
                let grip = ui
                    .interact(hit, egui::Id::new("information-toggle"), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                let label = if self.information_collapsed {
                    "展开信息栏"
                } else {
                    "收起信息栏"
                };
                grip.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label)
                });
                let p = ui.painter();
                p.vline(strip.left(), strip.y_range(), Stroke::new(1., theme::LINE));
                p.vline(
                    strip.right() - 1.,
                    strip.y_range(),
                    Stroke::new(1., theme::LINE),
                );
                let lit = grip.hovered() || grip.has_focus();
                let handle = hit.shrink2(egui::vec2(1., 7.));
                p.rect_filled(
                    handle,
                    4.,
                    if lit {
                        chrome::TAB_BLUE
                    } else {
                        egui::Color32::from_rgb(226, 234, 241)
                    },
                );
                let stroke = Stroke::new(1.2, if lit { chrome::RAIL_BLUE } else { theme::MUTED });
                for dy in [-5., -2.] {
                    p.hline(center.x - 2.5..=center.x + 2.5, center.y + dy, stroke);
                }
                let dir = if self.information_collapsed { 1. } else { -1. };
                p.add(egui::Shape::line(
                    vec![
                        center + egui::vec2(-2. * dir, 1.),
                        center + egui::vec2(1.5 * dir, 4.),
                        center + egui::vec2(-2. * dir, 7.),
                    ],
                    stroke,
                ));
                if grip.on_hover_text(label).clicked() {
                    self.information_collapsed = !self.information_collapsed;
                    if let Some(account) = &self.identity {
                        super::sidebar::save(
                            &self.connection.address,
                            account,
                            self.information_collapsed,
                        );
                    }
                    ctx.request_repaint();
                }
            });
    }
    pub(super) fn status(&self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("status")
            .exact_height(23.)
            .frame(theme::frame(chrome::BAR, 2))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.small(format!("服务　{}", self.connection.address));
                    ui.separator();
                    ui.small("账户已登录");
                    if !self.connection.environment.is_empty() {
                        ui.separator();
                        ui.small(&self.connection.environment);
                    }
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        ui.small(Local::now().format("%Y-%m-%d     %H:%M").to_string())
                    });
                });
            });
        ctx.request_repaint_after(std::time::Duration::from_secs(60));
    }
}
