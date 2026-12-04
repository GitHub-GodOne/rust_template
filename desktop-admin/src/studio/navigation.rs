use super::{Mode, Studio};
use crate::style;
use desktop_schema::Page;
use eframe::egui::{self, Align2, Key, Modifiers, Sense, Ui};

impl Mode {
    fn title(self) -> &'static str {
        match self {
            Self::Home => "首页",
            Self::Pages => "页面设计",
            Self::Permissions => "角色权限",
        }
    }
}
impl Studio {
    pub(super) fn open_tab(&mut self, mode: Mode) {
        if mode != Mode::Home && !self.tabs.contains(&mode) {
            self.tabs.push(mode);
        }
        self.mode = mode;
    }

    fn close_tab(&mut self, index: usize) {
        if self.tabs.remove(index) == self.mode {
            self.mode = self
                .tabs
                .get(index.saturating_sub(1))
                .copied()
                .unwrap_or(Mode::Home);
        }
    }

    pub(super) fn tabs(&mut self, ui: &mut Ui) {
        let mut close = None;
        style::segments(ui, |ui| {
            if style::segment(ui, "首页", self.mode == Mode::Home).clicked() {
                self.mode = Mode::Home;
            }
            for (index, &mode) in self.tabs.iter().enumerate() {
                let active = self.mode == mode;
                let (rect, response) =
                    ui.allocate_exact_size(egui::vec2(104., 30.), Sense::click());
                let painter = ui.painter_at(rect);
                if active || response.hovered() || response.has_focus() {
                    painter.rect_filled(
                        rect,
                        7.,
                        if active {
                            egui::Color32::WHITE
                        } else {
                            style::CANVAS
                        },
                    );
                }
                painter.text(
                    rect.left_center() + egui::vec2(12., 0.),
                    Align2::LEFT_CENTER,
                    mode.title(),
                    if active {
                        style::heading(13.)
                    } else {
                        style::body(13.)
                    },
                    if active { style::INK } else { style::MUTED },
                );
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::Button, true, mode.title())
                });
                let close_rect = egui::Rect::from_center_size(
                    rect.right_center() - egui::vec2(14., 0.),
                    egui::vec2(22., 24.),
                );
                let x = ui
                    .interact(close_rect, response.id.with("close"), Sense::click())
                    .on_hover_text(format!("关闭{}", mode.title()));
                if x.hovered() || x.has_focus() {
                    painter.rect_filled(close_rect, 5., style::SELECTED);
                }
                painter.text(
                    close_rect.center(),
                    Align2::CENTER_CENTER,
                    "×",
                    style::body(14.),
                    style::MUTED,
                );
                x.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::WidgetType::Button,
                        true,
                        format!("关闭{}", mode.title()),
                    )
                });
                if x.clicked() {
                    close = Some(index);
                } else if response.clicked() {
                    self.mode = mode;
                }
            }
        });
        if let Some(index) = close {
            self.close_tab(index);
        }
    }

    pub(super) fn home(&mut self, ui: &mut Ui) {
        let width = ui.available_width().min(856.);
        ui.add_space((ui.available_height() * 0.14).clamp(26., 85.));
        ui.vertical_centered(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(width, 0.),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.label(
                        egui::RichText::new("工作台")
                            .font(style::heading(33.))
                            .color(style::INK),
                    );
                    ui.add_space(14.);
                    let width = if ui.available_width() < 520. {
                        ui.available_width()
                    } else {
                        (ui.available_width() - 20.) / 2.
                    };
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 20.;
                        for mode in [Mode::Pages, Mode::Permissions] {
                            let detail = match &self.snapshot {
                                Some(s) if mode == Mode::Permissions => {
                                    format!("{} 个角色", s.roles.len())
                                }
                                Some(_) => format!("{} 个页面", self.doc.pages.len()),
                                None => String::new(),
                            };
                            if entry_card(ui, mode, width, &detail) {
                                self.open_tab(mode);
                            }
                        }
                    });
                },
            );
        });
    }
}

fn entry_card(ui: &mut Ui, mode: Mode, width: f32, detail: &str) -> bool {
    let (r, response) = ui.allocate_exact_size(egui::vec2(width, 216.), Sense::click());
    let p = ui.painter_at(r);
    let hover = response.hovered() || response.has_focus();
    p.rect(
        r,
        16.,
        egui::Color32::WHITE,
        egui::Stroke::new(1., if hover { style::ACCENT } else { style::BORDER }),
        egui::StrokeKind::Inside,
    );
    let art = egui::Rect::from_min_max(
        r.min + egui::vec2(8., 8.),
        egui::pos2(r.right() - 8., r.top() + 136.),
    );
    super::artwork::module(&p, art, mode == Mode::Pages);
    p.text(
        r.left_bottom() + egui::vec2(20., -46.),
        Align2::LEFT_CENTER,
        mode.title(),
        style::heading(20.),
        style::INK,
    );
    p.text(
        r.left_bottom() + egui::vec2(20., -19.),
        Align2::LEFT_CENTER,
        detail,
        style::body(13.),
        style::MUTED,
    );
    let arrow = egui::Rect::from_center_size(
        r.right_bottom() - egui::vec2(36., 37.),
        egui::vec2(34., 34.),
    );
    let open = ui
        .interact(
            arrow,
            egui::Id::new(("studio-open", mode.title())),
            Sense::click(),
        )
        .on_hover_text(format!("打开{}", mode.title()));
    p.circle_filled(
        arrow.center(),
        17.,
        if open.hovered() || open.has_focus() {
            style::SELECTED
        } else {
            style::CANVAS
        },
    );
    let c = arrow.center();
    let pen = egui::Stroke::new(1.6, style::ACCENT);
    p.hline(c.x - 6. ..=c.x + 6., c.y, pen);
    p.add(egui::Shape::line(
        vec![
            c + egui::vec2(1., -5.),
            c + egui::vec2(6., 0.),
            c + egui::vec2(1., 5.),
        ],
        pen,
    ));
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, mode.title()));
    open.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::WidgetType::Button,
            true,
            format!("打开{}", mode.title()),
        )
    });
    if response.clicked() {
        response.request_focus();
    }
    open.clicked()
        || crate::reference::field_double_click(&response)
        || (response.has_focus() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)))
}

pub(super) enum Selection {
    Open(usize),
    Cancel,
}
pub(super) struct Directory {
    query: String,
    selected: usize,
    focus: bool,
}
impl Directory {
    pub(super) fn new(selected: usize) -> Self {
        Self {
            query: String::new(),
            selected,
            focus: true,
        }
    }

    pub(super) fn show(&mut self, ctx: &egui::Context, pages: &[Page]) -> Option<Selection> {
        let mut result = None;
        let id = egui::Id::new("page-directory");
        let modal = egui::Modal::new(id)
            .area(egui::Modal::default_area(id).fade_in(false))
            .frame(style::modal_frame(ctx))
            .show(ctx, |ui| {
                ui.set_width(440_f32.min(ctx.screen_rect().width() - 48.));
                ui.horizontal(|ui| {
                    style::section(ui, "页面目录");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("关闭").clicked() {
                            result = Some(Selection::Cancel);
                        }
                    });
                });
                let input_id = id.with("query");
                let keys = !self.focus
                    && ui.memory(|m| m.top_modal_layer() == Some(ui.layer_id()))
                    && !crate::reference::ime_active(ui, input_id);
                let key = |k| keys && ui.input_mut(|i| i.consume_key(Modifiers::NONE, k));
                let (up, down, enter) = (key(Key::ArrowUp), key(Key::ArrowDown), key(Key::Enter));
                let search = ui.add(
                    style::edit(&mut self.query)
                        .id(input_id)
                        .desired_width(f32::INFINITY)
                        .hint_text("搜索交易码、页面名称、编码或分组"),
                );
                if self.focus {
                    search.request_focus();
                    self.focus = false;
                }
                let q = self.query.trim().to_lowercase();
                let hits: Vec<_> = pages
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| {
                        p.menu_label().to_lowercase().contains(&q)
                            || p.key.to_lowercase().contains(&q)
                            || p.group.to_lowercase().contains(&q)
                    })
                    .collect();
                if hits.is_empty() {
                    ui.weak("没有匹配的页面");
                    return;
                }
                let mut pos = hits
                    .iter()
                    .position(|(index, _)| *index == self.selected)
                    .unwrap_or(0);
                if search.changed() {
                    pos = 0;
                }
                if up {
                    pos = pos.saturating_sub(1);
                }
                if down {
                    pos = (pos + 1).min(hits.len() - 1);
                }
                self.selected = hits[pos].0;
                if enter {
                    result = Some(Selection::Open(self.selected));
                }
                ui.separator();
                egui::ScrollArea::vertical()
                    .max_height(340.)
                    .show(ui, |ui| {
                        for (i, page) in hits {
                            let active = i == self.selected;
                            let row = style::directory_row(
                                ui,
                                &page.code(),
                                &page.title,
                                active,
                                page.enabled,
                            );
                            if active && (up || down || search.changed() || !keys) {
                                row.scroll_to_me(Some(egui::Align::Center));
                            }
                            if row.clicked() {
                                result = Some(Selection::Open(i));
                            }
                        }
                    });
            });
        if modal.should_close() {
            return Some(Selection::Cancel);
        }
        result
    }
}
