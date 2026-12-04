use desktop_schema::{
    Page,
    builtin::{Resource, Shape},
    layout::Form,
    native_form,
};
use eframe::egui::Ui;

pub(super) fn show(ui: &mut Ui, page: &Page, resource: &Resource, form: Form) {
    ui.weak("原生页面 · 客户端表单预览");
    ui.push_id((&page.key, form), |ui| {
        desktop_theme::client_style(ui.style_mut());
        match form {
            Form::Query if resource.shape == Shape::One => {
                ui.label("此页面直接显示详情，没有查询条件。");
            }
            Form::Query => {
                let mut directory = ui.data(|d| d.get_temp::<bool>(ui.id())).unwrap_or(false);
                if resource.shape == Shape::Roots {
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut directory, false, "存储根目录");
                        ui.selectable_value(&mut directory, true, "目录内容");
                    });
                    ui.data_mut(|d| d.insert_temp(ui.id(), directory));
                }
                let columns = resource.columns(&page.fields, directory);
                desktop_theme::native_form::query_inputs(ui, &columns, &mut Vec::new());
            }
            Form::Edit => {
                if let Some(spec) = native_form::for_resource(resource.key) {
                    ui.strong(spec.title);
                    ui.weak(format!("POST /api/{}", resource.endpoint));
                    let mut inputs = vec![String::new(); spec.fields.len()];
                    desktop_theme::native_form::create_inputs(ui, &spec, &mut inputs);
                } else {
                    ui.label("此原生页面没有新增或修改表单。");
                }
            }
        }
    });
}
