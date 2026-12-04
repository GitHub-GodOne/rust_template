use crate::style;
use desktop_schema::{
    Action, Field, Operation, Page,
    builtin::Resource,
    layout::{Form, FormColumn, InputLayout, MAX_HEIGHT, MAX_WIDTH, MIN_HEIGHT, MIN_WIDTH, Region},
};
use eframe::egui::{self, Align2, CursorIcon, FontId, Sense, Stroke, Ui};

mod native;

#[derive(Clone, Copy)]
struct Selection {
    region: Region,
    index: usize,
    overview: bool,
    action: usize,
}

pub(super) fn show(ui: &mut Ui, page: &mut Page) {
    if page.native {
        let Some(resource) = desktop_schema::builtin::RESOURCES
            .iter()
            .find(|r| r.key == page.key)
        else {
            ui.label("找不到该页面的原生字段定义。");
            return;
        };
        let mut model = Page::builtin(resource);
        for field in &mut model.fields {
            if let Some(saved) = page.fields.iter().find(|f| f.key == field.key) {
                field.layout.clone_from(&saved.layout);
            }
        }
        let before = model.fields.clone();
        editor(ui, &mut model, Some(resource));
        for (field, old) in model.fields.into_iter().zip(before) {
            if field.layout != old.layout {
                if let Some(saved) = page.fields.iter_mut().find(|f| f.key == field.key) {
                    saved.layout = field.layout;
                } else {
                    page.fields.push(field);
                }
            }
        }
    } else {
        editor(ui, page, None);
    }
}

fn editor(ui: &mut Ui, page: &mut Page, resource: Option<&'static Resource>) {
    let id = ui
        .id()
        .with(("preview-layout", &page.key, resource.is_some()));
    let mut selection = ui
        .data(|d| d.get_temp::<Selection>(id))
        .unwrap_or(Selection {
            region: Region::Inputs(Form::Query),
            index: 0,
            overview: false,
            action: 0,
        });
    style::card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            if resource.is_none()
                && ui
                    .selectable_label(selection.overview, "整体效果")
                    .clicked()
            {
                selection.overview = true;
            }
            for (region, name) in [
                (Region::Inputs(Form::Query), "查询条件"),
                (Region::Inputs(Form::Edit), "操作表单"),
                (Region::Columns, "结果表格"),
            ] {
                if ui
                    .selectable_label(!selection.overview && selection.region == region, name)
                    .clicked()
                    && (selection.overview || selection.region != region)
                {
                    selection = Selection {
                        region,
                        index: usize::MAX,
                        overview: false,
                        action: selection.action,
                    };
                }
            }
        });
        ui.separator();
        if selection.overview {
            if let Some(action) = overview(ui, page) {
                selection.overview = false;
                selection.region = Region::Inputs(Form::Edit);
                selection.action = action;
            }
            return;
        }
        if let (Some(resource), Region::Inputs(form)) = (resource, selection.region) {
            native::show(ui, page, resource, form);
            return;
        }
        let indices = if selection.region == Region::Inputs(Form::Edit) {
            let Some(action) = choose_action(ui, &page.actions, &mut selection.action) else {
                ui.weak("此页面尚未配置带输入表单的操作。");
                return;
            };
            action.input_indices(&page.fields)
        } else {
            selection.region.indices(&page.fields)
        };
        if indices.is_empty() {
            ui.weak(match selection.region {
                Region::Inputs(Form::Query) => "此交易没有查询条件。",
                Region::Inputs(Form::Edit) => "此操作没有输入字段。",
                Region::Columns => "尚未配置结果列。",
            });
            return;
        }
        if !indices.contains(&selection.index) {
            selection.index = indices[0];
        }
        let mut measured = egui::Vec2::ZERO;
        let size = ui
            .scope(|ui| {
                desktop_theme::client_style(ui.style_mut());
                match selection.region {
                    Region::Columns => columns(
                        ui,
                        &page.fields,
                        &indices,
                        &mut selection.index,
                        &mut measured,
                    ),
                    Region::Inputs(form) => inputs(
                        ui,
                        &page.fields,
                        &indices,
                        form,
                        &mut selection.index,
                        &mut measured,
                    ),
                }
            })
            .inner;
        if let Some(size) = size {
            match selection.region {
                Region::Columns => {
                    page.fields[selection.index].layout.column_width = Some(size.x as u16)
                }
                Region::Inputs(form) => {
                    let layout = form.layout_mut(&mut page.fields[selection.index]);
                    layout.width = Some(size.x as u16);
                    layout.height = Some(size.y as u16);
                }
            }
        }
        ui.add_space(10.);
        ui.separator();
        inspector(ui, &mut page.fields, &indices, selection, measured);
    });
    ui.data_mut(|d| d.insert_temp(id, selection));
}

fn dimension(
    ui: &mut Ui,
    name: &str,
    setting: &mut Option<u16>,
    default: u16,
    range: std::ops::RangeInclusive<u16>,
) {
    let mut value = setting
        .unwrap_or(default)
        .clamp(*range.start(), *range.end());
    ui.label(name);
    if ui
        .add(egui::DragValue::new(&mut value).range(range).suffix(" px"))
        .changed()
    {
        *setting = Some(value);
    }
}

fn inspector(
    ui: &mut Ui,
    fields: &mut [Field],
    indices: &[usize],
    selection: Selection,
    measured: egui::Vec2,
) {
    let Selection { region, index, .. } = selection;
    let pos = indices.iter().position(|&i| i == index).unwrap_or(0);
    let mut step = 0;
    ui.horizontal_wrapped(|ui| {
        ui.strong(&fields[index].label);
        ui.weak(&fields[index].key);
        ui.separator();
        let (prev, next) = if region == Region::Columns {
            ("向左移", "向右移")
        } else {
            ("上移", "下移")
        };
        if ui.add_enabled(pos > 0, egui::Button::new(prev)).clicked() {
            step = -1;
        }
        if ui
            .add_enabled(pos + 1 < indices.len(), egui::Button::new(next))
            .clicked()
        {
            step = 1;
        }
    });
    if step != 0 {
        region.move_visible(fields, indices, index, step);
    }
    let field = &mut fields[index];
    ui.horizontal_wrapped(|ui| match region {
        Region::Columns => {
            dimension(
                ui,
                "列宽",
                &mut field.layout.column_width,
                measured.x.round() as u16,
                MIN_WIDTH..=MAX_WIDTH,
            );
            if ui.small_button("自动宽度").clicked() {
                field.layout.column_width = None;
            }
        }
        Region::Inputs(form) => {
            let layout = form.layout_mut(field);
            let mut column = layout.column();
            for (value, title) in [
                (FormColumn::Auto, "自动排列"),
                (FormColumn::Left, "左栏"),
                (FormColumn::Right, "右栏"),
            ] {
                if ui.selectable_value(&mut column, value, title).changed() {
                    layout.set_column(column);
                }
            }
            ui.separator();
            dimension(
                ui,
                "宽",
                &mut layout.width,
                measured.x.round() as u16,
                MIN_WIDTH..=MAX_WIDTH,
            );
            dimension(
                ui,
                "高",
                &mut layout.height,
                measured.y.round() as u16,
                MIN_HEIGHT..=MAX_HEIGHT,
            );
            if ui.small_button("默认尺寸").clicked() {
                *layout = InputLayout {
                    width: None,
                    height: None,
                    ..*layout
                };
            }
        }
    });
}

fn resize(ui: &mut Ui, rect: egui::Rect, id: egui::Id, column: bool) -> Option<egui::Vec2> {
    let corner = rect.right_bottom();
    let handle = if column {
        egui::Rect::from_center_size(rect.right_center(), egui::vec2(9., rect.height()))
    } else {
        egui::Rect::from_min_max(corner - egui::vec2(14., 14.), corner)
    };
    let drag = ui
        .interact(handle, id, Sense::drag())
        .on_hover_cursor(if column {
            CursorIcon::ResizeHorizontal
        } else {
            CursorIcon::ResizeNwSe
        });
    if column {
        ui.painter().vline(
            rect.right() - 1.,
            rect.top() + 7. ..=rect.bottom() - 7.,
            Stroke::new(2., style::MUTED),
        );
    } else {
        for inset in [5., 9.] {
            ui.painter().line_segment(
                [
                    corner - egui::vec2(inset, 2.),
                    corner - egui::vec2(2., inset),
                ],
                Stroke::new(1., style::ACCENT),
            );
        }
    }
    if drag.drag_started() {
        ui.data_mut(|d| d.insert_temp(id, rect.size()));
    }
    if !drag.dragged() {
        return None;
    }
    let initial = ui.data(|d| d.get_temp::<egui::Vec2>(id))?;
    let delta = ui.input(|i| Some(i.pointer.interact_pos()? - i.pointer.press_origin()?))?;
    Some((initial + delta).round().clamp(
        egui::vec2(MIN_WIDTH.into(), MIN_HEIGHT.into()),
        egui::vec2(MAX_WIDTH.into(), MAX_HEIGHT.into()),
    ))
}

fn columns(
    ui: &mut Ui,
    fields: &[Field],
    indices: &[usize],
    selected: &mut usize,
    measured: &mut egui::Vec2,
) -> Option<egui::Vec2> {
    let mut size = None;

    let default = ((ui.available_width() - 54.) / indices.len() as f32).max(114.);
    egui::ScrollArea::horizontal()
        .id_salt("preview-table")
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.;
                for &index in indices {
                    let field = &fields[index];
                    let width = field.layout.column_width.map_or(default, f32::from);
                    let (rect, r) = ui.allocate_exact_size(egui::vec2(width, 38.), Sense::click());
                    header(ui, rect, &field.label, *selected == index);
                    if r.clicked() {
                        *selected = index;
                    }
                    if *selected == index {
                        *measured = rect.size();
                    }
                    if let Some(new) = resize(
                        ui,
                        rect,
                        egui::Id::new(("preview-handle", Region::Columns, index)),
                        true,
                    ) {
                        *selected = index;
                        size = Some(new);
                    }
                }
            });
        });
    size
}

fn inputs(
    ui: &mut Ui,
    fields: &[Field],
    indices: &[usize],
    form: Form,
    selected: &mut usize,
    measured: &mut egui::Vec2,
) -> Option<egui::Vec2> {
    let visible: Vec<_> = indices.iter().map(|&i| &fields[i]).collect();
    let mut order = indices.iter();
    let mut size = None;
    desktop_theme::form::arrange(ui, &visible, form, |ui, f| {
        let index = *order.next().expect("one preview control per field");
        let r = desktop_theme::form::input(ui, f, &mut String::new(), form);
        let select = ui.interact(r.rect, r.id.with("preview-select"), Sense::click());
        if select.clicked() {
            *selected = index;
        }
        if *selected == index {
            *measured = r.rect.size();
            ui.painter().rect_stroke(
                r.rect,
                3.,
                Stroke::new(1.4, style::ACCENT),
                egui::StrokeKind::Inside,
            );
        }
        if let Some(new) = resize(
            ui,
            r.rect,
            egui::Id::new(("preview-handle", Region::Inputs(form), index)),
            false,
        ) {
            *selected = index;
            size = Some(new);
        }
    });
    size
}

fn has_form(a: &Action) -> bool {
    matches!(a.operation, Operation::Create | Operation::Update) || !a.fields.is_empty()
}

fn choose_action<'a>(
    ui: &mut Ui,
    actions: &'a [Action],
    selected: &mut usize,
) -> Option<&'a Action> {
    let mut available = actions
        .iter()
        .enumerate()
        .filter(|(_, a)| has_form(a))
        .peekable();
    let (first, _) = *available.peek()?;
    if !actions.get(*selected).is_some_and(has_form) {
        *selected = first;
    }
    ui.horizontal_wrapped(|ui| {
        for (index, a) in available {
            ui.push_id(index, |ui| ui.selectable_value(selected, index, &a.title))
                .inner
                .on_hover_text(format!("{} /api/{}", a.method.name(), a.path));
        }
    });
    let action = &actions[*selected];
    ui.weak(format!("{} /api/{}", action.method.name(), action.path));
    Some(action)
}

fn overview(ui: &mut Ui, page: &Page) -> Option<usize> {
    let fields = Region::Inputs(Form::Query).fields(&page.fields);
    let mut open = None;
    ui.scope(|ui| {
        desktop_theme::client_style(ui.style_mut());
        desktop_theme::heading(ui, "查询条件");
        desktop_theme::form::arrange(ui, &fields, Form::Query, |ui, f| {
            desktop_theme::form::input(ui, f, &mut String::new(), Form::Query);
        });
        ui.horizontal_wrapped(|ui| {
            ui.disable();
            for title in ["查询", "重置", "刷新"] {
                let _ = desktop_theme::primary(ui, title);
            }
        });
        ui.horizontal_wrapped(|ui| {
            for (index, a) in page.actions.iter().enumerate() {
                if ui
                    .push_id(index, |ui| {
                        ui.add_enabled(has_form(a), egui::Button::new(&a.title))
                    })
                    .inner
                    .clicked()
                {
                    open = Some(index);
                }
            }
        });
    });
    style::section(ui, "结果表格");
    let indices = Region::Columns.indices(&page.fields);
    if indices.is_empty() {
        ui.weak("尚未配置结果列");
        return open;
    }
    let auto = ((ui.available_width() - 54.) / indices.len() as f32).max(114.);
    egui::ScrollArea::horizontal().show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.;
            for i in indices {
                let f = &page.fields[i];
                let (r, _) = ui.allocate_exact_size(
                    egui::vec2(f.layout.column_width.map_or(auto, f32::from), 34.),
                    Sense::hover(),
                );
                header(ui, r, &f.label, false);
            }
        })
    });
    open
}
fn header(ui: &Ui, rect: egui::Rect, label: &str, selected: bool) {
    let p = ui.painter_at(rect);
    p.rect_filled(
        rect,
        0.,
        if selected {
            style::SELECTED
        } else {
            style::CANVAS
        },
    );
    p.text(
        rect.left_center() + egui::vec2(9., 0.),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(14.),
        style::INK,
    );
}
