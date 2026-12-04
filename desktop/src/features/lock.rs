use crate::{
    ui::{auth_page, theme},
    worker::{Task, Worker},
};
use eframe::egui::{self, Align2, Color32, FontId, RichText, Sense, Stroke};

#[derive(Default, PartialEq, Eq, Debug)]
pub enum LockPage {
    #[default]
    Open,
    Curtain,
    Password,
}

#[derive(Default)]
pub struct ScreenLock {
    pub page: LockPage,
    password: String,
    pending: Option<Task<()>>,
    error: Option<String>,
    focus_password: bool,
}
impl ScreenLock {
    pub fn activate(&mut self) {
        *self = Self {
            page: LockPage::Curtain,
            ..Self::default()
        };
    }
    pub fn curtain(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default()
            .frame(theme::frame(theme::PAPER, 0))
            .show(ctx, |ui| {
                let center = ui.max_rect().center();
                let r = egui::Rect::from_center_size(center, egui::vec2(94., 94.));
                let button = ui.interact(r, egui::Id::new("open-unlock"), Sense::click());
                button.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "点击解锁")
                });
                let p = ui.painter();
                p.circle_filled(
                    center,
                    47.,
                    if button.hovered() || button.has_focus() {
                        theme::NAVY
                    } else {
                        theme::BLUE
                    },
                );
                p.rect_stroke(
                    egui::Rect::from_center_size(center - egui::vec2(0., 9.), egui::vec2(24., 25.)),
                    10.,
                    Stroke::new(3., Color32::WHITE),
                    egui::StrokeKind::Inside,
                );
                p.rect_filled(
                    egui::Rect::from_center_size(center + egui::vec2(0., 7.), egui::vec2(38., 27.)),
                    4.,
                    Color32::WHITE,
                );
                p.circle_filled(center + egui::vec2(0., 5.), 3.3, theme::NAVY);
                p.line_segment(
                    [center + egui::vec2(0., 5.), center + egui::vec2(0., 13.)],
                    Stroke::new(3., theme::NAVY),
                );
                p.text(
                    center + egui::vec2(0., 68.),
                    Align2::CENTER_CENTER,
                    "工作台已锁定",
                    FontId::proportional(19.),
                    theme::NAVY,
                );
                p.text(
                    center + egui::vec2(0., 95.),
                    Align2::CENTER_CENTER,
                    "点击锁图标解锁",
                    FontId::proportional(13.),
                    theme::MUTED,
                );
                if button
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    self.page = LockPage::Password;
                    self.focus_password = true;
                }
            });
    }

    /// Returns true if the user chooses to discard this session and sign in again.
    pub fn password_page(
        &mut self,
        ctx: &egui::Context,
        email: &str,
        worker: &Worker,
        can_logout: bool,
    ) -> bool {
        if let Some(result) = Task::poll(&mut self.pending) {
            match result {
                Ok(()) => {
                    *self = Self::default();
                    ctx.request_repaint();
                    return false;
                }
                Err(e) => {
                    self.error = Some(crate::failure("UNLOCK", "解锁工作台", &e));
                    self.focus_password = true;
                }
            }
        }
        let mut sign_out = false;
        auth_page::form(ctx, "解锁工作台", |ui| {
            ui.label(RichText::new(email).color(theme::NAVY));
            ui.add_space(8.);
            ui.label("当前账户密码");
            ui.add_enabled_ui(self.pending.is_none(), |ui| {
                let edit = ui.add(
                    egui::TextEdit::singleline(&mut self.password)
                        .background_color(desktop_theme::form::REQUIRED_BACKGROUND)
                        .id(egui::Id::new("unlock-password"))
                        .password(true)
                        .desired_width(f32::INFINITY),
                );
                if std::mem::take(&mut self.focus_password) {
                    edit.request_focus();
                }
                let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                ui.add_space(10.);
                if theme::primary(ui, "解锁").clicked() || (enter && ui.is_enabled()) {
                    if !desktop_theme::form::accepts(desktop_theme::form::check([(
                        "当前账户密码",
                        self.password.is_empty(),
                    )])) {
                        return;
                    }
                    let password = std::mem::take(&mut self.password);
                    self.error = None;
                    self.pending = Some(worker.request(move |s| s.confirm_password(password)));
                } else if ui.link("返回锁屏").clicked() {
                    self.activate();
                }
                if self.error.is_some() && can_logout && ui.link("退出当前会话并重新登录").clicked()
                {
                    sign_out = true;
                }
            });
            if self.pending.is_some() {
                ui.spinner();
            }
            if let Some(e) = &self.error {
                ui.colored_label(Color32::DARK_RED, e);
            }
        });
        sign_out
    }
}
