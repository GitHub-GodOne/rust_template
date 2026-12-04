use crate::form::{labeled_input, text, two_columns};
use desktop_schema::{
    layout::FormColumn,
    native_form::{
        Form,
        Input::{Note, Optional, OptionalId, Password},
    },
};
use egui::{Color32, Ui};

pub fn create_inputs(ui: &mut Ui, spec: &Form, values: &mut [String]) {
    two_columns(
        ui,
        spec.fields.len().min(values.len()),
        |_| FormColumn::Auto,
        |ui, i| {
            let (key, label, kind) = spec.fields[i];
            ui.push_id(key, |ui| {
                labeled_input(ui, label, |ui| {
                    let edit = if matches!(kind, Note) {
                        egui::TextEdit::multiline(&mut values[i]).desired_rows(2)
                    } else {
                        egui::TextEdit::singleline(&mut values[i])
                            .password(matches!(kind, Password))
                    };
                    text(
                        ui,
                        edit.desired_width(320.),
                        !matches!(kind, Optional | OptionalId),
                    );
                })
            });
        },
    );
}

pub fn query_inputs(ui: &mut Ui, fields: &[(&str, &str)], values: &mut Vec<String>) -> bool {
    values.resize(fields.len(), String::new());
    let mut enter = false;
    two_columns(
        ui,
        fields.len(),
        |_| FormColumn::Auto,
        |ui, i| {
            let (key, label) = fields[i];
            labeled_input(ui, label, |ui| {
                let edit = ui.add(
                    egui::TextEdit::singleline(&mut values[i])
                        .id_salt(("condition", key))
                        .margin(egui::Margin::symmetric(6, 2))
                        .desired_width(224.)
                        .background_color(Color32::WHITE),
                );
                enter |= edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            });
        },
    );
    enter
}
