use anyhow::{Result, ensure};
use egui::{Color32, Response, TextEdit, Ui};

pub const REQUIRED_BACKGROUND: Color32 = Color32::from_rgb(255, 251, 212);

pub fn text(ui: &mut Ui, edit: TextEdit<'_>, required: bool) -> Response {
    if required && ui.is_enabled() {
        ui.add(edit.background_color(REQUIRED_BACKGROUND))
    } else {
        ui.add(edit)
    }
}

/// Accept label/absence pairs in display order. Values (including passwords) stay with the caller.
pub fn check<'a>(fields: impl IntoIterator<Item = (&'a str, bool)>) -> Result<()> {
    let missing: Vec<_> = fields
        .into_iter()
        .filter_map(|(label, absent)| absent.then_some(label))
        .collect();
    ensure!(missing.is_empty(), "请填写必填项：{}", missing.join("、"));
    Ok(())
}

pub fn accepts(result: Result<()>) -> bool {
    if let Err(error) = result {
        super::diagnostics::hint(error.to_string());
        return false;
    }
    true
}

use desktop_schema::{
    Field, FieldType,
    layout::{Form, FormColumn},
};

pub fn input(ui: &mut Ui, f: &Field, value: &mut String, form: Form) -> egui::Response {
    let layout = form.layout(f);
    let required = match form {
        Form::Query => f.query_required,
        Form::Edit => f.required,
    };
    let height = layout.height.map_or(0., f32::from);
    let outer_width = layout
        .width
        .map_or(218., f32::from)
        .min(ui.available_width())
        .max(1.);
    let text_width = (outer_width - 8.).max(1.);
    match f.kind {
        FieldType::Multiline => text(
            ui,
            egui::TextEdit::multiline(value)
                .desired_rows(if layout.height.is_some() { 1 } else { 2 })
                .desired_width(text_width)
                .min_size(egui::vec2(0., height)),
            required,
        ),
        FieldType::Boolean => {
            ui.scope(|ui| {
                if let Some(height) = layout.height {
                    ui.spacing_mut().interact_size.y = f32::from(height);
                }
                if required {
                    let widgets = &mut ui.visuals_mut().widgets;
                    for style in [
                        &mut widgets.inactive,
                        &mut widgets.hovered,
                        &mut widgets.active,
                        &mut widgets.open,
                    ] {
                        style.weak_bg_fill = REQUIRED_BACKGROUND;
                    }
                }
                egui::ComboBox::from_id_salt(("bool", &f.key))
                    .width(outer_width)
                    .selected_text(match value.as_str() {
                        "true" => "是",
                        "false" => "否",
                        _ => "请选择",
                    })
                    .show_ui(ui, |ui| {
                        for (v, l) in [("", "请选择"), ("true", "是"), ("false", "否")] {
                            ui.selectable_value(value, v.to_owned(), l);
                        }
                    })
                    .response
            })
            .inner
        }
        _ => text(
            ui,
            egui::TextEdit::singleline(value)
                .password(f.kind == FieldType::Password)
                .desired_width(text_width)
                .min_size(egui::vec2(0., height)),
            required,
        ),
    }
}

/// Draw visible fields in order. An explicit left placement starts a new row;
/// an explicit right placement can leave the first cell empty.
pub(crate) fn two_columns(
    ui: &mut Ui,
    count: usize,
    column: impl Fn(usize) -> FormColumn,
    mut draw: impl FnMut(&mut Ui, usize),
) {
    let mut next = 0;
    while next < count {
        ui.columns_const(|[left, right]| {
            if column(next) != FormColumn::Right {
                draw(left, next);
                next += 1;
            }
            if next < count && column(next) != FormColumn::Left {
                draw(right, next);
                next += 1;
            }
        });
    }
}

pub(crate) fn labeled_input(ui: &mut Ui, label: &str, draw: impl FnOnce(&mut Ui)) {
    let width = ui.available_width();
    ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
        let title = |ui: &mut Ui| {
            ui.add(egui::Label::new(label).truncate())
                .on_hover_text(label);
        };
        if width >= 300. {
            ui.horizontal(|ui| {
                let label_width = (width * 0.30).clamp(80., 128.);
                ui.allocate_ui_with_layout(
                    egui::vec2(label_width, ui.spacing().interact_size.y),
                    egui::Layout::right_to_left(egui::Align::Center),
                    title,
                );
                draw(ui);
            });
        } else {
            title(ui);
            draw(ui);
        }
    });
}

pub fn arrange(ui: &mut Ui, fields: &[&Field], form: Form, mut draw: impl FnMut(&mut Ui, &Field)) {
    two_columns(
        ui,
        fields.len(),
        |i| form.layout(fields[i]).column(),
        |ui, i| {
            let f = fields[i];
            let required = match form {
                Form::Query => f.query_required,
                Form::Edit => f.required,
            };
            let label = if required {
                format!("{} *", f.label)
            } else {
                f.label.clone()
            };
            ui.push_id(&f.key, |ui| labeled_input(ui, &label, |ui| draw(ui, f)));
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn published_input_sizes_and_positions_survive_window_resize() {
        let ctx = egui::Context::default();
        let mut a = Field {
            key: "first".into(),
            label: "First".into(),
            ..Default::default()
        };
        a.layout.edit.width = Some(172);
        a.layout.edit.height = Some(52);
        let mut b = a.clone();
        b.key = "second".into();
        b.layout.edit.right = true;
        let render = |width: f32| {
            let mut rects = vec![];
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, 450.),
                    )),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        rects.clear();
                        arrange(ui, &[&a, &b], Form::Edit, |ui, f| {
                            rects.push(input(ui, f, &mut String::new(), Form::Edit).rect);
                        });
                    });
                },
            );
            rects
        };
        let wide = render(900.);
        assert_eq!(wide[0].top(), wide[1].top());
        assert!(wide[1].left() > wide[0].right());
        assert_eq!(wide[0].size(), egui::vec2(172., 52.));
        let narrow = render(360.);
        assert_eq!(narrow[1].top(), narrow[0].top());
        assert!(narrow[1].left() > narrow[0].right() && narrow[1].right() <= 360.);
        assert!(narrow[0].width() < wide[0].width());
        assert_eq!(narrow[0].height(), wide[0].height());
    }

    #[test]
    fn automatic_fields_fill_pairs_in_display_order_for_both_forms() {
        let fields: Vec<_> = (0..5)
            .map(|n| Field {
                key: format!("field{n}"),
                label: format!("Field {n}"),
                ..Default::default()
            })
            .collect();
        let ctx = egui::Context::default();
        for form in [Form::Query, Form::Edit] {
            for width in [380., 980.] {
                let _ = ctx.run(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(width, 500.),
                        )),
                        ..Default::default()
                    },
                    |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            let mut rects = Vec::new();
                            arrange(ui, &fields.iter().collect::<Vec<_>>(), form, |ui, f| {
                                assert_eq!(f.key, fields[rects.len()].key);
                                rects.push(input(ui, f, &mut String::new(), form).rect);
                            });
                            assert_eq!(rects.len(), 5);
                            for pair in rects.chunks_exact(2) {
                                assert_eq!(pair[0].top(), pair[1].top());
                                assert!(
                                    pair[0].right() < pair[1].left() && pair[1].right() <= width
                                );
                            }
                            for i in 2..5 {
                                assert_eq!(rects[i].left(), rects[i - 2].left());
                                assert!(rects[i].top() > rects[i - 2].bottom());
                            }
                        });
                    },
                );
            }
        }
    }
}
