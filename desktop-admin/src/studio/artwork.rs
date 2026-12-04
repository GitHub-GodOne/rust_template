use crate::style;
use eframe::egui::{self, Color32 as C, Painter, Rect, Stroke, Ui};

pub(super) fn mark(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(31., 31.), egui::Sense::hover());
    let p = ui.painter_at(r);
    p.rect_filled(r, 9., style::ACCENT);
    let tile = |x, y, w, h| Rect::from_min_size(r.min + egui::vec2(x, y), egui::vec2(w, h));
    p.rect_filled(tile(7., 8., 7., 15.), 2., C::from_rgb(169, 218, 201));
    p.rect_filled(tile(16., 8., 8., 6.), 2., C::WHITE);
    p.rect_filled(tile(16., 16., 8., 7.), 2., C::from_rgb(216, 239, 229));
}

// Two native, resolution-independent illustrations of the tools behind the launcher.
pub(super) fn module(p: &Painter, rect: Rect, pages: bool) {
    let (base, tint, ink) = if pages {
        (
            C::from_rgb(221, 237, 229),
            C::from_rgb(165, 201, 181),
            C::from_rgb(43, 100, 79),
        )
    } else {
        (
            C::from_rgb(231, 233, 246),
            C::from_rgb(183, 187, 222),
            C::from_rgb(87, 90, 143),
        )
    };
    let p = p.with_clip_rect(rect);
    p.rect_filled(rect, 10., base);
    let o = rect.center();
    let at = |x, y| o + egui::vec2(x, y);
    let box_at = |x, y, w, h| Rect::from_min_size(at(x, y), egui::vec2(w, h));
    let paper = C::from_white_alpha(242);
    if pages {
        let window = box_at(-87., -43., 156., 86.);
        p.rect_filled(
            window.translate(egui::vec2(4., 5.)),
            7.,
            C::from_black_alpha(13),
        );
        p.rect_filled(window, 7., paper);
        p.rect_filled(box_at(-78., -34., 31., 68.), 4., ink);
        for y in [-23., -11., 1.] {
            p.rect_filled(box_at(-72., y, 17., 3.), 1., tint);
        }
        p.rect_filled(box_at(-36., -27., 43., 5.), 2., ink);
        for x in [-36., 6.] {
            p.rect_filled(box_at(x, -13., 35., 11.), 3., base);
        }
        let table = box_at(-24., 6., 112., 37.);
        p.rect_filled(
            table.translate(egui::vec2(1., 3.)),
            4.,
            C::from_black_alpha(13),
        );
        p.rect_filled(table, 4., C::WHITE);
        p.rect_filled(box_at(-24., 6., 112., 9.), 3., tint);
        for y in [21., 30.] {
            for (x, w) in [(-17., 21.), (16., 32.), (58., 21.)] {
                p.rect_filled(box_at(x, y, w, 2.), 1., tint);
            }
        }
    } else {
        let line = Stroke::new(1.6, tint);
        p.hline(o.x - 30. ..=o.x, o.y, line);
        p.vline(o.x, o.y - 28. ..=o.y + 28., line);
        for y in [-28., 0., 28.] {
            p.hline(o.x..=o.x + 22., o.y + y, line);
            p.rect_filled(
                box_at(20., y - 10., 65., 21.).translate(egui::vec2(1., 2.)),
                5.,
                C::from_black_alpha(10),
            );
            p.rect_filled(box_at(20., y - 10., 65., 21.), 5., paper);
            p.circle_filled(at(32., y), 5., base);
            p.add(egui::Shape::line(
                vec![at(29.5, y), at(31.5, y + 2.), at(35., y - 2.)],
                Stroke::new(1.25, ink),
            ));
            p.rect_filled(box_at(43., y - 1.5, 27., 3.), 1.5, tint);
        }
        let card = box_at(-86., -33., 58., 66.);
        p.rect_filled(
            card.translate(egui::vec2(2., 3.)),
            9.,
            C::from_black_alpha(13),
        );
        p.rect_filled(card, 9., ink);
        p.circle_filled(at(-57., -8.), 8., paper);
        p.rect_filled(box_at(-71., 3., 28., 11.), 5., paper);
        p.rect_filled(box_at(-67., 21., 20., 2.5), 1., tint);
    }
}
