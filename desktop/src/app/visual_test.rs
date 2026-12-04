use super::*;
use crate::test_server::Fixture;
use eframe::{
    App,
    egui::{self, Event, ViewportCommand},
};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
use winit::platform::windows::EventLoopBuilderExtWindows;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Login,
    EmptyPassword,
    RequiredHint,
    ResumeLogin,
    Password,
    Submit,
    SigningIn,
    Resize,
    ReleaseDivider,
    Fold,
    Menu,
    Collapsed,
    RailMenu,
    RestorePanel,
    Groups,
    HoverGroup,
    SwitchGroup,
    ChooseOrders,
    Workspace,
    Editor,
    LockedSource,
    ReturnedToList,
    DragColumn,
    EndColumnDrag,
    SortColumn,
    FilterMenu,
    TypeFilter,
    Filtered,
    RowMenu,
    Locked,
    Unlock,
    SubmitWrongPassword,
    Retry,
    Dismissed,
    SubmitUnlock,
    Restored,
    Search,
    OpeningResult,
    Account,
    SigningOut,
}

struct Capture {
    app: Desktop,
    sidebar: Option<egui::Rect>,
    column_edge: f32,
    output: PathBuf,
    step: Step,
    frames: usize,
    deadline: Instant,
    events: Vec<Event>,
}
impl Capture {
    fn enter(&mut self, next: Step) {
        self.step = next;
        self.frames = 0;
    }
    fn click(&mut self, pos: egui::Pos2) {
        self.events.push(Event::PointerMoved(pos));
        self.pointer_button(pos, true);
        self.pointer_button(pos, false);
    }
    fn pointer_button(&mut self, pos: egui::Pos2, pressed: bool) {
        self.events.push(Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
    }
    fn click_widget(&mut self, ctx: &egui::Context, id: egui::Id) {
        self.click(
            ctx.read_response(id)
                .expect("widget is displayed")
                .rect
                .center(),
        );
    }
    fn key(&mut self, key: egui::Key) {
        for pressed in [true, false] {
            self.events.push(Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            });
        }
    }
    fn type_into(&mut self, ctx: &egui::Context, field: &str, value: &str) {
        ctx.memory_mut(|m| m.request_focus(egui::Id::new(field)));
        self.events.push(Event::Text(value.into()));
    }
    fn text_pos(ctx: &egui::Context, layer: egui::LayerId, value: &str) -> Option<egui::Pos2> {
        ctx.graphics(|g| {
            g.get(layer)?.all_entries().find_map(|entry| {
                if let egui::Shape::Text(t) = &entry.shape
                    && t.galley.text() == value
                {
                    Some(t.visual_bounding_rect().center())
                } else {
                    None
                }
            })
        })
    }
    fn hover_widget(&mut self, ctx: &egui::Context, id: egui::Id) {
        self.events.push(Event::PointerMoved(
            ctx.read_response(id).unwrap().rect.center(),
        ));
    }
    fn menu_text(ctx: &egui::Context, text: &str) -> Option<(egui::Rect, egui::Pos2)> {
        let layers = ctx.memory(|m| {
            m.layer_ids()
                .filter(|l| l.order == egui::Order::Foreground)
                .collect::<Vec<_>>()
        });
        layers.into_iter().find_map(|l| {
            Some((
                ctx.memory(|m| m.area_rect(l.id))?,
                Self::text_pos(ctx, l, text)?,
            ))
        })
    }
    fn image(&mut self, ctx: &egui::Context, img: &egui::ColorImage) {
        let filename = match self.step {
            Step::Login => "login",
            Step::RequiredHint => "required-fields",
            Step::Menu => "function-menu",
            Step::RailMenu => "rail-submenu",
            Step::Collapsed => "information-collapsed",
            Step::Locked => "locked",
            Step::Unlock => "unlock",
            Step::Workspace => "workspace",
            Step::Editor => "record-editor",
            Step::FilterMenu => "table-menu",
            Step::Search => "search",
            Step::Account => "account-menu",
            _ => panic!("unexpected capture"),
        };
        let bytes: Vec<_> = img.pixels.iter().flat_map(|p| p.to_array()).collect();
        image::save_buffer(
            self.output.join(format!("{filename}.png")),
            &bytes,
            img.width() as u32,
            img.height() as u32,
            image::ColorType::Rgba8,
        )
        .unwrap();
        match self.step {
            Step::Login => {
                assert!(ctx.read_response(egui::Id::new("menu-search")).is_none());
                self.type_into(ctx, "login-email", "operator@example.test");
                self.enter(Step::EmptyPassword);
            }
            Step::RequiredHint => {
                assert!(Self::menu_text(ctx, "请填写必填项：登录密码").is_some());
                let (_, ok) = Self::menu_text(ctx, "确定").unwrap();
                self.click(ok);
                self.enter(Step::ResumeLogin);
            }
            Step::Collapsed => {
                let grip = ctx.read_response("information-toggle".into()).unwrap().rect;
                assert!((grip.left() - crate::ui::chrome::RAIL).abs() < 1.);
                self.hover_widget(ctx, egui::Id::new(("nav-group", "业务协作")));
                self.enter(Step::RailMenu);
            }
            Step::RailMenu => {
                let trigger = ctx
                    .read_response(egui::Id::new(("nav-group", "业务协作")))
                    .unwrap();
                let (child, _) = Self::menu_text(ctx, "工单管理").unwrap();
                assert!(child.left_top().distance(trigger.rect.right_top()) < 2.);
                assert!(Self::menu_text(ctx, "组织权限").is_none());
                self.events.push(Event::PointerMoved(
                    ctx.screen_rect().right_bottom() - egui::vec2(40., 80.),
                ));
                self.enter(Step::RestorePanel);
            }
            Step::Menu => {
                let panel = egui::containers::panel::PanelState::load(ctx, "information".into())
                    .unwrap()
                    .rect;
                assert_eq!(Some(panel), self.sidebar);
                let (root, parent) = Self::menu_text(ctx, "业务协作").unwrap();
                let (child, order) = Self::menu_text(ctx, "工单管理").unwrap();
                let button = ctx
                    .read_response("function-menu-toggle".into())
                    .unwrap()
                    .rect;
                assert!(root.left_top().distance(button.left_bottom()) < 2.);
                assert!(
                    (child.left() - root.right()).abs() < 5.,
                    "{root:?} {child:?}"
                );
                assert!((order.y - parent.y).abs() < 4., "{order:?} {parent:?}");
                self.events.push(Event::PointerMoved(order));
                self.enter(Step::ChooseOrders);
            }
            Step::Workspace => {
                assert_eq!(
                    self.app.tabs[self.app.active.unwrap()].resource.key,
                    "work-orders"
                );
                self.click(Self::text_pos(ctx, egui::LayerId::background(), "新建工单").unwrap());
                self.enter(Step::Editor);
            }
            Step::Editor => {
                assert!(self.app.tabs[self.app.active.unwrap()].writing());
                assert!(Self::text_pos(ctx, egui::LayerId::background(), "记录列表").is_none());
                self.click(
                    Self::text_pos(ctx, egui::LayerId::background(), "410301-工单管理").unwrap(),
                );
                self.enter(Step::LockedSource);
            }
            Step::FilterMenu => {
                assert!(Self::menu_text(ctx, "导出全部查询结果到 Excel…").is_some());
                self.click_widget(
                    ctx,
                    egui::Id::new(("work-orders", "sort", 3usize)).with("filter-input"),
                );
                self.enter(Step::TypeFilter);
            }
            Step::Locked => {
                assert!(ctx.read_response("menu-search".into()).is_none());
                let lock = ctx.read_response("open-unlock".into()).unwrap();
                assert!(lock.rect.center().distance(ctx.screen_rect().center()) < 1.);
                self.click(lock.rect.center());
                self.enter(Step::Unlock);
            }
            Step::Unlock => {
                assert!(ctx.read_response("account-menu".into()).is_none());
                self.type_into(ctx, "unlock-password", "wrong");
                self.enter(Step::SubmitWrongPassword);
            }
            Step::Search => {
                assert!(Self::menu_text(ctx, "410101-运行概览").is_some());
                self.key(egui::Key::Enter);
                self.enter(Step::OpeningResult);
            }
            Step::Account => {
                let popup = ctx
                    .memory(|m| m.area_rect(egui::Id::new("account-actions")))
                    .unwrap();
                self.click(egui::pos2(popup.center().x, popup.bottom() - 14.));
                self.enter(Step::SigningOut);
            }
            _ => unreachable!(),
        }
    }
}
impl App for Capture {
    fn raw_input_hook(&mut self, _: &egui::Context, raw: &mut egui::RawInput) {
        raw.events.append(&mut self.events);
    }
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        assert!(
            Instant::now() < self.deadline,
            "native interaction timed out on {:?}",
            self.step
        );
        self.app.update(ctx, frame);
        let image = ctx.input(|i| {
            i.events.iter().find_map(|e| {
                if let Event::Screenshot { image, .. } = e {
                    Some(image.clone())
                } else {
                    None
                }
            })
        });
        let image_received = image.is_some();
        if let Some(img) = image {
            self.image(ctx, &img);
        }
        // Consume one interaction per painted frame so focus and hit testing match native input.
        if image_received {
            ctx.request_repaint();
            return;
        }
        match self.step {
            Step::EmptyPassword => {
                let login = Self::text_pos(ctx, egui::LayerId::background(), "登录").unwrap();
                self.click(login);
                self.enter(Step::RequiredHint);
            }
            Step::ResumeLogin if Self::menu_text(ctx, "提示").is_none() => {
                self.click_widget(ctx, "login-password".into());
                self.enter(Step::Password);
            }
            Step::Password => {
                self.type_into(ctx, "login-password", "fixture");
                self.enter(Step::Submit);
            }
            Step::Submit => {
                self.key(egui::Key::Enter);
                self.enter(Step::SigningIn);
            }
            Step::SigningIn if self.app.identity.is_some() => {
                assert!(self.app.active.is_none() && self.app.tabs.is_empty());
                let bar = ctx.read_response("information-resize".into()).unwrap().rect;
                let start = bar.center_top() + egui::vec2(0., 32.);
                self.events.push(Event::PointerMoved(start));
                self.pointer_button(start, true);
                self.enter(Step::Resize);
            }
            Step::Resize => {
                let bar = ctx.read_response("information-resize".into()).unwrap().rect;
                self.events.push(Event::PointerMoved(
                    bar.center_top() + egui::vec2(-30., 32.),
                ));
                self.enter(Step::ReleaseDivider);
            }
            Step::ReleaseDivider => {
                let pointer = ctx.pointer_hover_pos().unwrap();
                self.pointer_button(pointer, false);
                self.enter(Step::Fold);
            }
            Step::Fold => {
                assert!(self.app.information_width.is_some());
                self.sidebar = Some(
                    egui::containers::panel::PanelState::load(ctx, "information".into())
                        .unwrap()
                        .rect,
                );
                let grip = ctx.read_response("information-toggle".into()).unwrap().rect;
                let panel = self.sidebar.unwrap();
                assert!(
                    (grip.center().y - panel.center().y).abs() < 1.
                        && (grip.left() - panel.right()).abs() < 1.
                );
                self.click(grip.center());
                self.enter(Step::Collapsed);
            }
            Step::RestorePanel if Self::menu_text(ctx, "工单管理").is_none() => {
                self.click_widget(ctx, "information-toggle".into());
                self.enter(Step::Groups);
            }
            Step::Groups if !self.app.information_collapsed => {
                self.hover_widget(ctx, "function-menu-toggle".into());
                self.enter(Step::HoverGroup);
            }
            Step::HoverGroup => {
                if let Some((_, pos)) = Self::menu_text(ctx, "组织权限") {
                    self.events.push(Event::PointerMoved(pos));
                    self.enter(Step::SwitchGroup);
                }
            }
            Step::SwitchGroup if Self::menu_text(ctx, "用户管理").is_some() => {
                if let Some((_, pos)) = Self::menu_text(ctx, "业务协作") {
                    self.events.push(Event::PointerMoved(pos));
                    self.enter(Step::Menu);
                }
            }
            Step::ChooseOrders => {
                if let Some((_, pos)) = Self::menu_text(ctx, "工单管理") {
                    self.frames += 1;
                    if self.frames >= 12 {
                        self.click(pos);
                        self.enter(Step::Workspace);
                    }
                }
            }
            Step::LockedSource => {
                assert_eq!(
                    self.app.tabs[self.app.active.unwrap()].editor_title(),
                    Some("新建工单")
                );
                self.click(Self::text_pos(ctx, egui::LayerId::background(), "取消").unwrap());
                self.enter(Step::ReturnedToList);
            }
            Step::ReturnedToList
                if self.app.tabs[self.app.active.unwrap()]
                    .editor_title()
                    .is_none() =>
            {
                if let Some(edge) =
                    ctx.read_response(egui::Id::new(("work-orders", "column-width", 0usize)))
                {
                    let edge = edge.rect.center();
                    self.column_edge = edge.x;
                    self.events.push(Event::PointerMoved(edge));
                    self.pointer_button(edge, true);
                    self.enter(Step::DragColumn);
                }
            }
            Step::DragColumn => {
                let edge = ctx
                    .read_response(egui::Id::new(("work-orders", "column-width", 0usize)))
                    .unwrap()
                    .rect
                    .center();
                self.events
                    .push(Event::PointerMoved(edge + egui::vec2(42., 0.)));
                self.enter(Step::EndColumnDrag);
            }
            Step::EndColumnDrag => {
                self.pointer_button(ctx.pointer_hover_pos().unwrap(), false);
                self.enter(Step::SortColumn);
            }
            Step::SortColumn => {
                let edge = ctx
                    .read_response(egui::Id::new(("work-orders", "column-width", 0usize)))
                    .unwrap()
                    .rect
                    .center();
                assert!(
                    (edge.x - self.column_edge - 42.).abs() < 2.,
                    "column started at {}, ended at {}",
                    self.column_edge,
                    edge.x
                );
                self.click_widget(ctx, egui::Id::new(("work-orders", "sort", 3usize)));
                self.enter(Step::FilterMenu);
            }
            Step::FilterMenu
                if Self::text_pos(ctx, egui::LayerId::background(), "状态 ▲").is_some()
                    && Self::menu_text(ctx, "筛选 · 状态").is_none() =>
            {
                let pos = ctx
                    .read_response(egui::Id::new(("work-orders", "sort", 3usize)))
                    .unwrap()
                    .rect
                    .center();
                self.events.push(Event::PointerMoved(pos));
                for pressed in [true, false] {
                    self.events.push(Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Secondary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    });
                }
            }
            Step::TypeFilter => {
                self.events.push(Event::Text("处理中".into()));
                self.key(egui::Key::Enter);
                self.enter(Step::Filtered);
            }
            Step::Filtered
                if Self::text_pos(ctx, egui::LayerId::background(), "共 2 条").is_some() =>
            {
                let rect = ctx
                    .read_response(egui::Id::new(("work-orders", "sort", 3usize)))
                    .unwrap()
                    .rect;
                let pos = rect.center_bottom() + egui::vec2(0., 16.);
                self.events.push(Event::PointerMoved(pos));
                for pressed in [true, false] {
                    self.events.push(Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Secondary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    });
                }
                self.enter(Step::RowMenu);
            }
            Step::RowMenu if Self::menu_text(ctx, "导出全部查询结果到 Excel…").is_some() =>
            {
                assert!(Self::menu_text(ctx, "筛选 · 状态").is_none());
                self.key(egui::Key::Escape);
                self.click_widget(ctx, egui::Id::new(("toolbar-action", "锁屏")));
                self.enter(Step::Locked);
            }
            Step::SubmitWrongPassword => {
                self.key(egui::Key::Enter);
                self.enter(Step::Retry);
            }
            Step::Retry if Self::menu_text(ctx, "全局流水号").is_some() => {
                if let Some((_, confirm)) = Self::menu_text(ctx, "确定") {
                    self.click(confirm);
                    self.enter(Step::Dismissed);
                }
            }
            Step::Dismissed if ctx.memory(|m| m.top_modal_layer().is_none()) => {
                assert_eq!(self.app.lock.page, LockPage::Password);
                if Self::text_pos(ctx, egui::LayerId::background(), "退出当前会话并重新登录")
                    .is_some()
                {
                    self.type_into(ctx, "unlock-password", "fixture");
                    self.enter(Step::SubmitUnlock);
                }
            }
            Step::SubmitUnlock => {
                self.key(egui::Key::Enter);
                self.enter(Step::Restored);
            }
            Step::Restored
                if self.app.lock.page == LockPage::Open
                    && ctx.read_response("menu-search".into()).is_some() =>
            {
                assert_eq!(
                    self.app.tabs[self.app.active.unwrap()].resource.key,
                    "work-orders"
                );
                assert_eq!(self.app.tabs.len(), 1);
                self.type_into(ctx, "menu-search", "410101");
                self.enter(Step::Search);
            }
            Step::OpeningResult
                if self.app.tabs[self.app.active.unwrap()].resource.key == "dashboard" =>
            {
                self.click_widget(ctx, "account-menu".into());
                self.enter(Step::Account);
            }
            _ => {}
        }
        if self.step == Step::SigningOut && self.app.identity.is_none() {
            assert!(self.app.tabs.is_empty());
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }
        let ready = match self.step {
            Step::Login => self.app.connection.configured == Some(true),
            Step::RequiredHint => Self::menu_text(ctx, "提示").is_some(),
            Step::Search => true,
            Step::Editor => Self::text_pos(
                ctx,
                egui::LayerId::background(),
                "410301-工单管理（新建工单）",
            )
            .is_some(),
            Step::FilterMenu => Self::menu_text(ctx, "筛选 · 状态").is_some(),
            Step::Collapsed => self.app.information_collapsed,
            Step::Menu | Step::RailMenu => Self::menu_text(ctx, "工单管理").is_some(),
            Step::Locked => self.app.lock.page == LockPage::Curtain,
            Step::Unlock => self.app.lock.page == LockPage::Password,
            Step::Workspace => {
                Self::menu_text(ctx, "工单管理").is_none()
                    && self
                        .app
                        .active
                        .and_then(|i| self.app.tabs.get(i))
                        .is_some_and(|tab| tab.resource.key == "work-orders" && tab.has_records())
            }
            Step::Account => egui::Popup::is_id_open(ctx, egui::Id::new("account-actions")),
            _ => false,
        };
        if ready {
            self.frames += 1;
            if self.frames == 6 {
                ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
            }
        }
        ctx.request_repaint_after(Duration::from_millis(35));
    }
}

#[test]
#[ignore = "exercises menu search and avatar sign-out on a native Windows GPU"]
fn native_workspace_renders() {
    let fixture = Fixture::start();

    let output = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/ui-check");
    std::fs::create_dir_all(&output).unwrap();
    let config_path = output.join("fixture-client.json");
    std::fs::write(
        &config_path,
        serde_json::json!({"server_url":fixture.address}).to_string(),
    )
    .unwrap();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280., 660.])
            .with_clamp_size_to_monitor_size(false),
        event_loop_builder: Some(Box::new(|b| {
            b.with_any_thread(true);
        })),
        ..Default::default()
    };
    eframe::run_native(
        "综合管理工作台",
        options,
        Box::new(move |cc| {
            Ok(Box::new(Capture {
                app: Desktop::from_config(&cc.egui_ctx, config_path)?,
                sidebar: None,
                column_edge: 0.,
                output,
                step: Step::Login,
                frames: 0,
                deadline: Instant::now() + Duration::from_secs(32),
                events: vec![],
            }))
        }),
    )
    .unwrap();
    let requests = fixture.requests.lock().unwrap();
    assert_eq!(
        requests
            .iter()
            .filter(|(_, path, _)| path.ends_with("/auth/login"))
            .count(),
        1
    );
    let auth_bodies: Vec<_> = requests
        .iter()
        .filter(|(_, p, _)| p == "/api/auth/reauth")
        .map(|(_, _, body)| {
            serde_json::from_str::<serde_json::Value>(body).unwrap()["password"].clone()
        })
        .collect();
    assert_eq!(auth_bodies, ["wrong", "fixture"]);
    assert!(
        requests
            .iter()
            .any(|(_, path, body)| path.ends_with("/auth/login")
                && body.contains("operator@example.test")
                && body.contains("fixture"))
    );
    drop(requests);
    assert!(
        fixture
            .requests
            .lock()
            .unwrap()
            .iter()
            .any(|(_, path, _)| path.ends_with("/auth/logout"))
    );
}
