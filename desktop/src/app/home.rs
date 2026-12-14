use crate::{
    catalog::Entry,
    worker::{Task, Worker},
};
use desktop_schema::home_transactions::{HomeTransactions, KEY};
use eframe::egui::{self, Ui};
use serde::Deserialize;
use serde_json::json;

#[derive(Deserialize)]
struct Preference {
    value: Option<HomeTransactions>,
}

fn endpoint() -> String {
    format!("user/preferences/{KEY}")
}

#[derive(Default)]
pub(super) struct Favorites {
    pending: Option<Task<Preference>>,
    saved: Option<HomeTransactions>,
    editor: Option<Editor>,
    error: Option<String>,
}

struct Editor {
    draft: HomeTransactions,
    search: String,
    selected: Option<String>,
}

impl Editor {
    fn show(&mut self, ui: &mut Ui, entries: &[Entry]) {
        ui.strong("已选交易");
        let visible: Vec<_> = self
            .draft
            .menus
            .iter()
            .enumerate()
            .filter_map(|(index, key)| {
                entries
                    .iter()
                    .find(|e| e.key == *key)
                    .map(|entry| (index, entry))
            })
            .collect();
        let mut selected = self.selected.clone();
        if visible.is_empty() {
            ui.weak("尚未选择交易");
        }
        egui::ScrollArea::vertical()
            .id_salt("chosen")
            .max_height(145.)
            .show(ui, |ui| {
                for (_, entry) in &visible {
                    if ui
                        .selectable_label(selected.as_ref() == Some(&entry.key), entry.menu_label())
                        .clicked()
                    {
                        selected = Some(entry.key.clone());
                    }
                }
            });
        self.selected = selected;
        let position = visible
            .iter()
            .position(|(_, entry)| Some(&entry.key) == self.selected.as_ref());
        ui.horizontal(|ui| {
            let up = ui
                .add_enabled(position.is_some_and(|p| p > 0), egui::Button::new("上移"))
                .clicked();
            let down = ui
                .add_enabled(
                    position.is_some_and(|p| p + 1 < visible.len()),
                    egui::Button::new("下移"),
                )
                .clicked();
            let remove = ui
                .add_enabled(position.is_some(), egui::Button::new("移除"))
                .clicked();
            if let Some(pos) = position {
                let index = visible[pos].0;
                if up || down {
                    let neighbor = if up { pos - 1 } else { pos + 1 };
                    self.draft.menus.swap(index, visible[neighbor].0);
                } else if remove {
                    self.draft.menus.remove(index);
                    self.selected = None;
                }
            }
        });
        ui.separator();
        ui.add(
            egui::TextEdit::singleline(&mut self.search)
                .hint_text("请输入交易码或菜单名称")
                .desired_width(f32::INFINITY),
        );
        let term = self.search.trim().to_lowercase();
        egui::ScrollArea::vertical()
            .id_salt("available")
            .max_height(175.)
            .show(ui, |ui| {
                let mut found = false;
                for entry in entries {
                    let label = entry.menu_label();
                    if self.draft.menus.contains(&entry.key)
                        || !label.to_lowercase().contains(&term)
                    {
                        continue;
                    }
                    found = true;
                    if ui.button(format!("＋ {label}")).clicked() {
                        self.draft.menus.push(entry.key.clone());
                        self.selected = Some(entry.key.clone());
                    }
                }
                if !found {
                    ui.weak("没有可添加的匹配交易");
                }
            });
    }
}

impl Favorites {
    pub fn load(&mut self, worker: &Worker) {
        self.error = None;
        self.pending = Some(worker.request(|server| server.get(&endpoint(), &[])));
    }
    fn save(&mut self, worker: &Worker, draft: HomeTransactions) {
        self.error = None;
        self.pending = Some(worker.request(move |server| {
            let data = server.write(reqwest::Method::PUT, &endpoint(), json!({"value": draft}))?;
            Ok(serde_json::from_value(data)?)
        }));
    }
    pub fn show(&mut self, ui: &mut Ui, entries: &[Entry], worker: &Worker) -> Option<Entry> {
        if let Some(result) = Task::poll(&mut self.pending) {
            match result {
                Ok(p) => {
                    self.saved = p.value;
                    self.editor = None;
                    self.error = None;
                }
                Err(e) => {
                    let action = if self.editor.is_some() {
                        "保存常用交易"
                    } else {
                        "读取常用交易"
                    };
                    self.error = Some(crate::failure("HOME_TRANSACTIONS", action, &e));
                }
            }
        }
        let keys = self.saved.clone().unwrap_or_else(|| HomeTransactions {
            menus: entries
                .iter()
                .filter(|e| e.key != "dashboard")
                .take(8)
                .map(|e| e.key.clone())
                .collect(),
        });
        let mut open = None;
        crate::ui::theme::frame(egui::Color32::WHITE, 12).show(ui, |ui| {
            ui.horizontal(|ui| {
                crate::ui::theme::heading(ui, "常用交易");
                if ui
                    .add_enabled(
                        self.pending.is_none() && self.error.is_none(),
                        egui::Button::new("设置常用交易"),
                    )
                    .clicked()
                {
                    self.editor = Some(Editor {
                        draft: keys.clone(),
                        search: String::new(),
                        selected: None,
                    });
                }
                if ui
                    .add_enabled(self.pending.is_none(), egui::Button::new("刷新"))
                    .clicked()
                {
                    self.load(worker);
                }
            });
            if self.pending.is_some() {
                ui.spinner();
                return;
            }
            if let Some(error) = &self.error {
                ui.label(error);
                return;
            }
            ui.horizontal_wrapped(|ui| {
                let mut visible = false;
                for entry in keys
                    .menus
                    .iter()
                    .filter_map(|key| entries.iter().find(|e| e.key == *key))
                {
                    visible = true;
                    if ui.button(entry.menu_label()).clicked() {
                        open = Some(entry.clone());
                    }
                }
                if !visible {
                    ui.weak("暂无常用交易");
                }
            });
        });
        if let Some(editor) = &mut self.editor {
            let mut save = false;
            let mut cancel = false;
            let modal = egui::Modal::new(ui.id().with("edit-favorites")).show(ui.ctx(), |ui| {
                ui.set_width((ui.ctx().screen_rect().width() - 64.).clamp(250., 460.));
                ui.heading("设置常用交易");
                ui.add_enabled_ui(self.pending.is_none(), |ui| {
                    editor.show(ui, entries);
                    if let Some(err) = &self.error {
                        ui.colored_label(egui::Color32::DARK_RED, err);
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        save = crate::ui::theme::primary(ui, "保存").clicked();
                        cancel = ui.button("取消").clicked();
                    });
                });
            });
            if save {
                let draft = editor.draft.clone();
                self.save(worker, draft);
            } else if self.pending.is_none() && (cancel || modal.should_close()) {
                self.editor = None;
                self.error = None;
            }
        }
        open
    }
}
