use super::*;
use crate::{api::Server, test_server::Fixture};
use desktop_schema::lookup::Column;
use egui::{Context, Event, Key, Modifiers};
use serde_json::json;
use std::time::{Duration, Instant};

fn field(key: &str, kind: FieldType) -> Field {
    Field {
        key: key.into(),
        label: key.into(),
        query: format!("by_{key}"),
        edit: true,
        kind,
        ..Default::default()
    }
}

fn mapping(source: &str, target: &str) -> Mapping {
    Mapping {
        source: source.into(),
        target: target.into(),
    }
}

#[test]
fn validates_all_mappings_and_uses_query_parameter_names() {
    let id = field("id", FieldType::Integer);
    let name = field("name", FieldType::Text);
    let password = field("password", FieldType::Password);
    let fields = [&id, &name, &password];
    let row = json!({"dept":{"id":17,"name":"运营部"}});
    let rules = [mapping("dept.id", "id"), mapping("dept.name", "name")];
    let values = writeback(&row, &rules, &fields, Scope::Query).unwrap();
    assert_eq!(values["by_id"], "17");
    assert_eq!(values["by_name"], "运营部");
    for invalid in [
        mapping("dept.id", "name"),
        mapping("dept.name", "id"),
        mapping("dept.none", "id"),
        mapping("dept", "id"),
        mapping("dept.id", "password"),
        mapping("dept.id", "hidden"),
    ] {
        assert!(writeback(&row, &[rules[1].clone(), invalid], &fields, Scope::Edit).is_err());
    }
}

#[test]
fn enter_looks_up_then_selecting_a_row_fills_both_fields_and_focuses_next() {
    let fixture = Fixture::start();
    let ctx = Context::default();
    let worker = Worker::new(ctx.clone()).unwrap();
    let addr = fixture.address.clone();
    worker.submit(move |slot| {
        let mut server = Server::connect(&addr)?;
        server.login("operator".into(), "fixture".into(), None)?;
        *slot = Some(server);
        Ok(())
    });
    let mut name = field("department_name", FieldType::Text);
    name.lookup = Some(Lookup {
        endpoint: "admin/departments/lookup".into(),
        columns: vec![Column {
            source: "name".into(),
            label: "部门".into(),
        }],
        response_rules: true,
        ..Default::default()
    });
    name.next_focus = "subject".into();
    let id = field("department_id", FieldType::Integer);
    let mut subject = field("subject", FieldType::Text);
    subject.next_focus = id.key.clone();
    let fields = [&name, &id, &subject];
    let mut form = FormInput::default();
    let mut values = Inputs::new();
    let frame = |form: &mut FormInput, values: &mut Inputs, events| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900., 650.),
            )),
            events,
            ..Default::default()
        };
        ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                for f in fields {
                    form.field(
                        ui,
                        f,
                        values.entry(f.key.clone()).or_default(),
                        desktop_schema::layout::Form::Edit,
                        &worker,
                    );
                }
                form.modal(ui, &worker, &fields, values, Scope::Edit);
            });
        })
    };
    let enter = || {
        [true, false]
            .map(|pressed| Event::Key {
                key: Key::Enter,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            })
            .to_vec()
    };
    frame(&mut form, &mut values, vec![]);
    ctx.memory_mut(|m| m.request_focus(form.widgets[&name.key]));
    frame(&mut form, &mut values, vec![Event::Text("运营".into())]);
    frame(&mut form, &mut values, enter());
    let deadline = Instant::now() + Duration::from_secs(6);
    while form
        .picker
        .as_ref()
        .is_some_and(|p| p.result.is_none() && p.error.is_none())
        && Instant::now() < deadline
    {
        std::thread::sleep(Duration::from_millis(10));
        frame(&mut form, &mut values, vec![]);
    }
    assert!(
        form.picker.as_ref().is_some_and(|p| p.result.is_some()),
        "lookup did not return rows: {:?}",
        form.picker.as_ref().and_then(|p| p.error.as_ref())
    );
    assert!(
        fixture
            .requests
            .lock()
            .unwrap()
            .iter()
            .any(|(method, path, _)| method == "GET"
                && path.starts_with("/api/admin/departments/lookup?")
                && path.contains("keyword=%E8%BF%90%E8%90%A5")
                && path.contains("page=1")
                && path.contains("page_size=40"))
    );
    frame(&mut form, &mut values, vec![]);
    let output = frame(&mut form, &mut values, vec![]);
    let pos = output
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == "选择" => {
                Some(t.visual_bounding_rect().center())
            }
            _ => None,
        })
        .expect("candidate row has a select button");
    frame(&mut form, &mut values, vec![Event::PointerMoved(pos)]);
    for pressed in [true, false] {
        frame(
            &mut form,
            &mut values,
            vec![Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            }],
        );
    }
    frame(&mut form, &mut values, vec![]);
    assert!(form.picker.is_none());
    assert_eq!(values[&name.key], "运营部");
    assert_eq!(values[&id.key], "17");
    assert!(ctx.memory(|m| m.has_focus(form.widgets[&subject.key])));
    frame(&mut form, &mut values, enter());
    frame(&mut form, &mut values, vec![]);
    assert!(ctx.memory(|m| m.has_focus(form.widgets[&id.key])));
}
