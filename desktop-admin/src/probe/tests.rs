use super::*;
use desktop_theme::diagnostics::RequestFailure;
use serde_json::json;
use std::{thread, time::Duration};
use tiny_http::{Response, Server};

#[test]
fn authenticated_sample_preserves_existing_field_configuration() -> Result<()> {
    let server = Server::http("127.0.0.1:0").unwrap();
    let mut probe = Probe::new(
        format!("http://{}", server.server_addr()),
        "Bearer test-token".into(),
    );
    let mut page = Page {
        endpoint: "admin/customers".into(),
        ..Page::blank()
    };
    let name = &mut page.fields[0];
    name.label = "客户名称".into();
    name.query = "keyword".into();
    name.required = true;
    name.query_required = true;
    page.fields.push(Field {
        key: "archived".into(),
        column: true,
        ..Field::default()
    });
    page.fields.push(Field {
        key: "password".into(),
        kind: FieldType::Password,
        edit: true,
        ..Field::default()
    });
    let original = page.clone();
    probe.select_page(0, &page);
    assert!(probe.request(&page).is_err());
    probe.values.insert("keyword".into(), "陈 & 李".into());
    let handler = thread::spawn(move || {
        let req = server
            .recv_timeout(Duration::from_secs(5))
            .unwrap()
            .unwrap();
        assert_eq!(req.method().as_str(), "GET");
        assert_eq!(
            req.url(),
            "/api/admin/customers?keyword=%E9%99%88+%26+%E6%9D%8E&page=1&page_size=40"
        );
        assert!(
            req.headers()
                .iter()
                .any(|h| h.field.equiv("Authorization") && h.value.as_str() == "Bearer test-token")
        );
        assert!(req.headers().iter().any(|h| h.field.equiv("X-Request-ID")));
        let data = json!({"success":true, "data":{"items":[
            {"name":"陈", "count":1, "org":{"active":null}, "password":"hidden"},
            {"count":2.5, "org":{"active":false}, "tags":["a"]}],"total":2,
                "field_labels":{"count":"客户数量","name":"服务端名称"}}});
        req.respond(Response::from_string(data.to_string()))
            .unwrap();
        let next = || {
            server
                .recv_timeout(Duration::from_secs(5))
                .unwrap()
                .unwrap()
        };
        let denied = next();
        assert_eq!(denied.url(), "/api-docs/openapi.json");
        denied.respond(Response::empty(401)).unwrap();
        let ticket = next();
        assert_eq!(ticket.url(), "/api/admin/docs/ticket");
        assert_eq!(ticket.method().as_str(), "POST");
        ticket
            .respond(Response::from_string(
                r#"{"success":true,"data":{"ticket":"sample-ticket"}}"#,
            ))
            .unwrap();
        let docs = next();
        assert_eq!(docs.url(), "/api-docs/openapi.json?ticket=sample-ticket");
        let spec = json!({
            "paths":{"/api/admin/customers":{"get":{"responses":{"200":{"content":{"application/json":{"schema":{
                "properties":{"data":{"properties":{"items":{"type":"array","items":{"$ref":"#/components/schemas/Customer"}}}}}
            }}}}}}}},
            "components":{"schemas":{"Customer":{"properties":{"org":{"properties":{"active":{"title":"组织启用状态"}}}}}}}
        });
        docs.respond(Response::from_string(spec.to_string()))
            .unwrap();
    });
    let sample = probe.request(&page)?.run()?;
    handler.join().unwrap();
    probe.received(sample, &page);
    let sample = probe.sample.as_mut().unwrap();
    assert_eq!(sample.rows, 2);
    assert_eq!(sample.columns.len(), 3);
    for c in &mut sample.columns {
        match c.key.as_str() {
            "name" => {
                assert_eq!(c.label, "客户名称");
                assert!(c.selected);
                c.selected = false;
            }
            "count" => {
                assert_eq!(c.label, "客户数量");
                assert_eq!(c.kind, FieldType::Number);
                c.selected = true;
            }
            "org.active" => {
                assert_eq!(c.label, "组织启用状态");
                assert_eq!(c.kind, FieldType::Boolean);
                c.selected = true;
            }
            other => panic!("unexpected {other}"),
        }
    }
    sample.apply(&mut page);
    let mut expected_name = original.fields[0].clone();
    expected_name.column = false;
    assert_eq!(page.fields[0], expected_name);
    assert_eq!(page.fields[1..3], original.fields[1..]);
    assert!(
        page.fields[3..]
            .iter()
            .all(|f| f.column && !f.edit && f.query.is_empty())
    );
    assert!(page.paged);
    probe.select_page(1, &page);
    assert!(probe.values.is_empty() && probe.sample.is_none());
    Ok(())
}

#[test]
fn rejects_invalid_requests_and_distinguishes_empty_samples() -> Result<()> {
    let mut page = Page {
        endpoint: "admin/customers".into(),
        ..Page::blank()
    };
    let mut probe = Probe::new("http://localhost".into(), String::new());
    assert!(probe.request(&page).is_err());
    probe.token = "test-token".into();
    page.fields[0].query = "page".into();
    assert!(probe.request(&page).is_err());
    page.fields[0].query = "keyword".into();
    page.fields.push(page.fields[0].clone());
    assert!(probe.request(&page).is_err());
    page.fields.clear();
    page.endpoint = "https://other.example".into();
    assert!(probe.request(&page).is_err());
    let empty = Sample::from_response(&json!([]))?;
    assert_eq!(empty.rows, 0);
    assert!(!empty.paged);
    let overview = Sample::from_response(
        &json!({"system":{"environment":"development"},"stats":{"users":{"total":3}}}),
    )?;
    assert_eq!(overview.rows, 1);
    assert!(!overview.paged);
    assert!(
        overview
            .columns
            .iter()
            .any(|c| c.key == "stats.users.total" && c.kind == FieldType::Integer)
    );
    assert!(Sample::from_response(&json!({"items":[],"total":-1})).is_err());
    assert!(Sample::from_response(&json!([123])).is_err());
    Ok(())
}

#[test]
fn rejected_token_keeps_trace_and_status() -> Result<()> {
    let server = Server::http("127.0.0.1:0").unwrap();
    let probe = Probe::new(
        format!("http://{}", server.server_addr()),
        "test-token".into(),
    );
    let page = Page {
        endpoint: "admin/customers".into(),
        ..Page::blank()
    };
    let handler = thread::spawn(move || {
        let req = server
            .recv_timeout(Duration::from_secs(5))
            .unwrap()
            .unwrap();
        req.respond(
            Response::from_string(r#"{"success":false,"code":"NO_ACCESS","message":"权限不足"}"#)
                .with_status_code(403),
        )
        .unwrap();
    });
    let err = probe
        .request(&page)?
        .run()
        .err()
        .expect("forbidden response");
    handler.join().unwrap();
    let meta = err.downcast::<RequestFailure>()?;
    assert_eq!(meta.status, Some(403));
    assert_eq!(meta.code, "NO_ACCESS");
    assert_eq!(meta.service, "GET /api/admin/customers");
    assert_eq!(meta.message, "权限不足");
    Ok(())
}
