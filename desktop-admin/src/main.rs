#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod designer;
mod probe;
mod reference;
mod store;
mod studio;
mod style;
use eframe::egui;
fn main() -> eframe::Result {
    eframe::run_native(
        "桌面客户端开发管理台",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_inner_size([1170., 770.])
                .with_min_inner_size([840., 560.]),
            renderer: eframe::Renderer::Wgpu,
            ..Default::default()
        },
        Box::new(|cc| Ok(Box::new(studio::Studio::new(cc)?))),
    )
}
