use super::*;
use crate::{
    api::Server,
    features::records::{Location, load_entry},
    test_server::Fixture,
};
use desktop_schema::{Manifest, Page};
use serde_json::json;

#[test]
fn configured_dashboard_reads_a_single_overview_object() -> Result<()> {
    let fixture = Fixture::start();
    let mut server = Server::connect(&fixture.address)?;
    server.login("operator".into(), "fixture".into(), None)?;
    let mut page = Page {
        key: "dashboard-summary".into(),
        endpoint: "admin/dashboard/overview".into(),
        paged: false,
        ..Page::blank()
    };
    page.fields[0].key = "stats.users.total".into();
    let data = load_entry(
        &mut server,
        &Entry::from_page(page),
        1,
        &Location::default(),
        &[],
    )?;
    assert_eq!(data.total, 1);
    assert_eq!(data.rows[0].values, ["6"]);
    Ok(())
}

#[test]
fn create_and_update_editors_keep_inputs_on_failure_and_close_after_success() -> Result<()> {
    let worker = Worker::new(egui::Context::default())?;
    let path = "admin/customers";
    let mut controls = Controls::default();
    for operation in [Operation::Create, Operation::Update] {
        let action = Action::new(operation, path);
        let values = Inputs::from([("name".into(), "客户甲".into())]);
        controls.dialog = Some(Dialog {
            path: action.render_path(Some("21"))?,
            action: action.clone(),
            values: values.clone(),
            record: None,
            edit_keys: vec![],
            detail_path: None,
            password: None,
            error: None,
        });
        assert_eq!(controls.editor_title(), Some(action.title.as_str()));
        for success in [false, true] {
            controls.pending = Some(worker.submit(move |_| {
                ensure!(success, "暂时无法保存");
                Ok(Value::Null)
            }));
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
            while controls.busy() {
                assert!(std::time::Instant::now() < deadline);
                let reload = controls.poll();
                if !controls.busy() {
                    assert_eq!(reload, success);
                }
                std::thread::yield_now();
            }
            if success {
                assert!(controls.editor_title().is_none());
            } else {
                assert_eq!(controls.editor_title(), Some(action.title.as_str()));
                assert_eq!(controls.dialog.as_ref().unwrap().values, values);
            }
        }
    }
    Ok(())
}

#[test]
fn published_customer_page_runs_crud_with_typed_payloads() -> Result<()> {
    let path = "admin/customers";
    let mut page = Page {
        key: "customers".into(),
        title: "客户档案".into(),
        endpoint: path.into(),
        permission: "customer:list".into(),
        roles: vec![7],
        ..Page::blank()
    };
    page.fields[0].query = "keyword".into();
    page.fields[0].required = true;
    page.fields.push(Field {
        key: "count".into(),
        label: "人数".into(),
        column: true,
        edit: true,
        kind: FieldType::Integer,
        ..Default::default()
    });
    page.actions = [
        Operation::Create,
        Operation::Detail,
        Operation::Update,
        Operation::Delete,
    ]
    .into_iter()
    .map(|op| Action::new(op, path))
    .collect();
    page.actions[2].method = Verb::Patch;
    page.actions[2].fields = vec!["name".into()];
    let manifest = Manifest {
        version: 1,
        pages: vec![page],
    };
    manifest.validate()?;
    let fixture = Fixture::with_catalog(Some(manifest.clone()));
    let mut server = Server::connect(&fixture.address)?;
    let mut who = server.login("operator".into(), "fixture".into(), None)?;
    let received = who.desktop_catalog.take().unwrap();
    assert_eq!(received, manifest);
    let entry = Entry::from_page(received.pages.into_iter().next().unwrap());
    for (id, perm, allowed) in [
        (7, "customer:list", true),
        (3, "customer:list", false),
        (7, "other", false),
    ] {
        let operator = serde_json::from_value(json!({"name":"A","email":"a@example.test",
            "roles":[{"id":id,"code":"operator"}],"permissions":[perm]}))?;
        assert_eq!(entry.allowed(&operator), allowed);
    }
    let values = Inputs::from([("name".into(), "林".into()), ("count".into(), "3".into())]);
    let run = |server: &mut Server, index: usize, id: Option<&str>, values: &Inputs| {
        let action = &entry.actions[index];
        let path = action.render_path(id)?;
        execute(
            server,
            action.method,
            &path,
            payload(&entry, action, values)?,
        )
    };
    assert!(payload(&entry, &entry.actions[0], &Inputs::new()).is_err());
    assert_eq!(run(&mut server, 0, None, &values)?["count"], 3);
    let find = |server: &mut Server, keyword: &str| {
        load_entry(
            server,
            &entry,
            1,
            &Location::default(),
            &[("keyword".into(), keyword.into())],
        )
    };
    assert_eq!(find(&mut server, "其他")?.total, 0);
    let records = find(&mut server, "林")?;
    assert_eq!(records.rows[0].values, ["林", "3"]);
    let id = records.rows[0].id.as_deref();
    assert_eq!(id, Some("21"));
    assert_eq!(run(&mut server, 1, id, &Inputs::new())?["name"], "林");
    assert_eq!(
        run(
            &mut server,
            2,
            id,
            &Inputs::from([("name".into(), "陈".into())])
        )?["name"],
        "陈"
    );
    assert_eq!(find(&mut server, "陈")?.total, 1);
    assert!(entry.actions[2].render_path(Some("../other")).is_err());
    run(&mut server, 3, id, &Inputs::new())?;
    assert_eq!(find(&mut server, "陈")?.total, 0);
    Ok(())
}

#[test]
fn required_fields_follow_the_operation_and_keep_the_previous_query() -> Result<()> {
    let mut page = Page::blank();
    page.fields[0].required = true;
    page.fields[0].query = "keyword".into();
    page.fields[0].query_required = true;
    page.fields.push(Field {
        key: "active".into(),
        label: "启用".into(),
        edit: true,
        required: true,
        kind: FieldType::Boolean,
        ..Default::default()
    });
    page.fields.push(Field {
        key: "count".into(),
        label: "人数".into(),
        edit: true,
        required: true,
        kind: FieldType::Integer,
        ..Default::default()
    });
    let mut action = Action::new(Operation::Create, "admin/customers");
    let entry = Entry::from_page(page);
    let mut values = Inputs::from([("name".into(), "  ".into())]);
    let error = payload(&entry, &action, &values).unwrap_err().to_string();
    assert_eq!(error, "请填写必填项：名称、启用、人数");
    values.extend([
        ("active".into(), "false".into()),
        ("count".into(), "0".into()),
    ]);
    action.fields = vec!["active".into(), "count".into()];
    assert_eq!(
        payload(&entry, &action, &values)?,
        json!({"active":false, "count":0})
    );
    let mut controls = Controls::default();
    assert!(controls.apply_query(&entry).is_err());
    controls.query.insert("keyword".into(), " 陈 ".into());
    controls.apply_query(&entry)?;
    controls.query.insert("keyword".into(), "　".into());
    assert!(controls.apply_query(&entry).is_err());
    assert_eq!(controls.parameters, [("keyword".into(), "陈".into())]);
    controls.clear_query();
    assert!(Controls::check_parameters(&entry, &controls.parameters).is_err());
    Ok(())
}
