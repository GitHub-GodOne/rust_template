use crate::{
    catalog::Resource,
    ui::theme,
    worker::{Task, Worker},
};
use anyhow::Result;
use eframe::egui::{self, Ui};
use reqwest::Method;
use serde_json::{Map, Value};

use desktop_schema::native_form::{
    Field,
    Input::{Note, Optional, OptionalId, Password, Text},
};
pub use desktop_schema::native_form::{Form, for_resource};

fn payload(fields: &[Field], inputs: &[String]) -> Result<Value> {
    desktop_theme::form::check(fields.iter().zip(inputs).map(|((_, label, kind), raw)| {
        (
            *label,
            match kind {
                Optional | OptionalId => false,
                Password => raw.is_empty(),
                Text | Note => raw.trim().is_empty(),
            },
        )
    }))?;
    let mut body = Map::new();
    for ((key, label, kind), raw) in fields.iter().zip(inputs) {
        let value = if matches!(kind, Password) {
            raw.as_str()
        } else {
            raw.trim()
        };
        if value.is_empty() && matches!(kind, Optional | OptionalId) {
            continue;
        }
        let data = if matches!(kind, OptionalId) {
            let id = value
                .parse::<u64>()
                .ok()
                .filter(|n| *n > 0)
                .ok_or_else(|| anyhow::anyhow!("{label}需要正整数"))?;
            Value::from(id)
        } else {
            Value::from(value)
        };
        body.insert((*key).to_owned(), data);
    }
    Ok(Value::Object(body))
}

#[derive(Default)]
pub struct CreateRecord {
    title: Option<&'static str>,
    inputs: Vec<String>,
    saving: Option<Task<()>>,
    reauth: Option<String>,
    error: Option<String>,
}

impl CreateRecord {
    pub fn title(&self) -> Option<&'static str> {
        self.title
    }
    pub fn busy(&self) -> bool {
        self.saving.is_some()
    }
    pub fn poll(&mut self) -> bool {
        match Task::poll(&mut self.saving) {
            Some(Ok(())) => {
                *self = Self::default();
                true
            }
            Some(Err(e)) => {
                if e.is::<crate::api::ReauthRequired>() {
                    self.reauth = Some(String::new());
                }
                self.error = Some(crate::failure("CREATE", "新增记录", &e));
                false
            }
            None => false,
        }
    }
    pub fn begin(&mut self, spec: &Form) {
        if self.title.is_none() {
            self.title = Some(spec.title);
            self.inputs = vec![String::new(); spec.fields.len()];
        }
    }
    pub fn show(&mut self, ui: &mut Ui, worker: &Worker, resource: &'static Resource, spec: &Form) {
        if self.title.is_none() {
            return;
        }
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.strong(spec.title);
            ui.add_enabled_ui(!self.busy(), |ui| {
                desktop_theme::native_form::create_inputs(ui, spec, &mut self.inputs);
                if let Some(password) = &mut self.reauth {
                    ui.label("确认当前账户密码");
                    desktop_theme::form::text(
                        ui,
                        egui::TextEdit::singleline(password).password(true),
                        true,
                    );
                }
                ui.horizontal(|ui| {
                    if theme::primary(ui, "保存").clicked() {
                        if !desktop_theme::form::accepts(desktop_theme::form::check([(
                            "当前账户密码",
                            self.reauth.as_ref().is_some_and(String::is_empty),
                        )])) {
                            return;
                        }
                        match payload(spec.fields, &self.inputs) {
                            Ok(body) => {
                                let confirm = self.reauth.as_mut().map(std::mem::take);
                                self.error = None;
                                self.saving = Some(worker.request(move |s| {
                                    if let Some(password) = confirm {
                                        s.confirm_password(password)?;
                                    }
                                    s.write(Method::POST, resource.endpoint, body)?;
                                    Ok(())
                                }));
                            }
                            Err(e) => desktop_theme::diagnostics::hint(e.to_string()),
                        }
                    }
                    if ui.button("取消").clicked() {
                        *self = Self::default();
                    }
                });
            });
            if self.busy() {
                ui.spinner();
            }
            if let Some(e) = &self.error {
                ui.colored_label(egui::Color32::DARK_RED, e);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn optional_ids_are_numeric_and_passwords_preserve_spaces() {
        let fields = for_resource("users").unwrap().fields;
        let mut values = [" Name ", "a@b", " Pwd 123 ", "17"].map(String::from);
        let v = payload(fields, &values).unwrap();
        assert_eq!(v["password"], " Pwd 123 ");
        assert_eq!(v["tenant_id"], 17);
        values[3].clear();
        assert!(payload(fields, &values).unwrap().get("tenant_id").is_none());
    }
}
