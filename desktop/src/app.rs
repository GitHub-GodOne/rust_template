use eframe::egui::{self, Align, Color32, RichText};
mod home;
#[cfg(test)]
mod home_tests;
mod shell;
mod sidebar;
#[cfg(all(test, windows))]
mod visual_test;
use crate::{
    api::Identity,
    catalog::{Entry, GROUPS},
    config::ClientConfig,
    features::{connection::Connection, lock::LockPage, workspace::Tab},
    ui::theme,
    worker::{Task, Worker},
};

pub struct Desktop {
    favorites: home::Favorites,
    connection: Connection,
    identity: Option<Identity>,
    worker: Worker,
    tabs: Vec<Tab>,
    entries: Vec<Entry>,
    active: Option<usize>,
    group: &'static str,
    search: crate::ui::chrome::MenuSearch,
    menu: crate::ui::navigation::NavigationMenu,
    information_collapsed: bool,
    information_width: Option<f32>,
    lock: crate::features::lock::ScreenLock,
    logout: Option<Task<()>>,
}

impl Desktop {
    pub fn new(cc: &eframe::CreationContext<'_>) -> anyhow::Result<Self> {
        Self::from_config(&cc.egui_ctx, ClientConfig::path()?)
    }
    fn from_config(ctx: &egui::Context, config_path: std::path::PathBuf) -> anyhow::Result<Self> {
        theme::install(ctx);
        let worker = Worker::new(ctx.clone())?;
        Ok(Self {
            favorites: Default::default(),
            connection: Connection::new(config_path, &worker),
            identity: None,
            worker,
            tabs: vec![],
            entries: vec![],
            active: None,
            group: GROUPS[0],
            search: Default::default(),
            menu: Default::default(),
            information_collapsed: false,
            information_width: None,
            lock: Default::default(),
            logout: None,
        })
    }
    fn open(&mut self, r: Entry) {
        if !self.identity.as_ref().is_some_and(|u| r.allowed(u)) {
            return;
        }
        self.menu.close();
        self.group = r.section();
        self.active = Some(
            self.tabs
                .iter()
                .position(|t| t.resource.key == r.key)
                .unwrap_or_else(|| {
                    self.tabs.push(Tab::from_entry(r, &self.worker));
                    self.tabs.len() - 1
                }),
        );
    }
    fn close(&mut self, index: usize) {
        if self.tabs[index].writing() {
            return;
        }
        self.tabs.remove(index);
        self.active = self.active.and_then(|active| {
            if active == index && self.tabs.is_empty() {
                None
            } else if index < active || active == self.tabs.len() {
                active.checked_sub(1)
            } else {
                Some(active)
            }
        });
        if let Some(tab) = self.active.and_then(|i| self.tabs.get(i)) {
            self.group = tab.resource.section();
        }
    }
    fn lock_screen(&mut self, ctx: &egui::Context) {
        egui::Popup::close_all(ctx);
        self.menu.close();
        self.search = Default::default();
        self.lock.activate();
        ctx.request_repaint();
    }
    fn poll(&mut self, ctx: &egui::Context) {
        if let Some(identity) = self.connection.poll(ctx, &self.worker) {
            self.favorites = Default::default();
            self.favorites.load(&self.worker);
            self.entries = identity
                .desktop_catalog
                .as_ref()
                .cloned()
                .unwrap_or_default()
                .pages
                .into_iter()
                .map(Entry::from_page)
                .filter(|e| e.allowed(&identity))
                .collect();
            self.information_collapsed = sidebar::load(&self.connection.address, &identity);
            self.identity = Some(identity);
            self.active = None;
        }
        for tab in &mut self.tabs {
            tab.poll(&self.worker);
        }
        if let Some(result) = Task::poll(&mut self.logout) {
            self.identity = None;
            self.favorites = Default::default();
            self.tabs.clear();
            self.entries.clear();
            self.active = None;
            self.search = Default::default();
            self.lock = Default::default();
            self.information_collapsed = false;
            self.menu.close();
            self.group = GROUPS[0];
            self.connection = Connection::new(self.connection.config_path.clone(), &self.worker);
            if let Err(e) = result {
                self.connection.error = Some(crate::failure("LOGOUT", "注销服务器会话", &e));
            }
        }
    }
}
impl eframe::App for Desktop {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.render(ctx);
        desktop_theme::diagnostics::show(ctx);
    }
}
impl Desktop {
    fn render(&mut self, ctx: &egui::Context) {
        self.poll(ctx);
        if self.logout.is_some() {
            crate::ui::auth_page::form(ctx, "正在退出登录", |ui| {
                ui.spinner();
            });
            return;
        }
        let Some(user) = &self.identity else {
            self.connection.show(ctx, &self.worker);
            return;
        };
        match self.lock.page {
            LockPage::Curtain => {
                self.lock.curtain(ctx);
                return;
            }
            LockPage::Password => {
                if self.lock.password_page(
                    ctx,
                    &user.email,
                    &self.worker,
                    !self.tabs.iter().any(Tab::writing),
                ) {
                    self.logout = Some(self.worker.request(|s| s.logout()));
                }
                return;
            }
            LockPage::Open => {}
        }
        self.toolbar(ctx);
        if self.lock.page != LockPage::Open || self.logout.is_some() {
            ctx.request_repaint();
            return;
        }
        self.status(ctx);
        self.navigation(ctx);
        if let Some(r) = self.menu.show(
            ctx,
            &self.entries,
            self.active
                .and_then(|i| self.tabs.get(i))
                .map(|t| t.resource.key.as_str()),
        ) {
            self.open(r);
        }
        egui::CentralPanel::default()
            .frame(theme::frame(Color32::WHITE, 0))
            .show(ctx, |ui| {
                let mut closing = None;
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(7, 1))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if crate::ui::chrome::tab(
                                ui,
                                "fixed-home",
                                "首页",
                                self.active.is_none(),
                                false,
                            )
                            .0
                            {
                                self.active = None;
                                self.group = GROUPS[0];
                            }
                            egui::ScrollArea::horizontal()
                                .id_salt("tabs")
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 2.;
                                        for (i, tab) in self.tabs.iter().enumerate() {
                                            let (open, close) =
                                                tab.header(ui, self.active == Some(i));
                                            if open {
                                                self.active = Some(i);
                                                self.group = tab.resource.section();
                                            }
                                            if close {
                                                closing = Some(i);
                                            }
                                        }
                                    });
                                });
                        });
                    });
                ui.separator();
                if let Some(i) = self.active {
                    if let (Some(identity), Some(tab)) = (&self.identity, self.tabs.get_mut(i)) {
                        ui.push_id(egui::Id::new(&tab.resource.key), |ui| {
                            tab.show(ui, identity, &self.worker)
                        });
                    }
                } else if let Some(entry) = self.favorites.show(ui, &self.entries, &self.worker) {
                    self.open(entry);
                }
                if let Some(i) = closing {
                    self.close(i);
                }
            });
    }
}
