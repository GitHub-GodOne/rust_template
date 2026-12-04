use eframe::egui::{self, Align2, Color32, FontId, RichText, Sense, Stroke, Ui};

mod fonts;
pub use fonts::{body, heading};

pub const INK: Color32 = Color32::from_rgb(32, 39, 42);
pub const CANVAS: Color32 = Color32::from_rgb(246, 247, 248);
pub(crate) const BORDER: Color32 = Color32::from_rgb(221, 226, 226);
pub const ACCENT: Color32 = Color32::from_rgb(23, 101, 87);
pub const MUTED: Color32 = Color32::from_rgb(91, 105, 107);
pub(crate) const SELECTED: Color32 = Color32::from_rgb(228, 242, 236);
const HOVER: Color32 = Color32::from_rgb(236, 240, 239);

pub fn install(ctx: &egui::Context) {
    ctx.set_fonts(fonts::definitions());
    ctx.set_theme(egui::Theme::Light);
    ctx.all_styles_mut(|s| {
        desktop_theme::client_style(s);
        s.text_styles.insert(egui::TextStyle::Heading, heading(27.));
        s.text_styles.insert(egui::TextStyle::Body, body(14.));
        s.text_styles.insert(egui::TextStyle::Button, body(14.));
        s.text_styles.insert(egui::TextStyle::Small, body(12.));
        s.spacing.interact_size.y = 32.;
        s.spacing.item_spacing = egui::vec2(10., 8.);
        s.spacing.button_padding = egui::vec2(12., 5.);
        s.spacing.menu_margin = egui::Margin::same(6);
        s.visuals.override_text_color = Some(INK);
        s.visuals.extreme_bg_color = CANVAS;
        s.visuals.text_edit_bg_color = Some(Color32::WHITE);
        for (widget, fill, border) in [
            (&mut s.visuals.widgets.inactive, CANVAS, BORDER),
            (&mut s.visuals.widgets.hovered, HOVER, MUTED),
            (&mut s.visuals.widgets.active, SELECTED, ACCENT),
            (&mut s.visuals.widgets.open, SELECTED, BORDER),
        ] {
            widget.corner_radius = 7.into();
            widget.weak_bg_fill = fill;
            widget.bg_fill = fill;
            widget.bg_stroke = Stroke::new(1., border);
            widget.expansion = 0.;
        }
        s.visuals.hyperlink_color = ACCENT;
        s.visuals.faint_bg_color = CANVAS;
        s.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1., BORDER);
        s.visuals.selection.bg_fill = SELECTED;
        s.visuals.selection.stroke = Stroke::new(1., ACCENT);
        s.visuals.window_corner_radius = 14.into();
        s.visuals.menu_corner_radius = 9.into();
    });
}

pub fn title(ui: &mut Ui, label: &str) {
    ui.label(RichText::new(label).font(heading(28.)).color(INK));
}

pub fn card<R>(ui: &mut Ui, render: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .fill(Color32::WHITE)
        .stroke(Stroke::new(1., BORDER))
        .corner_radius(13)
        .inner_margin(20)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            render(ui)
        })
        .inner
}

pub fn section(ui: &mut Ui, label: &str) {
    ui.label(RichText::new(label).font(heading(17.)).color(INK));
}
pub fn caption(ui: &mut Ui, label: &str) {
    ui.label(RichText::new(label).font(body(13.)).color(MUTED));
}
pub fn edit(value: &mut String) -> egui::TextEdit<'_> {
    egui::TextEdit::singleline(value)
        .margin(egui::Margin::symmetric(9, 5))
        .desired_width(f32::INFINITY)
}
pub fn toggle(ui: &mut Ui, value: &mut bool, label: &str) -> egui::Response {
    let font = body(14.);
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, INK);
    let (rect, mut response) =
        ui.allocate_exact_size(egui::vec2(41. + galley.size().x, 30.), Sense::click());
    if response.clicked() {
        *value = !*value;
        response.mark_changed();
    }
    let p = ui.painter_at(rect);
    let track = egui::Rect::from_center_size(
        rect.left_center() + egui::vec2(16., 0.),
        egui::vec2(32., 19.),
    );
    p.rect_filled(track, 10., if *value { ACCENT } else { MUTED });
    if response.has_focus() {
        p.rect_stroke(
            track.expand(2.),
            12.,
            Stroke::new(1., ACCENT),
            egui::StrokeKind::Outside,
        );
    }
    p.circle_filled(
        egui::pos2(
            if *value {
                track.right() - 9.5
            } else {
                track.left() + 9.5
            },
            track.center().y,
        ),
        7.,
        Color32::WHITE,
    );
    p.galley(
        rect.left_center() + egui::vec2(41., -galley.size().y / 2.),
        galley,
        INK,
    );
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), *value, label)
    });
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn role_row(ui: &mut Ui, label: &str, selected: bool) -> egui::Response {
    let (r, response) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 36.), Sense::click());
    let p = ui.painter_at(r);
    if selected || response.hovered() || response.has_focus() {
        p.rect_filled(r, 7., if selected { SELECTED } else { HOVER });
    }
    if selected {
        p.circle_filled(r.left_center() + egui::vec2(11., 0.), 3., ACCENT);
    }
    p.text(
        r.left_center() + egui::vec2(22., 0.),
        Align2::LEFT_CENTER,
        label,
        if selected { heading(14.) } else { body(14.) },
        INK,
    );
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::SelectableLabel,
            ui.is_enabled(),
            selected,
            label,
        )
    });
    response
}

pub fn primary(ui: &mut Ui, title: &str) -> egui::Response {
    ui.add(
        egui::Button::new(
            RichText::new(title)
                .font(heading(14.))
                .color(Color32::WHITE),
        )
        .fill(ACCENT)
        .stroke(Stroke::NONE),
    )
}

pub fn segments(ui: &mut Ui, contents: impl FnOnce(&mut Ui)) {
    egui::Frame::new()
        .fill(Color32::from_rgb(232, 236, 236))
        .corner_radius(10)
        .inner_margin(3)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.;
            ui.horizontal(contents);
        });
}
pub fn segment(ui: &mut Ui, label: &str, selected: bool) -> egui::Response {
    let mut b = egui::Button::new(
        RichText::new(label)
            .font(if selected { heading(13.) } else { body(13.) })
            .color(if selected { INK } else { MUTED }),
    )
    .min_size(egui::vec2(74., 29.))
    .corner_radius(7)
    .stroke(Stroke::NONE);
    if selected {
        b = b.fill(Color32::WHITE);
    } else {
        b = b.frame_when_inactive(false);
    }
    ui.add(b)
}

pub fn modal_frame(ctx: &egui::Context) -> egui::Frame {
    egui::Frame::window(&ctx.style())
        .fill(Color32::WHITE)
        .inner_margin(19)
        .corner_radius(14)
}

pub fn directory_row(
    ui: &mut Ui,
    code: &str,
    name: &str,
    active: bool,
    enabled: bool,
) -> egui::Response {
    let (r, response) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 29.), Sense::click());
    let p = ui.painter_at(r);
    if active || response.hovered() {
        p.rect_filled(r, 4., if active { SELECTED } else { HOVER });
    }
    if active {
        p.rect_filled(
            egui::Rect::from_min_size(
                r.left_top() + egui::vec2(0., 5.),
                egui::vec2(3., r.height() - 10.),
            ),
            2.,
            ACCENT,
        );
    }
    let code_rect = p.text(
        r.left_center() + egui::vec2(8., 0.),
        Align2::LEFT_CENTER,
        format!("{code}-"),
        FontId::monospace(12.),
        if active { ACCENT } else { MUTED },
    );
    let clip = egui::Rect::from_min_max(
        egui::pos2(code_rect.right() + 2., r.top()),
        r.right_bottom() - egui::vec2(4., 0.),
    );
    p.with_clip_rect(clip).text(
        clip.left_center(),
        Align2::LEFT_CENTER,
        name,
        body(14.),
        if enabled { INK } else { MUTED },
    );
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("{code}-{name}"))
    });
    response
}

pub fn choice(
    ui: &mut Ui,
    name: &str,
    value: &str,
    selected: bool,
    compact: bool,
) -> egui::Response {
    let columns = compact && ui.available_width() >= 340.;
    let (r, response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), if columns { 32. } else { 42. }),
        Sense::click(),
    );
    let p = ui.painter_at(r);
    if selected || response.hovered() {
        p.rect_filled(r, 4., if selected { SELECTED } else { HOVER });
    }
    let left = r.left_top() + egui::vec2(10., if columns { 8. } else { 4. });
    let code = if columns {
        left + egui::vec2(r.width() * 0.37, 0.)
    } else {
        left + egui::vec2(0., 18.)
    };
    let mut name_rect = r;
    if columns {
        name_rect.max.x = code.x - 8.;
    }
    p.with_clip_rect(name_rect)
        .text(left, Align2::LEFT_TOP, name, body(14.), INK);
    p.text(code, Align2::LEFT_TOP, value, FontId::monospace(12.), MUTED);
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("{name} {value}"))
    });
    response
}
