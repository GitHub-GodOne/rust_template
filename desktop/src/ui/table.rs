use crate::{
    features::records::{Fields, Records},
    ui::{query::RecordQuery, theme},
};
use eframe::egui::{self, Align, Color32, Layout, RichText, Sense, Ui};

#[derive(Default)]
pub struct Table {
    widths: Vec<Option<f32>>,
    directory_widths: Vec<Option<f32>>,
}
pub struct Page<'a> {
    pub resource_key: &'a str,
    pub in_directory: bool,
    pub fields: Fields<'a>,
    pub data: &'a Records,
    pub indices: &'a [usize],
    pub offset: usize,
}
#[derive(Clone, Copy)]
pub enum Action {
    Open(usize),
    Query,
    Export,
}

fn context_menu(
    response: &egui::Response,
    column: Option<(usize, &str)>,
    query: &mut RecordQuery,
    can_export: bool,
    action: &mut Option<Action>,
) {
    egui::Popup::context_menu(response)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            if let Some((col, title)) = column {
                ui.label(format!("筛选 · {title}"));
                let edit = ui.add(
                    egui::TextEdit::singleline(query.draft_column(col))
                        .id(response.id.with("filter-input"))
                        .desired_width(180.)
                        .hint_text("包含关键词"),
                );
                let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if ui.button("应用列筛选").clicked() || enter {
                    query.apply_column(col);
                    *action = Some(Action::Query);
                    ui.close();
                }
                if !query.column_filter(col).is_empty() && ui.button("清除此列筛选").clicked()
                {
                    query.draft_column(col).clear();
                    query.apply_column(col);
                    *action = Some(Action::Query);
                    ui.close();
                }
                ui.separator();
            }
            if ui
                .add_enabled(can_export, egui::Button::new("导出全部查询结果到 Excel…"))
                .clicked()
            {
                *action = Some(Action::Export);
                ui.close();
            }
        });
}
impl Table {
    pub fn configured(entry: &crate::catalog::Entry) -> Self {
        Self {
            widths: entry
                .columns(false)
                .iter()
                .map(|(key, _)| {
                    entry
                        .fields
                        .iter()
                        .find(|f| f.key == *key)
                        .and_then(|f| f.layout.column_width)
                        .map(f32::from)
                })
                .collect(),
            directory_widths: Vec::new(),
        }
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        page: Page<'_>,
        query: &mut RecordQuery,
        selected: &mut Option<usize>,
        can_export: bool,
    ) -> Option<Action> {
        let gutter = 54.;
        let saved_widths = if page.in_directory {
            &mut self.directory_widths
        } else {
            &mut self.widths
        };
        saved_widths.resize(page.fields.len(), None);
        let default = ((ui.available_width() - gutter - 4.) / page.fields.len() as f32).max(114.);
        let widths: Vec<_> = saved_widths.iter().map(|w| w.unwrap_or(default)).collect();
        let width = gutter + widths.iter().sum::<f32>();
        let mut action = None;
        let blank = ui.interact(
            ui.available_rect_before_wrap(),
            ui.id().with("table-background"),
            Sense::click(),
        );
        context_menu(&blank, None, query, can_export, &mut action);
        egui::ScrollArea::horizontal()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_min_width(width + 4.);
                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                let (head, head_response) =
                    ui.allocate_exact_size(egui::vec2(width, 34.), Sense::click());
                context_menu(&head_response, None, query, can_export, &mut action);
                ui.painter().rect_filled(head, 1., super::chrome::TAB_BLUE);
                cell(
                    ui,
                    head,
                    0.,
                    gutter,
                    RichText::new("序号").size(12.).strong(),
                    "查询结果序号",
                );
                let mut x = gutter;
                for (i, (_, label)) in page.fields.iter().enumerate() {
                    let w = widths[i];
                    let rect = egui::Rect::from_min_size(
                        head.min + egui::vec2(x, 0.),
                        egui::vec2(w, head.height()),
                    );
                    let header = ui.interact(
                        rect.shrink2(egui::vec2(3., 0.)),
                        egui::Id::new((page.resource_key, "sort", i)),
                        Sense::click(),
                    );
                    let sort = query
                        .sort
                        .filter(|(col, _)| *col == i)
                        .map_or("", |(_, asc)| if asc { " ▲" } else { " ▼" });
                    let filter = if query.column_filter(i).is_empty() {
                        ""
                    } else {
                        " · 已筛选"
                    };
                    cell(
                        ui,
                        head,
                        x,
                        w,
                        RichText::new(format!("{label}{sort}{filter}"))
                            .size(12.)
                            .strong()
                            .color(theme::NAVY),
                        label,
                    );
                    if header.clicked() {
                        query.toggle_sort(i);
                        action = Some(Action::Query);
                    }
                    context_menu(&header, Some((i, label)), query, can_export, &mut action);
                    header.on_hover_text("点击排序，右键筛选或导出");
                    x += w;
                    let handle = egui::Rect::from_center_size(
                        rect.right_center(),
                        egui::vec2(7., head.height()),
                    );
                    let drag = ui
                        .interact(
                            handle,
                            egui::Id::new((page.resource_key, "column-width", i)),
                            Sense::drag(),
                        )
                        .on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
                    if drag.dragged()
                        && let Some(pointer) = drag.interact_pointer_pos()
                    {
                        saved_widths[i] = Some((pointer.x - rect.left()).clamp(66., 1600.));
                    }
                    ui.painter().vline(
                        rect.right(),
                        head.y_range(),
                        egui::Stroke::new(
                            if drag.hovered() || drag.dragged() {
                                2.
                            } else {
                                1.
                            },
                            if drag.hovered() || drag.dragged() {
                                theme::BLUE
                            } else {
                                theme::LINE
                            },
                        ),
                    );
                }
                if page.indices.is_empty() {
                    ui.add_space(12.);
                    ui.weak(if query.active() {
                        "没有匹配的记录"
                    } else {
                        "暂无记录"
                    });
                }
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show_rows(ui, 33., page.indices.len(), |ui, range| {
                        for pos in range {
                            let index = page.indices[pos];
                            let row = &page.data.rows[index];
                            let (rect, response) =
                                ui.allocate_exact_size(egui::vec2(width, 33.), Sense::click());
                            if response.clicked() {
                                *selected = Some(index);
                            }
                            if response.double_clicked() {
                                action = Some(Action::Open(index));
                            }
                            context_menu(&response, None, query, can_export, &mut action);
                            let chosen = *selected == Some(index);
                            let fill = if chosen {
                                Color32::from_rgb(66, 147, 186)
                            } else if response.hovered() || pos % 2 == 1 {
                                Color32::from_rgb(237, 247, 252)
                            } else {
                                Color32::WHITE
                            };
                            ui.painter().rect_filled(rect, 0., fill);
                            ui.painter().hline(
                                rect.x_range(),
                                rect.bottom(),
                                egui::Stroke::new(0.5, theme::LINE),
                            );
                            cell(
                                ui,
                                rect,
                                0.,
                                gutter,
                                RichText::new((page.offset + pos + 1).to_string())
                                    .color(if chosen { Color32::WHITE } else { theme::MUTED }),
                                "查询结果序号",
                            );
                            let mut x = gutter;
                            for (n, (value, &w)) in row.values.iter().zip(&widths).enumerate() {
                                let text = if chosen {
                                    RichText::new(value).strong().color(Color32::WHITE)
                                } else if n == 0 && row.location.is_some() {
                                    RichText::new(value).color(theme::BLUE).strong()
                                } else {
                                    RichText::new(value)
                                };
                                cell(ui, rect, x, w, text, value);
                                x += w;
                            }
                        }
                    });
            });
        action
    }
}
fn cell(ui: &mut Ui, row: egui::Rect, offset: f32, width: f32, text: RichText, tooltip: &str) {
    ui.painter().vline(
        row.left() + offset,
        row.y_range(),
        egui::Stroke::new(0.75, theme::LINE),
    );
    let start = row.min + egui::vec2(offset + 6., 0.);
    let rect = egui::Rect::from_min_size(start, egui::vec2(width - 16., row.height()));
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    child
        .add(
            egui::Label::new(text)
                .selectable(false)
                .sense(Sense::hover())
                .truncate(),
        )
        .on_hover_text(tooltip);
}
