pub mod diagnostics;
pub mod form;
pub mod native_form;
use egui::{
    self, Color32, FontData, FontDefinitions, FontFamily, FontId, RichText, Stroke, TextStyle,
};

pub const NAVY: Color32 = Color32::from_rgb(32, 79, 103);
pub const PINK: Color32 = Color32::from_rgb(218, 67, 147);
pub const BLUE: Color32 = Color32::from_rgb(0, 139, 205);
pub const PALE: Color32 = Color32::from_rgb(232, 243, 252);
pub const PAPER: Color32 = Color32::from_rgb(246, 249, 252);
pub const LINE: Color32 = Color32::from_rgb(213, 226, 237);
pub const INK: Color32 = Color32::from_rgb(28, 52, 73);
pub const MUTED: Color32 = Color32::from_rgb(82, 105, 124);

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let windows = std::env::var_os("WINDIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| "C:/Windows".into());
    let candidates = [
        windows.join("Fonts/msyh.ttc"),
        windows.join("Fonts/simhei.ttf"),
        "/System/Library/Fonts/PingFang.ttc".into(),
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc".into(),
        "/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc".into(),
    ];
    if let Some(bytes) = candidates.iter().find_map(|file| std::fs::read(file).ok()) {
        fonts
            .font_data
            .insert("system-cjk".into(), FontData::from_owned(bytes).into());
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            fonts
                .families
                .entry(family)
                .or_default()
                .push("system-cjk".into());
        }
    }
    ctx.set_fonts(fonts);
    ctx.set_theme(egui::Theme::Light);
    ctx.all_styles_mut(client_style);
}

pub fn client_style(s: &mut egui::Style) {
    s.visuals = egui::Visuals::light();
    s.visuals.panel_fill = Color32::WHITE;
    s.visuals.window_fill = Color32::WHITE;
    s.visuals.extreme_bg_color = PAPER;
    s.visuals.override_text_color = Some(INK);
    s.visuals.widgets.inactive.weak_bg_fill = PALE;
    s.visuals.widgets.inactive.bg_stroke = Stroke::new(1., LINE);
    s.visuals.text_edit_bg_color = Some(Color32::from_rgb(247, 250, 253));
    s.spacing.interact_size.y = 25.;
    s.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    s.visuals.selection.bg_fill = BLUE;
    s.spacing.item_spacing = egui::vec2(8., 5.);
    s.spacing.button_padding = egui::vec2(10., 3.);
    s.text_styles
        .insert(TextStyle::Body, FontId::proportional(13.));
    s.text_styles
        .insert(TextStyle::Button, FontId::proportional(13.));
}

pub fn primary(ui: &mut egui::Ui, title: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(title).color(Color32::WHITE))
            .fill(BLUE)
            .min_size(egui::vec2(56., 26.))
            .corner_radius(3),
    )
}

pub fn heading(ui: &mut egui::Ui, title: &str) {
    ui.horizontal(|ui| {
        let (mark, _) = ui.allocate_exact_size(egui::vec2(3., 13.), egui::Sense::hover());
        ui.painter().rect_filled(mark, 0., BLUE);
        ui.painter().rect_filled(
            egui::Rect::from_min_size(mark.min, egui::vec2(3., 5.)),
            0.,
            PINK,
        );
        ui.label(RichText::new(title).size(15.).color(NAVY).strong());
    });
}

pub fn frame(fill: Color32, margin: i8) -> egui::Frame {
    egui::Frame::new()
        .fill(fill)
        .inner_margin(egui::Margin::same(margin))
}

// A small set of line icons shares the same stroke and scale as the navigation rail.
pub fn symbol(ui: &egui::Ui, index: usize, center: egui::Pos2, color: Color32) {
    let p = ui.painter();
    let point = |x, y| center + egui::vec2(x, y);
    let stroke = Stroke::new(1.7, color);
    let rect = |x, y, w, h| egui::Rect::from_min_size(point(x, y), egui::vec2(w, h));
    let outline = |r| {
        p.rect_stroke(r, 2., stroke, egui::StrokeKind::Inside);
    };
    let line = |a, b| {
        p.line_segment([a, b], stroke);
    };
    match index {
        0 => {
            for (x, y) in [(-8., -8.), (2., -8.), (-8., 2.), (2., 2.)] {
                outline(rect(x, y, 7., 7.));
            }
        }
        1 => {
            p.circle_stroke(point(0., -5.), 4., stroke);
            outline(rect(-8., 2., 16., 7.));
        }
        2 => {
            outline(rect(-8., -7., 16., 16.));
            line(point(-4., -2.), point(4., -2.));
            line(point(-4., 3.), point(2., 3.));
        }
        3 => {
            outline(rect(-9., -4., 18., 13.));
            line(point(-8., -7.), point(-1., -7.));
            line(point(-1., -7.), point(2., -4.));
        }
        4 => {
            outline(rect(-9., -8., 18., 14.));
            line(point(-4., 9.), point(4., 9.));
            line(point(0., 6.), point(0., 9.));
        }
        5 => {
            for (x, y) in [(-7., 6.), (7., 6.)] {
                line(point(0., -5.), point(x, y));
                p.circle_filled(point(x, y), 3., color);
            }
            p.circle_filled(point(0., -6.), 3.5, color);
        }
        6 => {
            outline(rect(-8., -7., 16., 12.));
            line(point(-4., 5.), point(-7., 9.));
            line(point(-7., 9.), point(0., 5.));
            for x in [-4., 0., 4.] {
                p.circle_filled(point(x, -1.), 0.9, color);
            }
        }
        7 => {
            p.circle_stroke(point(0., -4.), 4.6, stroke);
            p.rect_filled(rect(-7., -2., 14., 11.), 2., chrome_pink());
            outline(rect(-7., -2., 14., 11.));
            line(point(0., 2.), point(0., 5.));
        }
        8 => {
            outline(rect(-7., -8., 14., 17.));
            line(point(-4., 0.), point(-1., 3.));
            line(point(-1., 3.), point(4., -3.));
        }
        _ => {
            p.circle_stroke(point(0., -1.), 6., stroke);
            line(point(-7., 5.), point(7., 5.));
            line(point(-2., 8.), point(2., 8.));
        }
    }
}

fn chrome_pink() -> Color32 {
    Color32::from_rgb(250, 224, 240)
}
