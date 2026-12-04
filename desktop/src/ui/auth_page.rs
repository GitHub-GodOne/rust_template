use super::{chrome, theme};
use eframe::egui::{self, Align, Color32, RichText, Ui};

pub fn form(ctx: &egui::Context, title: &str, body: impl FnOnce(&mut Ui)) {
    egui::CentralPanel::default()
        .frame(theme::frame(theme::PAPER, 12))
        .show(ctx, |ui| {
            let size_id = egui::Id::new(("auth-card-height", title));
            let height = ctx.data(|d| d.get_temp::<f32>(size_id)).unwrap_or(350.);
            let top = ((ui.available_height() - height) * 0.5).max(0.);
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.add_space(top);
                    ui.with_layout(egui::Layout::top_down(Align::Center), |ui| {
                        let card = egui::Frame::new()
                            .fill(Color32::WHITE)
                            .stroke(egui::Stroke::new(1., theme::LINE))
                            .corner_radius(8)
                            .inner_margin(28)
                            .show(ui, |ui| {
                                ui.set_width(356.);
                                ui.with_layout(egui::Layout::top_down(Align::Min), |ui| {
                                    ui.horizontal(|ui| {
                                        let (r, _) = ui.allocate_exact_size(
                                            egui::vec2(26., 26.),
                                            egui::Sense::hover(),
                                        );
                                        chrome::avatar(ui, r.center(), 12.);
                                        ui.label(
                                            RichText::new("综合管理工作台").color(theme::MUTED),
                                        );
                                    });
                                    ui.add_space(12.);
                                    ui.label(
                                        RichText::new(title).size(24.).strong().color(theme::NAVY),
                                    );
                                    ui.add_space(10.);
                                    ui.spacing_mut().interact_size.y = 28.;
                                    body(ui);
                                });
                            });
                        let measured = card.response.rect.height();
                        if (measured - height).abs() > 0.5 {
                            ctx.data_mut(|d| d.insert_temp(size_id, measured));
                            ctx.request_repaint();
                        }
                    });
                });
        });
}
