use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use eframe::egui::{self, Color32};
use resvg::{tiny_skia, usvg};

use crate::{
    api::{Captcha, Identity, Server, SetupStatus},
    config::ClientConfig,
    ui::{auth_page, theme},
    worker::{Task, Worker},
};

struct Challenge {
    id: String,
    pixels: egui::ColorImage,
}
struct ConnectionInfo {
    status: SetupStatus,
    challenge: Option<Challenge>,
}

fn render_challenge(captcha: Captcha) -> Result<Challenge> {
    let data = captcha
        .image
        .strip_prefix("data:image/svg+xml;base64,")
        .context("验证码图像格式错误")?;
    ensure!(data.len() < 512_000, "验证码图像过大");
    static FONTS: OnceLock<Arc<usvg::fontdb::Database>> = OnceLock::new();
    let fonts = FONTS.get_or_init(|| {
        let mut fonts = usvg::fontdb::Database::new();
        fonts.load_system_fonts();
        Arc::new(fonts)
    });
    let opts = usvg::Options {
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_data: Box::new(|_, _, _| None),
            resolve_string: Box::new(|_, _| None),
        },
        fontdb: fonts.clone(),
        ..Default::default()
    };
    let tree = usvg::Tree::from_data(&STANDARD.decode(data)?, &opts)?;
    let mut pixels = tiny_skia::Pixmap::new(240, 88).context("无法生成验证码图像")?;
    let transform =
        tiny_skia::Transform::from_scale(240. / tree.size().width(), 88. / tree.size().height());
    resvg::render(&tree, transform, &mut pixels.as_mut());
    Ok(Challenge {
        id: captcha.captcha_id,
        pixels: egui::ColorImage::from_rgba_premultiplied([240, 88], pixels.data()),
    })
}

pub struct Connection {
    pub config_path: PathBuf,
    pub address: String,
    email: String,
    password: String,
    code: String,
    pub environment: String,
    pub configured: Option<bool>,
    image: Option<(String, egui::TextureHandle)>,
    forced_captcha: bool,
    connecting: Option<Task<ConnectionInfo>>,
    authenticating: Option<Task<Identity>>,
    pub error: Option<String>,
    setup: super::setup::Setup,
}

impl Connection {
    pub fn new(config_path: PathBuf, worker: &Worker) -> Self {
        let mut connection = Self {
            config_path,
            address: String::new(),
            email: String::new(),
            password: String::new(),
            code: String::new(),
            environment: String::new(),
            configured: None,
            image: None,
            forced_captcha: false,
            connecting: None,
            authenticating: None,
            error: None,
            setup: Default::default(),
        };
        connection.reload_config(worker);
        connection
    }

    fn reload_config(&mut self, worker: &Worker) {
        self.error = None;
        match ClientConfig::read(&self.config_path) {
            Ok(config) => {
                if self.address != config.server_url {
                    self.password.clear();
                    self.email.clear();
                    self.forced_captcha = false;
                    self.setup = Default::default();
                }
                self.address = config.server_url;
                self.connect(worker, self.forced_captcha);
            }
            Err(e) => {
                self.configured = None;
                self.address.clear();
                self.environment.clear();
                self.password.clear();
                self.code.clear();
                self.image = None;
                self.error = Some(crate::failure("CLIENT_CONFIG", "读取连接配置", &e));
            }
        }
    }
    fn connect(&mut self, worker: &Worker, force: bool) {
        let address = self.address.clone();
        self.image = None;
        self.code.clear();
        self.configured = None;
        self.environment.clear();
        self.connecting = Some(worker.submit(move |slot| {
            *slot = None;
            let server = Server::connect(&address)?;
            let status = server.status()?;
            let challenge = if status.configured {
                let challenge = server.captcha()?;
                if force || challenge.required {
                    Some(render_challenge(challenge)?)
                } else {
                    None
                }
            } else {
                None
            };
            *slot = Some(server);
            Ok(ConnectionInfo { status, challenge })
        }));
    }

    pub fn poll(&mut self, ctx: &egui::Context, worker: &Worker) -> Option<Identity> {
        if self.setup.poll() {
            self.connect(worker, false);
        }
        if let Some(result) = Task::poll(&mut self.connecting) {
            match result {
                Ok(info) => {
                    self.configured = Some(info.status.configured);
                    self.environment = info.status.environment;
                    self.image = info.challenge.map(|c| {
                        (
                            c.id,
                            ctx.load_texture(
                                "login-challenge",
                                c.pixels,
                                egui::TextureOptions::LINEAR,
                            ),
                        )
                    });
                }
                Err(e) => self.error = Some(crate::failure("CONNECT", "连接业务服务", &e)),
            }
        }
        if let Some(result) = Task::poll(&mut self.authenticating) {
            match result {
                Ok(identity) => {
                    self.password.clear();
                    self.code.clear();
                    self.image = None;
                    self.error = None;
                    return Some(identity);
                }
                Err(e) => {
                    self.error = Some(crate::failure("LOGIN", "登录", &e));
                    self.forced_captcha = true;
                    self.connect(worker, true);
                }
            }
        }
        None
    }

    pub fn show(&mut self, ctx: &egui::Context, worker: &Worker) {
        let setup = self.configured == Some(false);
        auth_page::form(
            ctx,
            if setup {
                "服务器初始化"
            } else {
                "账户登录"
            },
            |ui| {
                let busy =
                    self.connecting.is_some() || self.authenticating.is_some() || self.setup.busy();
                if !self.address.is_empty() {
                    ui.weak(&self.address)
                        .on_hover_text(self.config_path.display().to_string());
                }
                ui.add_space(8.);
                if setup {
                    self.setup.show(ui, worker);
                } else {
                    ui.add_enabled_ui(!busy && self.configured == Some(true), |ui| {
                        ui.label("登录邮箱");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.email)
                                .background_color(desktop_theme::form::REQUIRED_BACKGROUND)
                                .id(egui::Id::new("login-email"))
                                .hint_text("name@example.com")
                                .desired_width(f32::INFINITY),
                        );
                        ui.add_space(6.);
                        ui.label("登录密码");
                        let password = ui.add(
                            egui::TextEdit::singleline(&mut self.password)
                                .background_color(desktop_theme::form::REQUIRED_BACKGROUND)
                                .id(egui::Id::new("login-password"))
                                .password(true)
                                .desired_width(f32::INFINITY),
                        );
                        let enter_pressed = ui.input(|i| i.key_pressed(egui::Key::Enter));
                        let mut enter = password.lost_focus() && enter_pressed;
                        if let Some((_, texture)) = &self.image {
                            let id = texture.id();
                            ui.label("验证码");
                            ui.horizontal(|ui| {
                                let code = ui.add(
                                    egui::TextEdit::singleline(&mut self.code)
                                        .background_color(desktop_theme::form::REQUIRED_BACKGROUND)
                                        .desired_width(85.),
                                );
                                enter |= code.lost_focus() && enter_pressed;
                                ui.image((id, egui::vec2(120., 44.)));
                                if ui.button("换一张").clicked() {
                                    self.connect(worker, true);
                                }
                            });
                        }
                        ui.add_space(12.);
                        if theme::primary(ui, "登录").clicked() || (enter && ui.is_enabled()) {
                            if !desktop_theme::form::accepts(desktop_theme::form::check([
                                ("登录邮箱", self.email.trim().is_empty()),
                                ("登录密码", self.password.is_empty()),
                                (
                                    "验证码",
                                    self.image.is_some() && self.code.trim().is_empty(),
                                ),
                            ])) {
                                return;
                            }
                            let email = self.email.trim().to_owned();
                            let password = std::mem::take(&mut self.password);
                            let challenge = self
                                .image
                                .as_ref()
                                .map(|(id, _)| (id.clone(), self.code.trim().to_owned()));
                            self.error = None;
                            self.authenticating =
                                Some(worker.request(move |s| s.login(email, password, challenge)));
                        }
                    });
                }
                if busy {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.weak("正在联系服务器…");
                    });
                }
                if let Some(e) = &self.error {
                    ui.colored_label(Color32::DARK_RED, e);
                    if ui.link("错误日志").clicked() {
                        desktop_theme::diagnostics::open_logs("桌面客户端");
                    }
                }
                ui.add_space(10.);
                if ui
                    .add_enabled(!busy, egui::Button::new("重新读取配置").frame(false))
                    .on_hover_text(self.config_path.display().to_string())
                    .clicked()
                {
                    self.reload_config(worker);
                }
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        time::{Duration, Instant},
    };

    #[test]
    fn repairing_config_reconnects_without_restarting() {
        let path =
            std::env::temp_dir().join(format!("gpt-images-connect-{}.json", std::process::id()));
        let ctx = egui::Context::default();
        let worker = Worker::new(ctx.clone()).unwrap();
        let fixture = crate::test_server::Fixture::start();

        fs::write(&path, r#"{"server_url":"ftp://example.test"}"#).unwrap();
        let mut login = Connection::new(path.clone(), &worker);
        assert!(
            login
                .error
                .as_ref()
                .unwrap()
                .contains(path.to_str().unwrap())
        );
        assert!(login.connecting.is_none());
        assert!(login.address.is_empty());
        fs::write(
            &path,
            format!(
                "\u{feff}{}",
                serde_json::json!({"server_url":fixture.address})
            ),
        )
        .unwrap();
        login.reload_config(&worker);
        let deadline = Instant::now() + Duration::from_secs(5);
        while login.connecting.is_some() {
            assert!(Instant::now() < deadline);
            login.poll(&ctx, &worker);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(login.error.is_none());
        assert_eq!(login.configured, Some(true));
        assert_eq!(login.address, fixture.address);
        fs::remove_file(&path).unwrap();
        login.reload_config(&worker);
        assert!(login.configured.is_none());
        assert!(login.error.is_some());
        assert!(login.connecting.is_none());
    }
}
