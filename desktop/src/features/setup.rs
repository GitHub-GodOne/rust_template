use crate::{
    ui::theme,
    worker::{Task, Worker},
};
use eframe::egui::{self, Ui};
use serde_json::{Value, json};

pub struct Setup {
    host: String,
    port: u16,
    db: String,
    user: String,
    password: String,
    ssl: &'static str,
    admin: String,
    email: String,
    admin_password: String,
    confirmed: bool,
    test: Option<Task<Value>>,
    install: Option<Task<Value>>,
    message: Option<String>,
}
impl Default for Setup {
    fn default() -> Self {
        Self {
            host: "localhost".into(),
            port: 5432,
            db: "gpt_images".into(),
            user: "postgres".into(),
            password: String::new(),
            ssl: "prefer",
            admin: "Admin".into(),
            email: String::new(),
            admin_password: String::new(),
            confirmed: false,
            test: None,
            install: None,
            message: None,
        }
    }
}

impl Setup {
    pub fn busy(&self) -> bool {
        self.test.is_some() || self.install.is_some()
    }
    pub fn poll(&mut self) -> bool {
        if let Some(result) = Task::poll(&mut self.test) {
            self.message = Some(match result {
                Ok(value) if value["database_exists"] == true => "连接成功，数据库已存在".into(),
                Ok(_) => "连接成功，安装时将创建数据库".into(),
                Err(e) => crate::failure("DB_TEST", "测试数据库连接", &e),
            });
        }
        if let Some(result) = Task::poll(&mut self.install) {
            match result {
                Ok(_) => {
                    *self = Self::default();
                    return true;
                }
                Err(e) => self.message = Some(crate::failure("SETUP", "初始化业务服务", &e)),
            }
        }
        false
    }

    fn database(&self) -> Value {
        json!({"engine":"postgres","host":self.host.trim(),"port":self.port,"database":self.db.trim(),
            "username":self.user.trim(),"password":self.password,"ssl_mode":self.ssl})
    }
    fn check_inputs(&self, install: bool) -> anyhow::Result<()> {
        desktop_theme::form::check([
            ("数据库主机", self.host.trim().is_empty()),
            ("数据库名称", self.db.trim().is_empty()),
            ("数据库用户", self.user.trim().is_empty()),
            ("管理员名称", install && self.admin.trim().is_empty()),
            ("管理员邮箱", install && self.email.trim().is_empty()),
            ("管理员密码", install && self.admin_password.is_empty()),
        ])
    }

    pub fn show(&mut self, ui: &mut Ui, worker: &Worker) {
        ui.strong("初始化 PostgreSQL 与管理员");
        ui.add_enabled_ui(!self.busy(), |ui| {
            egui::Grid::new("setup-db").num_columns(2).show(ui, |ui| {
                for (label, value, secret) in [
                    ("数据库主机", &mut self.host, false),
                    ("数据库名称", &mut self.db, false),
                    ("数据库用户", &mut self.user, false),
                    ("数据库密码", &mut self.password, true),
                ] {
                    ui.label(label);
                    desktop_theme::form::text(ui, egui::TextEdit::singleline(value).password(secret), !secret);
                    ui.end_row();
                }
                ui.label("端口");
                ui.add(egui::DragValue::new(&mut self.port).range(1..=65535));
                ui.end_row();
                ui.label("SSL 模式");
                egui::ComboBox::from_id_salt("ssl").selected_text(self.ssl).show_ui(ui, |ui| {
                    for mode in ["disable","prefer","require","verify-ca","verify-full"] {
                        ui.selectable_value(&mut self.ssl, mode, mode);
                    }
                });
                ui.end_row();
            });
            if ui.button("测试数据库连接").clicked() && desktop_theme::form::accepts(self.check_inputs(false)) {
                let payload = json!({"database":self.database()});
                self.test = Some(worker.request(move |s| s.setup("setup/test", payload)));
            }
            ui.separator();
            egui::Grid::new("setup-admin").num_columns(2).show(ui, |ui| {
                for (label, value, secret) in [
                    ("管理员名称", &mut self.admin, false), ("管理员邮箱", &mut self.email, false),
                    ("管理员密码", &mut self.admin_password, true),
                ] {
                    ui.label(label);
                    desktop_theme::form::text(ui, egui::TextEdit::singleline(value).password(secret), true);
                    ui.end_row();
                }
            });
            ui.checkbox(&mut self.confirmed, "在上述数据库执行迁移并创建管理员");
            if ui.add_enabled_ui(self.confirmed, |ui| theme::primary(ui, "安装并初始化")).inner.clicked()
                && desktop_theme::form::accepts(self.check_inputs(true)) {
                let payload = json!({"database":self.database(),"admin":{"name":self.admin.trim(),"email":self.email.trim(),"password":self.admin_password}});
                self.install = Some(worker.request(move |s| s.setup("setup/complete", payload)));
            }
        });
        if self.busy() {
            ui.spinner();
        }
        if let Some(message) = &self.message {
            ui.label(message);
        }
    }
}
