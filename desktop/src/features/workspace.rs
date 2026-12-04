use eframe::egui::{self, Color32, RichText, Ui};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
mod results;

use crate::{
    api::{Identity, UploadDestination},
    catalog::{Entry, Shape},
    features::{
        create::{self, CreateRecord},
        records::{self, Location, PAGE_SIZE, Records},
    },
    ui::{table, theme},
    worker::{Task, Worker},
};

#[derive(Default)]
struct Transfers {
    pending: VecDeque<(UploadDestination, PathBuf)>,
    sending: Option<Task<()>>,
    current: String,
    succeeded: usize,
    failures: Vec<String>,
}
impl Transfers {
    fn busy(&self) -> bool {
        self.sending.is_some() || !self.pending.is_empty()
    }
    fn poll(&mut self, worker: &Worker) -> bool {
        let mut finished = false;
        if let Some(result) = Task::poll(&mut self.sending) {
            match result {
                Ok(()) => self.succeeded += 1,
                Err(e) => self.failures.push(format!(
                    "{} · {}",
                    self.current,
                    crate::failure("UPLOAD", "上传文件", &e)
                )),
            }
            finished = self.pending.is_empty();
        }
        if self.sending.is_none()
            && let Some((location, path)) = self.pending.pop_front()
        {
            self.current = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            self.sending = Some(worker.request(move |s| s.upload(&location, &path)));
        }
        finished
    }
}

pub struct Tab {
    pub resource: Entry,
    configured: super::configured::Controls,
    page: usize,
    jump_input: String,
    reveal_editor: bool,
    location: Location,
    query: crate::ui::query::RecordQuery,
    details: bool,
    data: Arc<Records>,
    indices: Arc<Vec<usize>>,
    complete: bool,
    scan: Option<records::PageScan>,
    table: table::Table,
    export_path: Option<PathBuf>,
    exporting: Option<Task<String>>,
    export_error: Option<String>,
    loading: Option<Task<Records>>,
    error: Option<String>,
    selected: Option<usize>,
    transfers: Transfers,
    create: CreateRecord,
    notice: Option<String>,
}
impl Tab {
    #[cfg(all(test, windows))]
    pub fn has_records(&self) -> bool {
        !self.data.rows.is_empty()
    }
    #[cfg(test)]
    pub fn new(resource: &'static crate::catalog::Resource, worker: &Worker) -> Self {
        Self::from_entry(Entry::builtin(resource), worker)
    }
    pub fn from_entry(resource: Entry, worker: &Worker) -> Self {
        let table = table::Table::configured(&resource);
        let mut tab = Self {
            resource,
            configured: Default::default(),
            page: 1,
            jump_input: String::new(),
            reveal_editor: false,
            location: Location::default(),
            query: Default::default(),
            details: false,
            data: Default::default(),
            indices: Default::default(),
            complete: false,
            scan: None,
            table,
            export_path: None,
            exporting: None,
            export_error: None,
            loading: None,
            error: None,
            selected: None,
            transfers: Transfers::default(),
            create: CreateRecord::default(),
            notice: None,
        };
        tab.reload(worker);
        tab
    }
    pub fn editor_title(&self) -> Option<&str> {
        self.create
            .title()
            .or_else(|| self.configured.editor_title())
    }

    pub fn header(&self, ui: &mut Ui, active: bool) -> (bool, bool) {
        let title = self.resource.menu_label();
        let editor = self.editor_title();
        let (mut open, close) = ui
            .add_enabled_ui(editor.is_none(), |ui| {
                crate::ui::chrome::tab(
                    ui,
                    &self.resource.key,
                    &title,
                    active && editor.is_none(),
                    !self.writing(),
                )
            })
            .inner;
        if let Some(action) = editor {
            let key = format!("{}:edit", self.resource.key);
            let label = format!("{title}（{action}）");
            let response = ui.push_id(&key, |ui| {
                crate::ui::chrome::tab(ui, &key, &label, active, false)
            });
            open |= response.inner.0;
            if active && self.reveal_editor {
                response.response.scroll_to_me(Some(egui::Align::Center));
            }
        }
        (open, close)
    }
    pub fn writing(&self) -> bool {
        self.editor_title().is_some()
            || self.transfers.busy()
            || self.create.busy()
            || self.configured.busy()
            || self.export_path.is_some()
            || self.exporting.is_some()
    }
    pub fn poll(&mut self, worker: &Worker) {
        self.poll_results(worker);
        if self.configured.poll() {
            self.reload(worker);
        }
        if self.create.poll() {
            self.notice = Some("记录已创建".into());
            self.reload(worker);
        }
        if self.transfers.poll(worker) {
            self.notice = Some(format!(
                "上传完成 · {} 个成功，{} 个失败",
                self.transfers.succeeded,
                self.transfers.failures.len()
            ));
            self.reload(worker);
        }
    }
    pub fn selection(&self) -> Option<(Vec<(&str, &str)>, &records::Row)> {
        let row = self.data.rows.get(self.selected?)?;
        Some((self.resource.columns(!self.location.root.is_empty()), row))
    }

    fn result_bar(&mut self, ui: &mut Ui, worker: &Worker) {
        crate::ui::theme::frame(crate::ui::chrome::TAB_BLUE, 4).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.;
                ui.spacing_mut().button_padding = egui::vec2(11., 4.);
                ui.spacing_mut().interact_size.y = 28.;
                if ui.selectable_label(!self.details, "记录列表").clicked() {
                    self.details = false;
                }
                if ui.selectable_label(self.details, "记录详情").clicked() {
                    self.details = true;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if (self.resource.shape() == Shape::Page || self.total() > PAGE_SIZE)
                        && self.loading.is_none()
                    {
                        let pages = self.total().div_ceil(PAGE_SIZE).max(1);
                        let jump = ui.button("跳转").clicked();
                        let input = ui.add(
                            egui::TextEdit::singleline(&mut self.jump_input)
                                .id(ui.id().with("jump-page"))
                                .hint_text(self.page.to_string())
                                .desired_width(44.),
                        );
                        if jump
                            || (input.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                        {
                            if let Err(e) = self.jump_to_input(worker) {
                                desktop_theme::diagnostics::hint(e.to_string());
                            }
                        }
                        if ui
                            .add_enabled(self.page < pages, egui::Button::new("›"))
                            .on_hover_text("下一页")
                            .clicked()
                        {
                            self.go_to(self.page + 1, worker);
                        }
                        ui.small(format!("{} / {}", self.page, pages));
                        if ui
                            .add_enabled(self.page > 1, egui::Button::new("‹"))
                            .on_hover_text("上一页")
                            .clicked()
                        {
                            self.go_to(self.page - 1, worker);
                        }
                    }
                    ui.small(format!("共 {} 条", self.total()));
                });
            });
        });
    }
    pub fn show(&mut self, ui: &mut Ui, identity: &Identity, worker: &Worker) {
        let entry = self.resource.clone();
        let fields = entry.columns(!self.location.root.is_empty());
        let form = entry
            .native
            .and_then(|r| create::for_resource(r.key))
            .filter(|f| identity.permits(f.permission));
        self.reveal_editor = false;
        if let Some(title) = self.editor_title().map(str::to_owned) {
            egui::ScrollArea::vertical()
                .id_salt("record-editor")
                .show(ui, |ui| {
                    theme::frame(Color32::WHITE, 16).show(ui, |ui| {
                        if let (Some(f), Some(native)) = (&form, entry.native) {
                            self.create.show(ui, worker, native, f);
                        } else {
                            theme::heading(ui, &title);
                            ui.add_space(10.);
                            self.configured.form(ui, worker, &entry);
                        }
                    });
                });
            return;
        }
        ui.add_space(6.);
        theme::frame(Color32::WHITE, 12).show(ui, |ui| {
            ui.set_width(ui.available_width());
            theme::heading(
                ui,
                if self.resource.shape() == Shape::One {
                    &self.resource.title
                } else {
                    "查询条件"
                },
            );
            ui.add_space(8.);
            let mut apply = false;
            if self.resource.shape() == Shape::One {
                if let Some((fields, row)) = self.selection() {
                    for (labels, values) in fields.chunks(2).zip(row.values.chunks(2)) {
                        ui.columns(2, |cols| {
                            for (i, ((_, k), v)) in labels.iter().zip(values).enumerate() {
                                crate::ui::chrome::key_value(&mut cols[i], k, v);
                            }
                        });
                    }
                }
            } else if entry.native.is_some() {
                apply = self.query.fields(ui, &fields);
            } else {
                apply = self.configured.query_fields(ui, &entry, worker);
            }
            ui.add_space(9.);
            ui.horizontal_wrapped(|ui| {
                ui.add_space((ui.available_width() * 0.12).min(96.));
                if self.resource.shape() != Shape::One {
                    apply |= theme::primary(ui, "查询")
                        .on_hover_text("在全部记录中筛选")
                        .clicked();
                    if theme::primary(ui, "重置").clicked() && self.export_path.is_none() {
                        self.query.clear();
                        if entry.native.is_none() {
                            self.configured.clear_query();
                            self.page = 1;
                            self.reload(worker);
                        } else {
                            self.apply_query(worker);
                        }
                    }
                }
                if let Some(f) = &form
                    && theme::primary(ui, f.title).clicked()
                {
                    self.create.begin(f);
                }
                if ui
                    .add_enabled_ui(self.loading.is_none(), |ui| theme::primary(ui, "刷新"))
                    .inner
                    .clicked()
                    && desktop_theme::form::accepts(self.applied_parameters_valid())
                {
                    self.reload(worker);
                }
            });
            if apply && self.export_path.is_none() {
                if entry.native.is_none() {
                    if desktop_theme::form::accepts(self.configured.apply_query(&entry)) {
                        self.page = 1;
                        self.reload(worker);
                    }
                } else {
                    self.query.apply();
                    self.apply_query(worker);
                }
            }
            if entry.native.is_none() {
                let row = self.selected.and_then(|i| self.data.rows.get(i));
                self.configured.actions(ui, worker, &entry, identity, row);
            }
        });
        if self.editor_title().is_some() {
            self.reveal_editor = true;
            ui.ctx().request_repaint();
            return;
        }
        if !self.location.root.is_empty() {
            ui.horizontal(|ui| {
                if ui.button("上一层").clicked() {
                    if self.location.path.is_empty() {
                        self.location = Location::default();
                    } else {
                        self.location.path = self
                            .location
                            .path
                            .rsplit_once('/')
                            .map_or("", |(p, _)| p)
                            .into();
                    }
                    self.reset_location(worker);
                }
                ui.label(format!("{} / {}", self.location.root, self.location.path));
            });
            if !self.location.root.is_empty() && identity.permits("system:file:create") {
                self.accept_files(
                    ui,
                    worker,
                    UploadDestination::Directory {
                        root: self.location.root.clone(),
                        path: self.location.path.clone(),
                    },
                );
            }
        }
        if self.resource.native.is_some()
            && self.resource.key == "uploads"
            && identity.permits("system:upload:create")
        {
            self.accept_files(ui, worker, UploadDestination::DefaultMaterialBucket);
        }
        if let Some(message) = &self.notice {
            ui.label(RichText::new(message).color(theme::BLUE));
        }
        if !self.transfers.failures.is_empty() {
            ui.collapsing("查看上传失败的文件", |ui| {
                egui::ScrollArea::vertical().max_height(82.).show(ui, |ui| {
                    for msg in &self.transfers.failures {
                        ui.colored_label(Color32::DARK_RED, msg);
                    }
                });
            });
        }
        if self.exporting.is_some() {
            ui.weak("正在写入 Excel…");
        }
        if let Some(error) = &self.export_error {
            ui.colored_label(Color32::DARK_RED, error);
        }
        if let Some(e) = &self.error {
            ui.colored_label(Color32::DARK_RED, e);
            return;
        }
        if self.loading.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                if let Some(scan) = &self.scan {
                    ui.label(format!(
                        "正在读取全部记录 · 已读取 {} 条",
                        scan.data.rows.len()
                    ));
                } else {
                    ui.label("读取中…");
                }
            });
            return;
        }

        self.result_bar(ui, worker);
        ui.add_space(10.);
        if self.details {
            theme::frame(Color32::WHITE, 12).show(ui, |ui| {
                if let Some((fields, row)) = self.selection() {
                    for ((_, label), value) in fields.iter().zip(&row.values) {
                        crate::ui::chrome::key_value(ui, label, value);
                    }
                } else {
                    ui.label("请选择一条记录");
                }
            });
            return;
        }
        let directory = self
            .selected
            .filter(|&i| self.data.rows[i].location.is_some());
        let open = directory
            .filter(|_| ui.button("打开目录").clicked())
            .map(table::Action::Open);
        let range = self.visible_range();
        let page = table::Page {
            resource_key: &entry.key,
            in_directory: !self.location.root.is_empty(),
            fields: &fields,
            data: &self.data,
            indices: &self.indices[range],
            offset: self.offset(),
        };
        let can_export =
            identity.permits(self.resource.export_permission()) && self.exporting.is_none();
        let action = theme::frame(Color32::WHITE, 10)
            .show(ui, |ui| {
                self.table
                    .show(ui, page, &mut self.query, &mut self.selected, can_export)
            })
            .inner
            .or(open);
        match action {
            Some(table::Action::Open(index)) => {
                if let Some(next) = self.data.rows[index].location.clone() {
                    self.location = next;
                    self.reset_location(worker);
                } else {
                    self.selected = Some(index);
                    self.details = true;
                }
            }
            Some(table::Action::Query) => self.apply_query(worker),
            Some(table::Action::Export)
                if can_export && desktop_theme::form::accepts(self.applied_parameters_valid()) =>
            {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("Excel 工作簿", &["xlsx"])
                    .set_file_name(format!("{}-查询结果.xlsx", self.resource.title))
                    .save_file()
                {
                    self.export_to(path, worker);
                }
            }
            _ => {}
        }
    }
    fn accept_files(&mut self, ui: &mut Ui, worker: &Worker, destination: UploadDestination) {
        let over_panel = ui.input(|i| {
            i.pointer
                .latest_pos()
                .is_none_or(|pos| ui.max_rect().contains(pos))
        });
        let mut dropped = if over_panel {
            ui.input_mut(|i| std::mem::take(&mut i.raw.dropped_files))
                .into_iter()
                .filter_map(|f| f.path)
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        if ui.button("选择文件上传…").clicked()
            && let Some(files) = rfd::FileDialog::new().pick_files()
        {
            dropped.extend(files);
        }
        if !dropped.is_empty() {
            if !self.transfers.busy() {
                self.transfers = Transfers::default();
                self.notice = None;
            }
            self.transfers
                .pending
                .extend(dropped.into_iter().map(|p| (destination.clone(), p)));
            self.transfers.poll(worker);
        }
        ui.label(
            RichText::new(if self.transfers.busy() {
                format!(
                    "正在上传 {} · 后续 {} 个文件",
                    self.transfers.current,
                    self.transfers.pending.len()
                )
            } else {
                match destination {
                    UploadDestination::Directory { .. } => "拖入文件可上传到当前目录",
                    UploadDestination::DefaultMaterialBucket => {
                        "拖入文件可上传到默认存储桶根目录 · 私有"
                    }
                }
                .into()
            })
            .color(theme::MUTED),
        );
    }
}
