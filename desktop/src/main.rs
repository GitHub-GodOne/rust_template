#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod api;
mod app;
mod catalog;
mod config;
mod features {
    pub mod configured;
    pub mod connection;
    pub mod create;
    pub mod lock;
    pub mod records;
    pub mod setup;
    pub mod spreadsheet;
    pub mod workspace;
}
mod ui {
    pub mod auth_page;
    pub mod chrome;
    pub mod navigation;
    pub mod query;
    pub mod table;
    pub mod theme;
}
#[cfg(test)]
mod test_server;
mod worker;

fn failure(code: &str, operation: &str, error: &anyhow::Error) -> String {
    if error.is::<api::ReauthRequired>() {
        return error.to_string();
    }
    desktop_theme::diagnostics::report("桌面客户端", code, operation, error)
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1180., 760.])
            .with_min_inner_size([820., 560.])
            .with_drag_and_drop(true),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    eframe::run_native(
        "综合管理工作台",
        options,
        Box::new(|cc| Ok(Box::new(app::Desktop::new(cc)?))),
    )
}
