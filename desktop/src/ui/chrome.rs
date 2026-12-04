use crate::{catalog::Entry, ui::theme};
use eframe::egui::{self, Align2, Color32, FontId, RichText, Sense, Stroke, Ui};

pub const RAIL: f32 = 40.;
pub const BAR: Color32 = Color32::from_rgb(244, 250, 254);
pub const RAIL_BLUE: Color32 = Color32::from_rgb(4, 95, 165);
pub const TAB_BLUE: Color32 = Color32::from_rgb(214, 235, 247);
use desktop_theme::PINK;

pub fn avatar(ui: &Ui, center: egui::Pos2, r: f32) {
    let palette = [
        Color32::from_rgb(76, 41, 141),
        Color32::from_rgb(159, 42, 151),
        Color32::from_rgb(14, 119, 191),
        Color32::from_rgb(16, 83, 136),
    ];
    for (i, color) in palette.into_iter().enumerate() {
        let mut points = vec![center];
        for step in 0..=8 {
            let a =
                (i as f32 + step as f32 / 8.) * std::f32::consts::FRAC_PI_2 - std::f32::consts::PI;
            points.push(center + egui::vec2(a.cos() * r, a.sin() * r));
        }
        ui.painter()
            .add(egui::Shape::convex_polygon(points, color, Stroke::NONE));
    }
    ui.painter().rect_filled(
        egui::Rect::from_center_size(center, egui::vec2(r * 0.88, r * 0.88)),
        1.,
        Color32::WHITE,
    );
}

pub fn tool(ui: &mut Ui, label: &str, index: usize, enabled: bool) -> bool {
    let (_, rect) = ui.allocate_space(egui::vec2(48., 40.));
    let resp = ui.interact(
        rect,
        egui::Id::new(("toolbar-action", label)),
        Sense::click(),
    );
    let color = if enabled {
        theme::BLUE
    } else {
        Color32::from_rgb(141, 166, 185)
    };
    if enabled && resp.hovered() {
        ui.painter().rect_filled(rect, 3., theme::PALE);
    }
    theme::symbol(ui, index, rect.center() - egui::vec2(0., 7.), color);
    ui.painter().text(
        rect.center() + egui::vec2(0., 11.),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(11.),
        color,
    );
    resp.on_hover_text(label).clicked() && enabled
}

pub fn tab(ui: &mut Ui, key: &str, title: &str, active: bool, closable: bool) -> (bool, bool) {
    let font = FontId::proportional(13.);
    let text = ui
        .painter()
        .layout_no_wrap(title.into(), font.clone(), theme::NAVY);
    let width = (text.size().x + if closable { 52. } else { 30. }).max(84.);
    let (_, rect) = ui.allocate_space(egui::vec2(width, 34.));
    let close_rect = egui::Rect::from_center_size(
        egui::pos2(rect.right() - 15., rect.center().y),
        egui::vec2(22., 24.),
    );
    let mut hit = rect;
    if closable {
        hit.max.x = close_rect.left();
    }
    let response = ui.interact(hit, ui.make_persistent_id(("tab", key)), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, title));
    if active || response.hovered() {
        ui.painter()
            .rect_filled(rect, 2., if active { BAR } else { theme::PALE });
    }
    ui.painter().text(
        rect.left_center() + egui::vec2(13., 0.),
        Align2::LEFT_CENTER,
        title,
        font,
        if active { theme::NAVY } else { theme::MUTED },
    );
    let closed = closable && {
        let close = ui.interact(close_rect, response.id.with("close"), Sense::click());
        if close.hovered() {
            ui.painter().rect_filled(close_rect, 3., TAB_BLUE);
        }
        ui.painter().text(
            close_rect.center(),
            Align2::CENTER_CENTER,
            "×",
            FontId::proportional(15.),
            theme::MUTED,
        );
        close.on_hover_text("关闭标签").clicked()
    };
    ui.painter().vline(
        rect.right(),
        rect.top() + 5. ..=rect.bottom() - 5.,
        Stroke::new(1., theme::LINE),
    );
    if active {
        ui.painter().hline(
            rect.x_range(),
            rect.bottom() - 1.,
            Stroke::new(2., theme::BLUE),
        );
        ui.painter().hline(
            rect.left()..=rect.left() + rect.width() * 0.35,
            rect.bottom() - 1.,
            Stroke::new(2., PINK),
        );
    }
    (response.clicked(), closed)
}

#[derive(Default)]
pub struct MenuSearch {
    text: String,
    show_results: bool,
    index: usize,
}
impl MenuSearch {
    pub fn show(&mut self, ui: &mut Ui, entries: &[Entry]) -> Option<Entry> {
        let frame = egui::Frame::new()
            .fill(Color32::WHITE)
            .stroke(Stroke::new(1., Color32::from_rgb(154, 191, 218)))
            .corner_radius(15)
            .inner_margin(egui::Margin::symmetric(8, 2));
        let response = frame.show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.;
                let (r, _) = ui.allocate_exact_size(egui::vec2(12., 16.), Sense::hover());
                let c = r.center() - egui::vec2(1., 1.);
                ui.painter()
                    .circle_stroke(c, 3.6, Stroke::new(1.3, theme::BLUE));
                ui.painter().line_segment(
                    [c + egui::vec2(2.8, 2.8), c + egui::vec2(6., 6.)],
                    Stroke::new(1.3, theme::BLUE),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut self.text)
                        .id(egui::Id::new("menu-search"))
                        .frame(false)
                        .desired_width(178.)
                        .hint_text("请输入交易码或菜单名称")
                        .margin(egui::Margin::symmetric(1, 1)),
                )
            })
            .inner
        });
        let edit = response.inner;
        if ui.ctx().input_mut(|i| {
            i.consume_shortcut(&egui::KeyboardShortcut::new(
                egui::Modifiers::COMMAND,
                egui::Key::K,
            ))
        }) {
            edit.request_focus();
            self.show_results = true;
        }
        if edit.changed() || edit.gained_focus() || edit.clicked() {
            self.show_results = true;
            self.index = 0;
        }
        if !self.show_results {
            return None;
        }
        let query = self.text.trim().to_lowercase();
        let matches = entries
            .iter()
            .filter(|r| r.menu_label().to_lowercase().contains(&query))
            .collect::<Vec<_>>();
        let mut choice = None;
        let key = |key| ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key));
        if key(egui::Key::Escape) {
            self.show_results = false;
            edit.surrender_focus();
            return None;
        }
        let down = key(egui::Key::ArrowDown);
        let up = key(egui::Key::ArrowUp);
        if down {
            self.index = (self.index + 1).min(matches.len().saturating_sub(1));
        }
        if up {
            self.index = self.index.saturating_sub(1);
        }
        if key(egui::Key::Enter) {
            choice = matches.get(self.index).copied();
        }
        let widest = matches
            .iter()
            .map(|r| {
                ui.painter()
                    .layout_no_wrap(
                        r.menu_label(),
                        egui::TextStyle::Button.resolve(ui.style()),
                        theme::INK,
                    )
                    .size()
                    .x
            })
            .fold(0_f32, f32::max);
        let popup_width = (widest + 14. + ui.spacing().scroll.allocated_width())
            .max(response.response.rect.width() - 12.)
            .min((ui.ctx().screen_rect().width() - 20.).max(100.));
        let popup = egui::Area::new(egui::Id::new("menu-search-results"))
            .default_width(popup_width)
            .order(egui::Order::Foreground)
            .fixed_pos(response.response.rect.left_bottom() + egui::vec2(0., 4.))
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(popup_width);
                    egui::ScrollArea::vertical()
                        .max_height(246.)
                        .show(ui, |ui| {
                            if matches.is_empty() {
                                ui.label("没有匹配的菜单");
                            }
                            for (i, &r) in matches.iter().enumerate() {
                                let row = ui.add_sized(
                                    [ui.available_width(), 25.],
                                    egui::Button::selectable(self.index == i, r.menu_label())
                                        .truncate(),
                                );
                                if i == self.index && (up || down) {
                                    row.scroll_to_me(None);
                                }
                                if row.clicked() {
                                    choice = Some(r);
                                }
                            }
                        });
                });
            });
        if choice.is_some() {
            self.text.clear();
            self.show_results = false;
            edit.surrender_focus();
        } else if response.response.clicked_elsewhere() && popup.response.clicked_elsewhere() {
            self.show_results = false;
        }
        choice.cloned()
    }
}

pub fn key_value(ui: &mut Ui, label: &str, value: &str) {
    let w = ui.available_width();
    let group = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.;
        ui.add_sized(
            [w * 0.38, 20.],
            egui::Label::new(RichText::new(label).size(12.).color(theme::MUTED))
                .halign(egui::Align::Min)
                .truncate(),
        );
        ui.add_sized(
            [w * 0.58, 20.],
            egui::Label::new(RichText::new(value).size(12.))
                .halign(egui::Align::Min)
                .truncate(),
        )
        .on_hover_text(value);
    });
    ui.painter().hline(
        group.response.rect.x_range(),
        group.response.rect.bottom(),
        Stroke::new(0.5, theme::LINE),
    );
}

pub fn section(ui: &mut Ui, title: &str) {
    let response = ui.label(RichText::new(title).size(13.).color(theme::NAVY).strong());
    ui.painter().hline(
        ui.max_rect().x_range(),
        response.rect.bottom() + 3.,
        Stroke::new(1., theme::LINE),
    );
    ui.painter().hline(
        response.rect.x_range(),
        response.rect.bottom() + 3.,
        Stroke::new(1.7, theme::BLUE),
    );
    ui.painter().hline(
        response.rect.left()..=response.rect.left() + 12.,
        response.rect.bottom() + 3.,
        Stroke::new(1.7, PINK),
    );
    ui.add_space(5.);
}
