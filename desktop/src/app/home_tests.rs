use super::*;
use crate::test_server::Fixture;
use egui::{Context, Event, Key, Modifiers, Pos2};
use std::time::{Duration, Instant};

struct Window {
    ctx: Context,
    app: Desktop,
    output: egui::FullOutput,
    width: f32,
}

impl Window {
    fn login(path: &std::path::Path) -> Self {
        let ctx = Context::default();
        let app = Desktop::from_config(&ctx, path.to_owned()).unwrap();
        let mut w = Self {
            ctx,
            app,
            output: Default::default(),
            width: 1080.,
        };
        w.wait(|w| w.app.connection.configured == Some(true));
        for (id, value) in [
            ("login-email", "operator@example.test"),
            ("login-password", "fixture"),
        ] {
            w.ctx.memory_mut(|m| m.request_focus(id.into()));
            w.frame(vec![Event::Text(value.into())]);
        }
        w.key(Key::Enter);
        w.wait(|w| w.pos("设置常用交易").is_some() && w.app.identity.is_some());
        w
    }
    fn wait(&mut self, ready: impl Fn(&Self) -> bool) {
        let until = Instant::now() + Duration::from_secs(7);
        loop {
            self.frame(vec![]);
            if ready(self) {
                return;
            }
            assert!(
                Instant::now() < until,
                "timed out waiting for desktop state"
            );
            std::thread::sleep(Duration::from_millis(8));
        }
    }
    fn key(&mut self, key: Key) {
        self.frame(
            [true, false]
                .map(|pressed| Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                })
                .to_vec(),
        );
    }
    fn frame(&mut self, events: Vec<Event>) {
        self.output = self.ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    Pos2::ZERO,
                    egui::vec2(self.width, 760.),
                )),
                events,
                ..Default::default()
            },
            |ctx| self.app.render(ctx),
        );
    }
    fn pos(&self, label: &str) -> Option<Pos2> {
        self.output
            .shapes
            .iter()
            .rev()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == label => {
                    Some(t.visual_bounding_rect().center())
                }
                _ => None,
            })
    }
    fn click(&mut self, label: &str) {
        self.wait(|w| w.pos(label).is_some());
        let pos = self.pos(label).unwrap();
        self.click_at(pos);
    }

    fn toggle_sidebar(&mut self) {
        let grip = self.ctx.read_response("information-toggle".into()).unwrap();
        self.click_at(grip.rect.center());
    }

    fn click_at(&mut self, pos: Pos2) {
        self.frame(vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            self.frame(vec![Event::PointerButton {
                pos,
                pressed,
                button: egui::PointerButton::Primary,
                modifiers: Modifiers::NONE,
            }]);
        }
        self.frame(vec![]);
    }
}

#[test]
fn fixed_home_saves_personal_transactions_and_search_fits_its_anchor() {
    let fixture = Fixture::start();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("client.json");
    std::fs::write(
        &path,
        serde_json::json!({"server_url":fixture.address}).to_string(),
    )
    .unwrap();
    let mut w = Window::login(&path);
    assert!(w.app.active.is_none() && w.app.tabs.is_empty());
    w.wait(|w| w.pos("410201-用户管理").is_some());
    w.click("设置常用交易");
    w.click("＋ 410101-运行概览");
    for _ in 0..8 {
        w.click("上移");
    }
    w.click("保存");
    w.wait(|w| w.pos("410101-运行概览").is_some() && w.pos("保存").is_none());
    drop(w);
    let mut w = Window::login(&path);
    w.wait(|w| w.pos("410101-运行概览").is_some());
    assert!(w.pos("410101-运行概览").unwrap().x < w.pos("410201-用户管理").unwrap().x);
    w.click("410101-运行概览");
    assert_eq!(w.app.active, Some(0));
    assert!(w.pos("设置常用交易").is_none());
    w.click("首页");
    assert!(w.app.active.is_none());
    // The single business tab can be closed while home remains pinned.
    w.app.close(0);
    assert!(w.app.tabs.is_empty() && w.app.active.is_none());
    for width in [900., 1500.] {
        w.width = width;
        w.ctx.memory_mut(|m| m.request_focus("menu-search".into()));
        w.frame(vec![Event::Text("410201".into())]);
        w.frame(vec![]);
        let popup = w
            .ctx
            .memory(|m| m.area_rect("menu-search-results"))
            .unwrap();
        let anchor = w.ctx.read_response("menu-search".into()).unwrap().rect;
        assert!(
            popup.width() < anchor.width() + 80. && popup.width() >= anchor.width(),
            "window {width}, popup {popup:?}, input {anchor:?}"
        );
        w.key(Key::Enter);
        w.wait(|w| w.app.active.is_some());
        w.app.close(0);
        assert!(w.app.active.is_none());
    }
}

#[test]
fn sidebar_reopens_for_the_same_account() {
    let fixture = Fixture::start();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("client.json");
    std::fs::write(
        &path,
        serde_json::json!({"server_url":fixture.address}).to_string(),
    )
    .unwrap();
    let mut first = Window::login(&path);
    let file = sidebar::path(
        &first.app.connection.address,
        first.app.identity.as_ref().unwrap(),
    )
    .unwrap();
    // The fixture is bound to a random local port. Never modify an existing preference.
    assert!(!file.exists());
    first.toggle_sidebar();
    assert!(first.app.information_collapsed);
    drop(first);
    let mut next = Window::login(&path);
    assert!(next.app.information_collapsed);
    next.toggle_sidebar();
    assert!(!next.app.information_collapsed);
    drop(next);
    assert!(!Window::login(&path).app.information_collapsed);
    std::fs::remove_file(file).unwrap();
}
