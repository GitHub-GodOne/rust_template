use crate::{
    designer::{self, Pane},
    store::{self, Grants, Snapshot, Versions},
};
use anyhow::{Context, Result};
use desktop_schema::{Manifest, Page};
use desktop_theme as theme;
use eframe::egui::{self, Align, Color32};
use sqlx::PgPool;
use std::{
    future::Future,
    path::PathBuf,
    sync::mpsc::{self, Receiver, TryRecvError},
};
use tokio::runtime::Runtime;

mod artwork;
mod navigation;
mod permissions;
#[cfg(all(test, windows))]
mod visual_test;

enum Event {
    Connected(PgPool, Snapshot, Manifest, String, Result<String>),
    Sample(crate::probe::Sample),
    Saved(Versions, bool),
    Granted(i32, Grants),
    Registered(store::Permission),
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Home,
    Pages,
    Permissions,
}
#[derive(Clone, Copy)]
enum Confirm {
    Reload,
    Publish,
    Grant,
    Close,
}
pub struct Studio {
    runtime: Runtime,
    config: PathBuf,
    db: Option<PgPool>,
    snapshot: Option<Snapshot>,
    pending: Option<Receiver<Result<Event>>>,
    diagnostic_tx: mpsc::Sender<String>,
    diagnostic_rx: Receiver<String>,
    diagnostic_warning: Option<String>,
    doc: Manifest,
    baseline: Manifest,
    selected: usize,
    pane: Pane,
    probe: crate::probe::Probe,
    picker: Option<crate::reference::Picker>,
    mode: Mode,
    tabs: Vec<Mode>,
    directory: Option<navigation::Directory>,
    perm_search: String,
    new_permission: [String; 3],
    role: Option<i32>,
    grants: Grants,
    operation: &'static str,
    status: String,
    error: bool,
    confirm: Option<Confirm>,
    closing: bool,
}
impl Studio {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Result<Self> {
        crate::style::install(&cc.egui_ctx);
        let mut app = Self::disconnected(store::config_path()?)?;
        app.connect(&cc.egui_ctx);
        Ok(app)
    }
    fn disconnected(config: PathBuf) -> Result<Self> {
        let doc = Manifest::default();
        let (diagnostic_tx, diagnostic_rx) = mpsc::channel();
        Ok(Self {
            runtime: tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()?,
            config,
            db: None,
            snapshot: None,
            pending: None,
            diagnostic_tx,
            diagnostic_rx,
            diagnostic_warning: None,
            baseline: doc.clone(),
            doc,
            selected: 0,
            pane: Pane::Menu,
            probe: Default::default(),
            picker: None,
            mode: Mode::Home,
            tabs: Vec::new(),
            directory: None,
            perm_search: String::new(),
            new_permission: Default::default(),
            role: None,
            grants: Default::default(),
            operation: "连接数据库",
            status: String::new(),
            error: false,
            confirm: None,
            closing: false,
        })
    }
    fn task(
        &mut self,
        ctx: &egui::Context,
        operation: &'static str,
        future: impl Future<Output = Result<Event>> + Send + 'static,
    ) {
        let (tx, rx) = mpsc::channel();
        self.operation = operation;
        self.pending = Some(rx);
        let ctx = ctx.clone();
        self.runtime.spawn(async move {
            let _ = tx.send(future.await);
            ctx.request_repaint();
        });
        self.error = false;
        self.status = "正在处理…".into();
    }
    fn connect(&mut self, ctx: &egui::Context) {
        self.db = None;
        let path = self.config.clone();
        self.task(ctx, "载入管理配置", async move {
            let config = store::read_config(&path)?;
            let db = store::connect(&config).await?;
            let snapshot = store::load(&db)
                .await
                .context("读取管理配置失败，请确认已在该数据库完成业务服务迁移")?;
            let doc = snapshot
                .versions
                .draft
                .as_ref()
                .or(snapshot.versions.published.as_ref())
                .map(|s| serde_json::from_str(s))
                .transpose()
                .context("无法解析已保存的页面配置")?
                .unwrap_or_default();
            Ok(Event::Connected(
                db,
                snapshot,
                doc,
                config.server_url.clone(),
                store::credentials::load(&config),
            ))
        })
    }
    fn save(&mut self, ctx: &egui::Context, publish: bool) {
        let (Some(db), Some(ss)) = (self.db.clone(), self.snapshot.as_ref()) else {
            return;
        };
        let expected = ss.versions.clone();
        let doc = self.doc.clone();
        self.task(
            ctx,
            if publish {
                "发布配置"
            } else {
                "保存草稿"
            },
            async move {
                Ok(Event::Saved(
                    store::save(&db, expected, &doc, publish).await?,
                    publish,
                ))
            },
        );
    }
    fn grant(&mut self, ctx: &egui::Context) {
        let (Some(db), Some(ss), Some(role)) = (self.db.clone(), self.snapshot.as_ref(), self.role)
        else {
            return;
        };
        let expected = ss.grants.get(&role).cloned().unwrap_or_default();
        let wanted = self.grants.clone();
        self.task(ctx, "保存角色授权", async move {
            store::assign(&db, role, &expected, &wanted).await?;
            Ok(Event::Granted(role, wanted))
        });
    }
    fn role_dirty(&self) -> bool {
        self.snapshot
            .as_ref()
            .and_then(|s| s.grants.get(&self.role?))
            .map_or(!self.grants.is_empty(), |g| g != &self.grants)
    }
    fn report(&mut self, ctx: &egui::Context, code: &str, operation: &str, error: &anyhow::Error) {
        let (message, record) =
            theme::diagnostics::report_with_record("桌面管理端", code, operation, error);
        self.error = true;
        self.status = message;
        let Some(pool) = self.db.clone() else { return };
        let tx = self.diagnostic_tx.clone();
        let ctx = ctx.clone();
        self.runtime.spawn(async move {
            if store::record_diagnostic(&pool, &record).await.is_err() {
                let _ = tx.send(format!("流水号 {} 未写入网页日志中心，可在网页选择本机 JSONL 查询。请检查数据库连接和 operation_logs 的读写权限。", record.trace_id));
                ctx.request_repaint();
            }
        });
    }
    fn poll(&mut self, ctx: &egui::Context) {
        while let Ok(warning) = self.diagnostic_rx.try_recv() {
            self.diagnostic_warning = Some(warning);
        }
        let Some(rx) = &self.pending else {
            return;
        };
        let result = match rx.try_recv() {
            Ok(v) => v,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err(anyhow::anyhow!("后台任务已中断")),
        };
        self.pending = None;
        match result {
            Ok(Event::Sample(sample)) => {
                if let Some(page) = self.doc.pages.get(self.selected) {
                    self.probe.received(sample, page);
                }
                self.status = "试查完成".into();
            }
            Ok(Event::Connected(db, snapshot, doc, server, token)) => {
                let token = token.unwrap_or_else(|_| {
                    theme::diagnostics::hint(
                        "当前账户无法读取保存的接口密钥，请在接口凭据中重新保存。".into(),
                    );
                    String::new()
                });
                self.picker = None;
                self.probe = crate::probe::Probe::new(server, token);
                self.baseline = doc.clone();
                self.doc = doc;
                self.selected = 0;
                self.role = None;
                self.grants.clear();
                self.db = Some(db);
                self.snapshot = Some(snapshot);
                self.status = "数据库已连接".into();
            }
            Ok(Event::Saved(versions, published)) => {
                if let Some(s) = &mut self.snapshot {
                    s.versions = versions;
                }
                self.baseline = self.doc.clone();
                self.status = if published {
                    "已发布，客户端下次登录时生效"
                } else {
                    "草稿已保存"
                }
                .into();
            }
            Ok(Event::Registered(p)) => {
                self.new_permission = Default::default();
                if let Some(snapshot) = &mut self.snapshot {
                    snapshot.permissions.push(p);
                }
                self.status = "权限码已注册，可分配给角色".into();
            }
            Ok(Event::Granted(role, grants)) => {
                if let Some(s) = &mut self.snapshot {
                    s.grants.insert(role, grants);
                }
                self.status = "角色权限已保存".into();
            }
            Err(e) => {
                let code = e
                    .downcast_ref::<sqlx::Error>()
                    .and_then(|err| err.as_database_error())
                    .and_then(|err| err.code());
                self.report(
                    ctx,
                    code.as_deref().unwrap_or("ADMIN_OPERATION"),
                    self.operation,
                    &e,
                );
            }
        }
    }
}
impl eframe::App for Studio {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.render(ctx);
        desktop_theme::diagnostics::show(ctx);
    }
}
impl Studio {
    fn render(&mut self, ctx: &egui::Context) {
        self.poll(ctx);
        let dirty = self.doc != self.baseline;
        if ctx.input(|i| i.viewport().close_requested()) && !self.closing {
            if self.pending.is_some() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            } else if dirty || self.role_dirty() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.confirm = Some(Confirm::Close);
            }
        }
        let ready = self.pending.is_none()
            && self.confirm.is_none()
            && self.picker.is_none()
            && self.directory.is_none();
        let connected = self.db.is_some();
        egui::TopBottomPanel::top("toolbar")
            .frame(
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(23, 10))
                    .fill(Color32::WHITE),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    artwork::mark(ui);
                    if ui.available_width() > 920. {
                        ui.label(
                            egui::RichText::new("开发管理台").font(crate::style::heading(16.)),
                        );
                        ui.add_space(12.);
                    }
                    ui.add_enabled_ui(ready, |ui| self.tabs(ui));
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        if self.mode == Mode::Pages {
                            if ui
                                .add_enabled(
                                    ready && connected,
                                    egui::Button::new(
                                        egui::RichText::new("发布到客户端")
                                            .font(crate::style::heading(13.))
                                            .color(Color32::WHITE),
                                    )
                                    .fill(crate::style::ACCENT)
                                    .stroke(egui::Stroke::NONE),
                                )
                                .clicked()
                            {
                                match self.doc.validate() {
                                    Ok(()) => self.confirm = Some(Confirm::Publish),
                                    Err(e) if e.is::<desktop_schema::MissingInputs>() => {
                                        theme::diagnostics::hint(e.to_string());
                                    }
                                    Err(e) => {
                                        self.report(ctx, "CONFIG_VALIDATION", "校验发布配置", &e);
                                    }
                                }
                            }
                            if ui
                                .add_enabled(ready && connected, egui::Button::new("保存草稿"))
                                .clicked()
                            {
                                self.save(ctx, false);
                            }
                        }
                        if ui
                            .add_enabled(
                                ready,
                                egui::Button::new(if connected {
                                    "重新载入"
                                } else {
                                    "重新连接"
                                }),
                            )
                            .clicked()
                        {
                            if dirty || self.role_dirty() {
                                self.confirm = Some(Confirm::Reload);
                            } else {
                                self.connect(ctx);
                            }
                        }
                    });
                });
            });
        egui::TopBottomPanel::bottom("status")
            .frame(theme::frame(crate::style::CANVAS, 7))
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if self.pending.is_some() {
                        ui.spinner();
                    }
                    let (dot, _) =
                        ui.allocate_exact_size(egui::vec2(8., 12.), egui::Sense::hover());
                    ui.painter().circle_filled(
                        dot.center(),
                        3.,
                        if self.error {
                            Color32::DARK_RED
                        } else if connected {
                            crate::style::ACCENT
                        } else {
                            crate::style::MUTED
                        },
                    );
                    ui.colored_label(
                        if self.error {
                            Color32::DARK_RED
                        } else {
                            crate::style::MUTED
                        },
                        egui::RichText::new(&self.status).size(12.),
                    )
                    .on_hover_text(self.config.display().to_string());
                    if self.mode == Mode::Pages
                        && self.pane == Pane::Preview
                        && let Some(snapshot) = &self.snapshot
                    {
                        ui.separator();
                        let versions = &snapshot.versions;
                        if dirty || versions.draft.is_some() && versions.draft != versions.published
                        {
                            ui.small("未发布").on_hover_text("发布后重新登录客户端生效");
                        } else if versions.published.is_some() {
                            ui.small("已发布")
                                .on_hover_text("本次载入的草稿与发布版一致");
                        } else {
                            ui.small("内置配置");
                        }
                    } else if dirty {
                        ui.separator();
                        ui.small("草稿已修改");
                    }
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("错误日志").clicked() {
                            desktop_theme::diagnostics::open_logs("桌面管理端");
                        }
                        if let Some(warning) = &self.diagnostic_warning {
                            ui.colored_label(Color32::DARK_RED, "日志未同步")
                                .on_hover_text(warning);
                        }
                    });
                });
            });
        let mut trial = None;
        let mut lookup = None;
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(crate::style::CANVAS)
                    .inner_margin(egui::Margin::symmetric(28, 20)),
            )
            .show(ctx, |ui| {
                ui.add_enabled_ui(ready, |ui| {
                    if self.mode == Mode::Home {
                        self.home(ui);
                        return;
                    }
                    if self.mode == Mode::Permissions {
                        self.permissions(ui);
                        return;
                    }
                    let count = self.doc.pages.len();
                    let mut change = None;
                    let mut duplicate = false;
                    ui.horizontal_wrapped(|ui| {
                        if let Some(page) = self.doc.pages.get(self.selected) {
                            crate::style::title(ui, &page.title);
                            ui.label(
                                egui::RichText::new(page.code())
                                    .monospace()
                                    .size(13.)
                                    .color(crate::style::MUTED),
                            );
                        } else {
                            ui.heading("页面设计");
                        }
                        ui.add_enabled_ui(connected, |ui| {
                            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                                if count > 0 {
                                    ui.menu_button("页面操作", |ui| {
                                        if ui.button("复制页面").clicked() {
                                            duplicate = true;
                                            ui.close();
                                        }
                                        designer::order(ui, self.selected, count, &mut change);
                                        if change.is_some() {
                                            ui.close();
                                        }
                                    });
                                }
                                if ui.button("＋ 新建").clicked() {
                                    self.doc.pages.push(Page::blank());
                                    self.selected = self.doc.pages.len() - 1;
                                    self.probe.forget_page();
                                    self.pane = Pane::Menu;
                                }
                                if ui
                                    .add_enabled(count > 0, egui::Button::new("页面目录"))
                                    .clicked()
                                {
                                    self.directory =
                                        Some(navigation::Directory::new(self.selected));
                                }
                            });
                        });
                    });
                    if let Some(page) = self.doc.pages.get_mut(self.selected) {
                        self.probe.select_page(self.selected, page);
                        ui.add_enabled_ui(connected, |ui| {
                            ui.add_space(8.);
                            egui::ScrollArea::vertical()
                                .id_salt(("editor", self.selected))
                                .show(ui, |ui| {
                                    let roles = self
                                        .snapshot
                                        .as_ref()
                                        .map_or(&[][..], |s| s.roles.as_slice());
                                    trial = designer::page(
                                        ui,
                                        page,
                                        &mut self.pane,
                                        roles,
                                        &mut self.probe,
                                        &mut lookup,
                                    );
                                });
                        });
                    } else {
                        ui.label("点击「＋ 新建」开始配置");
                    }
                    if duplicate {
                        let mut p = self.doc.pages[self.selected].clone();
                        p.key.clear();
                        p.transaction_code.clear();
                        p.title.push_str(" 副本");
                        p.native = false;
                        p.enabled = false;
                        self.doc.pages.push(p);
                        self.selected = self.doc.pages.len() - 1;
                        self.pane = Pane::Menu;
                    }
                    if let Some(designer::Change::Move(_, b)) = &change {
                        self.selected = *b;
                    }
                    if change.is_some() {
                        self.probe.forget_page();
                    }
                    designer::reorder(&mut self.doc.pages, change);
                    self.selected = self.selected.min(self.doc.pages.len().saturating_sub(1));
                });
            });
        if let Some(directory) = &mut self.directory {
            match directory.show(ctx, &self.doc.pages) {
                Some(navigation::Selection::Open(index)) => {
                    self.selected = index;
                    self.directory = None;
                }
                Some(navigation::Selection::Cancel) => self.directory = None,
                None => {}
            }
        }
        if let Some(kind) = lookup
            && let (Some(page), Some(snapshot)) =
                (self.doc.pages.get_mut(self.selected), &self.snapshot)
        {
            let mut picker = crate::reference::Picker::new(
                kind,
                self.selected,
                kind.value(page).clone(),
                &snapshot.permissions,
            );
            if kind == crate::reference::Kind::Endpoint {
                picker.load(&self.runtime, self.probe.docs(), ctx.clone());
            }
            self.picker = Some(picker);
        }
        if let Some(mut picker) = self.picker.take() {
            if let Err(error) = picker.poll() {
                self.report(ctx, "ENDPOINT_CATALOG", "读取查询接口目录", &error);
            }
            use crate::reference::Action;
            match picker.show(ctx) {
                Some(Action::Pick(value)) => {
                    if let Some(page) = self.doc.pages.get_mut(picker.page) {
                        *picker.kind.value(page) = value;
                    }
                    ctx.memory_mut(|m| m.request_focus(picker.kind.input_id()));
                }
                Some(Action::Close) => ctx.memory_mut(|m| m.request_focus(picker.kind.input_id())),
                action => {
                    if matches!(action, Some(Action::Reload)) {
                        picker.load(&self.runtime, self.probe.docs(), ctx.clone());
                    }
                    self.picker = Some(picker);
                }
            }
        }
        if let Some(result) = self.probe.persist_change(&self.config) {
            match result {
                Ok(()) => {
                    self.status = "接口凭据已更新".into();
                    self.error = false;
                }
                Err(e) => self.report(ctx, "PROBE_CREDENTIAL", "保存接口凭据", &e),
            }
        }
        if let Some(request) = trial {
            self.task(ctx, "试查查询接口", async move {
                Ok(Event::Sample(
                    tokio::task::spawn_blocking(move || request.run()).await??,
                ))
            });
        }
        if let Some(confirm) = self.confirm {
            egui::Window::new("确认操作")
                .anchor(egui::Align2::CENTER_CENTER, [0., 0.])
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label(match confirm {
                        Confirm::Reload => "重新载入将放弃尚未保存的更改。",
                        Confirm::Close => "放弃尚未保存的更改并退出管理台？",
                        Confirm::Publish => "发布当前菜单、页面和操作配置？用户下次登录后生效。",
                        Confirm::Grant => "将所选权限写入业务系统，应用到该角色的所有用户？",
                    });
                    ui.horizontal(|ui| {
                        if ui.button("取消").clicked() {
                            self.confirm = None;
                        }
                        if crate::style::primary(ui, "确认").clicked() {
                            self.confirm = None;
                            match confirm {
                                Confirm::Reload => self.connect(ctx),
                                Confirm::Close => {
                                    self.closing = true;
                                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                }
                                Confirm::Publish => self.save(ctx, true),
                                Confirm::Grant => self.grant(ctx),
                            }
                        }
                    });
                });
        }
    }
}
