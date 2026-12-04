use super::theme;
use crate::catalog::{Entry, GROUPS};
use eframe::egui::{self, Id, Popup, RectAlign, Response, Ui, containers::menu::SubMenuButton};
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MenuSource {
    All,
    Group(&'static str),
}
impl MenuSource {
    pub fn id(self) -> Id {
        match self {
            Self::All => Id::new("function-menu-toggle"),
            Self::Group(group) => Id::new(("nav-group", group)),
        }
    }
}

pub fn group_resources<'a>(
    entries: &'a [Entry],
    group: &'static str,
) -> impl Iterator<Item = &'a Entry> {
    entries.iter().filter(move |r| r.group == group)
}

#[derive(Default)]
enum HoverState {
    #[default]
    Untracked,
    Inside,
    Leaving(f64),
}

#[derive(Default)]
pub struct NavigationMenu {
    source: Option<MenuSource>,
    hovered_trigger: Option<MenuSource>,
    hover: HoverState,
}

impl NavigationMenu {
    pub fn is_open(&self, source: MenuSource) -> bool {
        self.source == Some(source)
    }
    pub fn close(&mut self) {
        self.source = None;
        self.hover = HoverState::Untracked;
    }

    /// Open on pointer entry, so dismissing with Escape works even over the trigger.
    pub fn trigger(&mut self, source: MenuSource, response: &Response) -> bool {
        let entered = response.hovered() && self.hovered_trigger != Some(source);
        if response.hovered() {
            self.hovered_trigger = Some(source);
        } else if self.hovered_trigger == Some(source) {
            self.hovered_trigger = None;
        }
        if response.clicked() && !entered && self.source == Some(source) {
            self.close();
        } else if entered || response.clicked() {
            self.source = Some(source);
            self.hover = HoverState::Untracked;
            return true;
        }
        false
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        entries: &[Entry],
        active: Option<&str>,
    ) -> Option<Entry> {
        let source = self.source?;
        let anchor = ctx.read_response(source.id())?;
        let alignment = match source {
            MenuSource::All => RectAlign::BOTTOM_START,
            MenuSource::Group(_) => RectAlign::RIGHT_START,
        };
        let mut selected = None;
        let mut child_rect = None;
        let popup = Popup::menu(&anchor)
            .id(egui::Id::new(("function-menu", source.id())))
            .open(true)
            .align(alignment)
            .gap(0.)
            .style(|s: &mut egui::Style| {
                egui::containers::menu::menu_style(s);
                s.visuals.widgets.hovered.weak_bg_fill = theme::PALE;
                s.visuals.widgets.open.weak_bg_fill = theme::PALE;
                s.visuals.widgets.open.fg_stroke.color = theme::NAVY;
            })
            .close_behavior(egui::PopupCloseBehavior::IgnoreClicks)
            .show(|ui| match source {
                MenuSource::All => {
                    ui.set_width(146.);
                    for &group in GROUPS {
                        if group_resources(entries, group).next().is_none() {
                            continue;
                        }
                        let (_, child) =
                            SubMenuButton::from_button(egui::Button::new(group).right_text("›"))
                                .ui(ui, |ui| resource_list(ui, entries, group, active));
                        if let Some(child) = child {
                            child_rect = Some(child.response.rect);
                            selected = child.inner;
                        }
                    }
                }
                MenuSource::Group(group) => {
                    selected = resource_list(ui, entries, group, active);
                }
            })?;
        let inside = ctx.pointer_hover_pos().is_some_and(|pos| {
            anchor.rect.contains(pos)
                || popup.response.rect.contains(pos)
                || child_rect.is_some_and(|rect| rect.contains(pos))
        });
        let now = ctx.input(|i| i.time);
        let grace = Duration::from_millis(220);
        let left_menu = match (&self.hover, inside) {
            (_, true) => {
                self.hover = HoverState::Inside;
                false
            }
            (HoverState::Inside, false) => {
                self.hover = HoverState::Leaving(now);
                ctx.request_repaint_after(grace);
                false
            }
            (HoverState::Leaving(start), false) => {
                let remaining =
                    grace.saturating_sub(Duration::from_secs_f64((now - start).max(0.)));
                if !remaining.is_zero() {
                    ctx.request_repaint_after(remaining);
                }
                remaining.is_zero()
            }
            (HoverState::Untracked, false) => false,
        };
        if selected.is_some()
            || popup.response.should_close()
            || left_menu
            || (!inside && ctx.input(|i| i.pointer.any_click()))
        {
            self.close();
            ctx.request_repaint();
        }
        selected
    }
}

fn resource_list(
    ui: &mut Ui,
    entries: &[Entry],
    group: &'static str,
    active: Option<&str>,
) -> Option<Entry> {
    ui.set_width(165.);
    let mut selected = None;
    egui::ScrollArea::vertical()
        .max_height((ui.ctx().screen_rect().height() - 32.).min(420.))
        .show(ui, |ui| {
            ui.with_layout(egui::Layout::top_down_justified(egui::Align::Min), |ui| {
                for r in group_resources(entries, group) {
                    let button = egui::Button::new(&r.title);
                    let button = if active == Some(r.key.as_str()) {
                        button.fill(theme::PALE)
                    } else {
                        button
                    };
                    if ui.add(button).clicked() {
                        selected = Some(r.clone());
                    }
                }
            });
        });
    selected
}
