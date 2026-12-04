use super::*;
use crate::reference::Kind;
use egui::{Event, Key, Modifiers, Pos2};
use std::time::{Duration, Instant};

struct Window {
    app: Studio,
    ctx: egui::Context,
    time: f64,
    frame: egui::FullOutput,
}
impl Window {
    fn draw(&mut self, events: Vec<Event>) {
        self.time += 0.025;
        self.frame = self.ctx.run(
            egui::RawInput {
                time: Some(self.time),
                screen_rect: Some(egui::Rect::from_min_size(
                    Pos2::ZERO,
                    egui::vec2(1080., 730.),
                )),
                events,
                ..Default::default()
            },
            |ctx| self.app.render(ctx),
        );
    }
    fn key(&mut self, key: Key) {
        self.draw(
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
    fn click(&mut self, pos: Pos2) {
        self.draw(vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            self.draw(vec![Event::PointerButton {
                pos,
                pressed,
                button: egui::PointerButton::Primary,
                modifiers: Modifiers::NONE,
            }]);
        }
    }
    fn text(&self, label: &str) -> Option<Pos2> {
        self.frame.shapes.iter().rev().find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                Some(t.visual_bounding_rect().center())
            }
            _ => None,
        })
    }
}

#[test]
fn double_click_and_enter_write_selected_references_to_new_page_only() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut app = fixture(tmp.path())?;
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    app.probe = crate::probe::Probe::new(
        format!("http://{}", server.server_addr()),
        "sample-key".into(),
    );
    let original = app.doc.pages.clone();
    let ctx = egui::Context::default();
    crate::style::install(&ctx);
    let mut w = Window {
        app,
        ctx,
        time: 0.,
        frame: Default::default(),
    };
    for _ in 0..4 {
        w.draw(vec![]);
    }
    assert!(w.app.mode == Mode::Home && w.app.tabs.is_empty());
    let card = w.text("页面设计").expect("home card");
    w.click(card);
    assert!(w.app.mode == Mode::Home);
    w.click(card);
    w.draw(vec![]);
    assert!(w.app.mode == Mode::Pages && w.app.tabs == [Mode::Pages]);
    w.click(w.text("页面目录").expect("directory"));
    for _ in 0..4 {
        w.draw(vec![]);
    }
    w.draw(vec![Event::Text("客户档案".into())]);
    w.key(Key::Enter);
    w.draw(vec![]);
    assert!(w.app.directory.is_none() && w.app.selected == 0);
    w.click(w.text("＋ 新建").expect("directory new page button"));
    w.draw(vec![]);
    let index = w.app.selected;
    assert_eq!(index, original.len());
    for _ in 0..4 {
        w.draw(vec![]);
    }
    let position = w
        .ctx
        .read_response(Kind::Permission.input_id())
        .unwrap()
        .rect
        .center();
    w.click(position);
    w.click(position);
    for _ in 0..3 {
        w.draw(vec![]);
    }
    assert!(
        w.app.picker.is_some(),
        "double click opens the permission directory"
    );
    w.draw(vec![Event::Text("客户".into())]);
    w.key(Key::ArrowDown);
    w.key(Key::Enter);
    w.draw(vec![]);
    assert_eq!(w.app.doc.pages[index].permission, "customer:create");
    let docs = std::thread::spawn(move || {
        let request = server
            .recv_timeout(Duration::from_secs(5))
            .unwrap()
            .unwrap();
        assert_eq!(request.url(), "/api-docs/openapi.json");
        assert!(
            request
                .headers()
                .iter()
                .any(|h| h.field.equiv("Authorization") && h.value.as_str() == "Bearer sample-key")
        );
        let document = serde_json::json!({"paths":{
            "/api/admin/customers":{"get":{"summary":"客户列表","tags":["客户"]}},
            "/api/admin/customers/{id}":{"get":{"summary":"客户详情"}},
            "/api/admin/write":{"post":{"summary":"客户新增"}},
            "/download/outside":{"get":{"summary":"客户文件"}}
        }});
        request
            .respond(tiny_http::Response::from_string(document.to_string()))
            .unwrap();
    });
    w.ctx
        .memory_mut(|m| m.request_focus(Kind::Endpoint.input_id()));
    w.key(Key::Enter);
    let until = Instant::now() + Duration::from_secs(6);
    while w.text("客户列表").is_none() {
        assert!(Instant::now() < until, "GET endpoint list did not open");
        std::thread::sleep(Duration::from_millis(8));
        w.draw(vec![]);
    }
    docs.join().unwrap();
    assert!(
        w.text("客户详情").is_none()
            && w.text("客户新增").is_none()
            && w.text("客户文件").is_none()
    );
    w.draw(vec![Event::Text("客户列表".into())]);
    w.click(w.text("admin/customers").expect("matching GET path"));
    w.draw(vec![]);
    assert_eq!(w.app.doc.pages[index].endpoint, "admin/customers");
    assert_eq!(&w.app.doc.pages[..index], original.as_slice());
    w.ctx
        .memory_mut(|m| m.request_focus(Kind::Permission.input_id()));
    w.key(Key::Enter);
    for _ in 0..3 {
        w.draw(vec![]);
    }
    w.draw(vec![Event::Text("delete".into())]);
    assert!(
        w.text("customer:delete").is_some(),
        "new text replaces the existing filter"
    );
    w.key(Key::Escape);
    w.draw(vec![]);
    assert!(w.app.picker.is_none());
    assert_eq!(w.app.doc.pages[index].permission, "customer:create");
    Ok(())
}

#[test]
fn preview_handles_and_tab_lifecycle_preserve_the_page_draft() -> Result<()> {
    use desktop_schema::layout::{Form, Region};
    let tmp = tempfile::tempdir()?;
    let app = fixture(tmp.path())?;
    let ctx = egui::Context::default();
    crate::style::install(&ctx);
    let mut w = Window {
        app,
        ctx,
        time: 0.,
        frame: Default::default(),
    };
    w.app.open_tab(Mode::Pages);
    w.app.pane = Pane::Preview;
    for _ in 0..4 {
        w.draw(vec![]);
    }
    assert_eq!(
        w.app.doc, w.app.baseline,
        "opening the preview must not edit the draft"
    );
    let drag = |w: &mut Window, region: Region, delta: egui::Vec2| {
        for _ in 0..4 {
            w.draw(vec![]);
        }
        let pos = w
            .ctx
            .read_response(egui::Id::new(("preview-handle", region, 0usize)))
            .expect("handle")
            .rect
            .center();
        let press = |pos, pressed| Event::PointerButton {
            pos,
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: Modifiers::NONE,
        };
        w.draw(vec![Event::PointerMoved(pos), press(pos, true)]);
        w.draw(vec![Event::PointerMoved(pos + delta)]);
        w.draw(vec![press(pos + delta, false)]);
        w.draw(vec![]);
    };
    drag(&mut w, Region::Inputs(Form::Query), egui::vec2(45., 22.));
    let layout = &w.app.doc.pages[0].fields[0].layout;
    assert!(
        layout.query.width.is_some_and(|x| x > 210) && layout.query.height.is_some_and(|h| h > 35)
    );
    assert_eq!(layout.edit, Default::default());
    w.click(w.text("结果表格").unwrap());
    drag(&mut w, Region::Columns, egui::vec2(-70., 0.));
    assert!(w.app.doc.pages[0].fields[0].layout.column_width.is_some());
    w.click(w.text("向右移").unwrap());
    assert_eq!(Region::Columns.indices(&w.app.doc.pages[0].fields), [1, 0]);
    let edited = w.app.doc.clone();
    w.click(w.text("×").unwrap());
    assert!(w.app.mode == Mode::Home && w.app.tabs.is_empty());
    for mode in [Mode::Permissions, Mode::Pages, Mode::Permissions] {
        w.app.open_tab(mode);
    }
    assert!(w.app.tabs == [Mode::Permissions, Mode::Pages] && w.app.mode == Mode::Permissions);
    assert_eq!(w.app.doc, edited);
    Ok(())
}

#[test]
fn field_list_checkbox_updates_preview_and_restores_custom_parameter_after_reload() -> Result<()> {
    use desktop_schema::layout::{Form, Region};
    let tmp = tempfile::tempdir()?;
    let mut app = fixture(tmp.path())?;
    app.open_tab(Mode::Pages);
    app.pane = Pane::Fields;
    let page = &mut app.doc.pages[0];
    page.fields[0].query = "by_name".into();
    page.fields[0].query_required = true;
    page.fields[1].query = "active".into();
    page.fields.push(Field {
        key: "account.active".into(),
        label: "账户状态".into(),
        column: true,
        ..Default::default()
    });
    let ctx = egui::Context::default();
    crate::style::install(&ctx);
    let mut w = Window {
        app,
        ctx,
        time: 0.,
        frame: Default::default(),
    };
    for _ in 0..4 {
        w.draw(vec![]);
    }
    let click_checkbox = |w: &mut Window, index: usize| {
        let pos = w
            .frame
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(t) if t.galley.text() == "查询条件" => {
                    Some(t.visual_bounding_rect().center())
                }
                _ => None,
            })
            .nth(index)
            .expect("visible checkbox on the collapsed field");
        w.click(pos);
        w.draw(vec![]);
    };
    click_checkbox(&mut w, 0);
    let page = &w.app.doc.pages[0];
    let fields = &page.fields;
    assert_eq!(Region::Inputs(Form::Query).indices(fields), [1]);
    assert!(!fields[0].query_required && fields[0].column && fields[0].edit);
    w.app.doc.pages[0] = serde_json::from_slice(&serde_json::to_vec(page)?)?;
    click_checkbox(&mut w, 0);
    assert_eq!(w.app.doc.pages[0].fields[0].query, "by_name");
    click_checkbox(&mut w, 2);
    assert_eq!(w.app.doc.pages[0].fields[2].query, "active2");
    w.app.pane = Pane::Preview;
    for _ in 0..4 {
        w.draw(vec![]);
    }
    w.click(w.text("整体效果").unwrap());
    w.draw(vec![]);
    // The same labels also appear in the result table below the form.
    let condition = |label| {
        w.frame
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(t) if t.galley.text() == label => {
                    Some(t.visual_bounding_rect().center())
                }
                _ => None,
            })
            .unwrap()
    };
    let a = condition("客户名称");
    let b = condition("启用");
    let c = condition("账户状态");
    assert_eq!(a.y, b.y);
    assert!(a.x < b.x && c.y > a.y && c.x < b.x);
    Ok(())
}

#[test]
fn preview_uses_the_selected_actions_fields_and_native_filters() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut app = fixture(tmp.path())?;
    app.open_tab(Mode::Pages);
    app.pane = Pane::Preview;
    let page = &mut app.doc.pages[0];
    page.fields.push(Field {
        key: "password".into(),
        label: "初始密码".into(),
        edit: true,
        required: true,
        kind: FieldType::Password,
        ..Default::default()
    });
    let create = &mut page.actions[0];
    create.title = "新增用户".into();
    create.fields = vec!["name".into(), "password".into()];
    let update = &mut page.actions[2];
    update.title = "修改用户".into();
    update.fields = vec!["name".into()];
    let saved = app.doc.clone();
    let ctx = egui::Context::default();
    crate::style::install(&ctx);
    let mut w = Window {
        app,
        ctx,
        time: 0.,
        frame: Default::default(),
    };
    for _ in 0..4 {
        w.draw(vec![]);
    }
    assert!(w.text("客户名称").is_some() && w.text("初始密码 *").is_none());
    w.click(w.text("整体效果").unwrap());
    w.draw(vec![]);
    assert!(w.text("初始密码 *").is_none());
    w.click(w.text("新增用户").unwrap());
    w.draw(vec![]);
    assert!(w.text("客户名称").is_some() && w.text("初始密码 *").is_some());
    assert!(w.text("POST /api/admin/customers").is_some());
    w.click(w.text("修改用户").unwrap());
    w.draw(vec![]);
    assert!(w.text("PUT /api/admin/customers/{id}").is_some());
    assert!(w.text("客户名称").is_some() && w.text("初始密码 *").is_none());
    w.app.selected = w
        .app
        .doc
        .pages
        .iter()
        .position(|p| p.key == "roles")
        .unwrap();
    for _ in 0..3 {
        w.draw(vec![]);
    }
    let resource = desktop_schema::builtin::RESOURCES
        .iter()
        .find(|r| r.key == "roles")
        .unwrap();
    for (_, label) in resource.fields {
        assert!(
            w.text(label).is_some(),
            "missing native query field {label}"
        );
    }
    w.click(w.text("操作表单").unwrap());
    w.draw(vec![]);
    let form = desktop_schema::native_form::for_resource("roles").unwrap();
    assert!(w.text(form.title).is_some());
    for (_, label, _) in form.fields {
        assert!(
            w.text(label).is_some(),
            "missing native create field {label}"
        );
    }
    let first = w.text(form.fields[0].1).unwrap();
    let second = w.text(form.fields[1].1).unwrap();
    let third = w.text(form.fields[2].1).unwrap();
    assert_eq!(first.y, second.y);
    assert!(first.x < second.x && third.y > first.y && third.x < second.x);
    assert_eq!(w.app.doc, saved);
    Ok(())
}

#[test]
fn launcher_arrow_and_role_permission_drafts() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut app = fixture(tmp.path())?;
    app.snapshot.as_mut().unwrap().roles.push(store::Role {
        id: 8,
        name: "开发人员".into(),
        code: "developer".into(),
        tenant: None,
    });
    let ctx = egui::Context::default();
    crate::style::install(&ctx);
    let mut w = Window {
        app,
        ctx,
        time: 0.,
        frame: Default::default(),
    };
    for _ in 0..4 {
        w.draw(vec![]);
    }
    let arrow = w
        .ctx
        .read_response(egui::Id::new(("studio-open", "角色权限")))
        .unwrap()
        .rect
        .center();
    w.click(arrow);
    w.draw(vec![]);
    assert!(w.app.mode == Mode::Permissions);
    w.click(w.text("开发人员").unwrap());
    w.draw(vec![]);
    assert_eq!(w.app.role, Some(8));
    w.click(w.text("新增客户").unwrap());
    w.draw(vec![]);
    assert!(w.app.role_dirty() && w.text("保存权限").is_some());
    w.click(w.text("客户经理").unwrap());
    assert_eq!(w.app.role, Some(8));
    w.click(w.text("撤销更改").unwrap());
    w.draw(vec![]);
    assert!(!w.app.role_dirty());
    w.click(w.text("注册权限码").unwrap());
    for _ in 0..3 {
        w.draw(vec![]);
    }
    assert!(w.text("注册").is_some());
    let name = w
        .ctx
        .read_response(egui::Id::new(("register-permission", "显示名称")))
        .unwrap();
    w.click(name.rect.center());
    w.draw(vec![Event::Text("权限草稿".into())]);
    assert_eq!(w.app.new_permission[1], "权限草稿");
    assert!(
        w.text("注册").is_some(),
        "typing must keep the permission form open"
    );
    Ok(())
}
