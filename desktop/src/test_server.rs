use serde_json::{Value, json};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};
use tiny_http::{Header, Response, Server as Mock};

pub struct Fixture {
    pub address: String,
    pub requests: Arc<Mutex<Vec<(String, String, String)>>>,
    stop: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
}

impl Fixture {
    pub fn start() -> Self {
        Self::with_catalog(None)
    }

    pub fn with_catalog(catalog: Option<desktop_schema::Manifest>) -> Self {
        let http = Mock::http("127.0.0.1:0").unwrap();
        let address = format!("http://{}", http.server_addr());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&requests);
        let stop = Arc::new(AtomicBool::new(false));
        let done = stop.clone();
        let worker = thread::spawn(move || {
            let mut customer: Option<Value> = None;
            let mut home = Value::Null;
            while !done.load(Ordering::Relaxed) {
                let Some(mut req) = http.recv_timeout(Duration::from_millis(100)).unwrap() else {
                    continue;
                };
                let path = req.url().to_owned();
                let method = req.method().to_string();
                let auth = req
                    .headers()
                    .iter()
                    .find(|h| h.field.equiv("Authorization"))
                    .map(|h| h.value.to_string());
                let mut body = String::new();
                req.as_reader().read_to_string(&mut body).unwrap();
                let input = serde_json::from_str::<Value>(&body).unwrap_or_default();
                let unlock_valid = auth
                    .as_deref()
                    .is_some_and(|v| matches!(v, "Bearer first" | "Bearer second"))
                    && serde_json::from_str::<Value>(&body)
                        .is_ok_and(|v| v["password"] == "fixture");
                log.lock()
                    .unwrap()
                    .push((method.clone(), path.clone(), body));
                let (status, data) = match (method.as_str(), path.split('?').next().unwrap()) {
                    (verb @ ("GET" | "PUT"), "/api/user/preferences/home_transactions")
                        if matches!(auth.as_deref(), Some("Bearer first" | "Bearer second")) =>
                    {
                        if verb == "PUT" {
                            home = input["value"].clone();
                        }
                        (200, json!({"key":"home_transactions","value":home}))
                    }
                    ("GET", "/api/admin/departments/lookup")
                        if matches!(auth.as_deref(), Some("Bearer first" | "Bearer second")) =>
                    {
                        (
                            200,
                            json!({"items":[{"id":17,"name":"运营部"}],"total":1,"page":1,
                            "writeback":[{"source":"id","target":"department_id"},{"source":"name","target":"department_name"}]}),
                        )
                    }
                    ("GET", "/api/setup/status") => {
                        (200, json!({"configured":true,"environment":"本地测试"}))
                    }
                    ("GET", "/api/auth/captcha") => (
                        200,
                        json!({"captcha_id":"challenge","image":"","required":false}),
                    ),
                    ("POST", "/api/auth/login") => {
                        (200, json!({"token":"first","refresh_token":"refresh-one"}))
                    }
                    ("POST", "/api/auth/refresh") => {
                        (200, json!({"token":"second","refresh_token":"refresh-two"}))
                    }
                    ("POST", "/api/auth/reauth") if unlock_valid => {
                        (200, json!({"valid_minutes":5}))
                    }
                    ("POST", "/api/auth/reauth") => (400, Value::Null),
                    ("POST", "/api/auth/logout") => (200, Value::Null),
                    ("GET", "/api/auth/current") => {
                        let mut who = json!({"name":"测试操作员","pid":"D-00105","email":"operator@example.test","tenant":{"name":"演示工作区"},"current_department":{"name":"运营中心"},"roles":[{"code":"super_admin","name":"系统管理员"}],"permissions":[]});
                        if path.ends_with("?desktop_catalog=true") {
                            who["desktop_catalog"] = json!(&catalog);
                        }
                        (200, who)
                    }
                    ("GET", "/api/admin/customers") => {
                        let url = reqwest::Url::parse(&format!("http://fixture{path}")).unwrap();
                        let rows: Vec<_> = customer
                            .iter()
                            .filter(|row| {
                                url.query_pairs().all(|(k, v)| {
                                    k != "keyword" || row["name"].as_str() == Some(v.as_ref())
                                })
                            })
                            .collect();
                        (200, json!({"items": rows, "total": rows.len(), "page": 1}))
                    }
                    ("POST", "/api/admin/customers") => {
                        let mut row = input;
                        row["id"] = json!(21);
                        customer = Some(row.clone());
                        (200, row)
                    }
                    ("GET", "/api/admin/customers/21") if customer.is_some() => {
                        (200, customer.clone().unwrap())
                    }
                    ("PATCH", "/api/admin/customers/21") if customer.is_some() => {
                        let row = customer.as_mut().unwrap();
                        row["name"] = input["name"].clone();
                        (200, row.clone())
                    }
                    ("DELETE", "/api/admin/customers/21") if customer.take().is_some() => {
                        (200, Value::Null)
                    }
                    ("GET", "/api/admin/work-orders")
                        if auth.as_deref() == Some("Bearer first") =>
                    {
                        (401, Value::Null)
                    }
                    ("GET", "/api/admin/work-orders") => {
                        let rows:Vec<_>=["更新素材目录索引","核对存储桶访问权限","归档上周备份记录","同步客户资料","整理公共电台曲目","检查证书续期记录"].iter().enumerate().map(|(i,title)|json!({
                            "id":i+1,"title":title,"order_no":format!("WO-{:05}",1048+i),"priority":(["普通","高","低"][i%3]),"status":(["处理中","待分配","已完成"][i%3]),"updated_at":"2026-11-28 09:30"
                        })).collect();
                        (200, json!({"items":rows,"total":6,"page_size":40}))
                    }
                    ("GET", "/api/admin/table-fixture") => {
                        let url = reqwest::Url::parse(&format!("http://fixture{path}")).unwrap();
                        let page: usize = url
                            .query_pairs()
                            .find(|(k, _)| k == "page")
                            .unwrap()
                            .1
                            .parse()
                            .unwrap();
                        let rows:Vec<_>=(1..=95).skip((page-1)*40).take(40).map(|n|json!({"code":format!("={n:03}"),"amount":n,"status":if n%2==0{"完成"}else{"待处理"}})).collect();
                        (200, json!({"items":rows,"total":95,"page":page}))
                    }
                    ("GET", "/api/admin/dashboard/overview") => (
                        200,
                        json!({"system":{"environment":"本地测试","version":"0.1.0","db_ok":true},"stats":{"users":{"total":6},"work_orders":{"active":3},"notifications":{"unread":1}}}),
                    ),
                    ("POST", "/api/admin/files/upload" | "/api/admin/uploads") => {
                        (200, json!({"name":"已保存"}))
                    }
                    ("POST", "/api/admin/work-orders") => (200, json!({"id":12})),
                    _ => (404, Value::Null),
                };
                let response = json!({"success":status==200,"code":"TEST","message":"test response","data":data});
                req.respond(
                    Response::from_string(response.to_string())
                        .with_status_code(status)
                        .with_header(
                            Header::from_bytes("Content-Type", "application/json").unwrap(),
                        ),
                )
                .unwrap();
            }
        });
        Self {
            address,
            requests,
            stop,
            worker: Some(worker),
        }
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.worker.take() {
            handle.join().unwrap();
        }
    }
}

#[test]
fn session_paging_refresh_write_multipart_logout() {
    use crate::{
        api::Server,
        catalog::RESOURCES,
        features::records::{self, Location},
    };
    let fixture = Fixture::start();
    let mut api = Server::connect(&fixture.address).unwrap();
    assert!(api.status().unwrap().configured);
    assert!(!api.captcha().unwrap().required);
    let who = api.login("a@b".into(), "test".into(), None).unwrap();
    assert!(who.permits("system:work_order:create"));
    let orders = RESOURCES.iter().find(|r| r.key == "work-orders").unwrap();
    let page = records::load(&mut api, orders, orders.fields, 2, &Location::default()).unwrap();
    assert_eq!(page.total, 6);
    api.write(
        reqwest::Method::POST,
        orders.endpoint,
        json!({"title":"测试","description":"桌面回归"}),
    )
    .unwrap();
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    api.upload(
        &crate::api::UploadDestination::Directory {
            root: "media".into(),
            path: "测试".into(),
        },
        &file,
    )
    .unwrap();
    api.upload(&crate::api::UploadDestination::DefaultMaterialBucket, &file)
        .unwrap();
    api.logout().unwrap();
    let requests = fixture.requests.lock().unwrap();
    assert_eq!(
        requests
            .iter()
            .filter(|(_, url, _)| url.contains("work-orders?page=2&page_size=40"))
            .count(),
        2
    );
    assert_eq!(
        requests
            .iter()
            .filter(|(_, url, _)| url == "/api/auth/refresh")
            .count(),
        1
    );
    assert!(requests.iter().any(|(_, url, body)| {
        url.ends_with("/upload")
            && ["Cargo.toml", "media", "测试"]
                .iter()
                .all(|s| body.contains(s))
    }));
    assert!(requests.last().unwrap().2.contains("refresh-two"));
}

#[test]
#[ignore = "reads the configured desktop server; set DESKTOP_TEST_SERVER to opt in"]
fn live_connection_contract() {
    let server =
        crate::api::Server::connect(&std::env::var("DESKTOP_TEST_SERVER").unwrap()).unwrap();
    if server.status().unwrap().configured {
        let captcha = server.captcha().unwrap();
        assert!(
            !captcha.captcha_id.is_empty()
                && captcha.image.starts_with("data:image/svg+xml;base64,")
        );
    }
}
