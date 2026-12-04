use std::{collections::HashSet, path::Path, time::Duration};

use anyhow::{Context, Result, anyhow, ensure};
use desktop_http::send;
pub(crate) use desktop_http::{ReauthRequired, api_base};
#[cfg(test)]
use desktop_theme::diagnostics::RequestFailure;
use reqwest::{
    Method, StatusCode, Url,
    blocking::{Client, Response, multipart},
};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};

#[derive(Deserialize)]
pub struct Identity {
    pub name: String,
    pub email: String,
    pub pid: Option<String>,
    pub tenant: Option<NamedUnit>,
    pub current_department: Option<NamedUnit>,
    roles: Vec<Role>,
    #[serde(default)]
    pub desktop_catalog: Option<desktop_schema::Manifest>,
    permissions: HashSet<String>,
}

#[derive(Deserialize)]
struct Role {
    #[serde(default)]
    id: i32,
    code: String,
    name: Option<String>,
}

#[derive(Deserialize)]
pub struct NamedUnit {
    pub name: String,
}

impl Identity {
    pub fn in_roles(&self, ids: &[i32]) -> bool {
        ids.is_empty()
            || self
                .roles
                .iter()
                .any(|r| r.code == "super_admin" || ids.contains(&r.id))
    }
    pub fn role_names(&self) -> String {
        self.roles
            .iter()
            .map(|r| r.name.as_deref().unwrap_or(&r.code))
            .collect::<Vec<_>>()
            .join("、")
    }
    pub fn permits(&self, permission: &str) -> bool {
        permission.is_empty()
            || self.permissions.contains(permission)
            || self.roles.iter().any(|r| r.code == "super_admin")
    }
}

#[derive(Deserialize)]
pub struct Captcha {
    pub captcha_id: String,
    pub image: String,
    pub required: bool,
}

#[derive(Deserialize)]
struct Tokens {
    token: String,
    refresh_token: String,
}

#[derive(Deserialize)]
pub struct SetupStatus {
    pub configured: bool,
    pub environment: String,
}

pub struct Server {
    base: Url,
    http: Client,
    tokens: Option<Tokens>,
}

#[derive(Clone)]
pub enum UploadDestination {
    Directory { root: String, path: String },
    DefaultMaterialBucket,
}

impl Server {
    pub fn connect(address: &str) -> Result<Self> {
        let base = api_base(address)?;
        let http = desktop_http::client(concat!("gpt-images-desktop/", env!("CARGO_PKG_VERSION")))?;
        Ok(Self {
            base,
            http,
            tokens: None,
        })
    }

    fn public<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> Result<T> {
        let mut request = self.http.request(method, self.base.join(path)?);
        if let Some(body) = body {
            request = request.json(&body);
        }
        send(request)?.unpack()
    }

    pub fn status(&self) -> Result<SetupStatus> {
        self.public(Method::GET, "setup/status", None)
    }
    pub fn captcha(&self) -> Result<Captcha> {
        self.public(Method::GET, "auth/captcha", None)
    }
    pub fn setup(&self, path: &str, body: Value) -> Result<Value> {
        send(
            self.http
                .post(self.base.join(path)?)
                .timeout(Duration::from_secs(120))
                .json(&body),
        )?
        .unpack()
    }

    pub fn login(
        &mut self,
        email: String,
        password: String,
        challenge: Option<(String, String)>,
    ) -> Result<Identity> {
        let mut credentials = json!({"email":email,"password":password});
        if let Some((id, code)) = challenge {
            credentials["captcha_id"] = id.into();
            credentials["captcha_code"] = code.into();
        }
        self.tokens = Some(self.public(Method::POST, "auth/login", Some(credentials))?);
        let identity = self
            .get::<Identity>("auth/current", &[("desktop_catalog", "true".into())])
            .and_then(|u| {
                if let Some(c) = &u.desktop_catalog {
                    c.validate()?;
                }
                Ok(u)
            });
        if identity.is_err() {
            let _ = self.logout();
        }
        identity
    }

    pub fn confirm_password(&mut self, password: String) -> Result<()> {
        self.write(Method::POST, "auth/reauth", json!({"password":password}))?;
        Ok(())
    }
    pub fn logout(&mut self) -> Result<()> {
        if let Some(tokens) = self.tokens.take() {
            let _: Value = self.public(
                Method::POST,
                "auth/logout",
                Some(json!({"refresh_token":tokens.refresh_token})),
            )?;
        }
        Ok(())
    }

    fn authorized<T: DeserializeOwned>(
        &mut self,
        build: impl Fn() -> Result<reqwest::blocking::RequestBuilder>,
    ) -> Result<T> {
        let token = self.tokens.as_ref().context("请先登录")?;
        let response = send(build()?.bearer_auth(&token.token))?;
        if response.response.status() != StatusCode::UNAUTHORIZED {
            return response.unpack();
        }
        let request = send(
            self.http
                .post(self.base.join("auth/refresh")?)
                .json(&json!({"refresh_token":token.refresh_token})),
        )?;
        if request.response.status() == StatusCode::UNAUTHORIZED {
            self.tokens = None;
            return request.unpack();
        }
        let fresh: Tokens = request.unpack()?;
        self.tokens = Some(fresh);
        send(build()?.bearer_auth(&self.tokens.as_ref().context("请重新登录")?.token))?.unpack()
    }

    pub fn get<T: DeserializeOwned>(&mut self, path: &str, query: &[(&str, String)]) -> Result<T> {
        let url = self.base.join(path)?;
        let http = self.http.clone();
        self.authorized(|| Ok(http.get(url.clone()).query(query)))
    }

    pub fn write(&mut self, method: Method, path: &str, body: Value) -> Result<Value> {
        let url = self.base.join(path)?;
        let http = self.http.clone();
        self.authorized(|| Ok(http.request(method.clone(), url.clone()).json(&body)))
    }

    pub fn documentation(&mut self, ticket_endpoint: &str) -> Result<Value> {
        let ticket = self.write(Method::POST, ticket_endpoint, Value::Null)?;
        ensure!(ticket["mode"] != "disabled", "服务器已关闭接口文档");
        let mut url = self.base.join("../api-docs/openapi.json")?;
        if let Some(ticket) = ticket["ticket"].as_str() {
            url.query_pairs_mut().append_pair("ticket", ticket);
        }
        let reply = send(self.http.get(url))?;
        let spec: Value = reply
            .response
            .error_for_status()
            .and_then(Response::json)
            .map_err(|e| {
                let mut failure = reply.request;
                failure.code = "OPENAPI_RESPONSE".into();
                failure.message = e.without_url().to_string();
                failure
            })?;
        let mut operations = Vec::new();
        for (path, entry) in spec["paths"]
            .as_object()
            .context("OpenAPI 文档缺少 paths")?
        {
            for method in [
                "get", "post", "put", "patch", "delete", "head", "options", "trace",
            ] {
                if let Some(op) = entry.get(method) {
                    operations.push(json!({"method":method.to_uppercase(),"path":path,
                        "summary":op.get("summary").or(op.get("operationId")), "group":op["tags"].get(0)}));
                }
            }
        }
        Ok(Value::Array(operations))
    }

    pub fn upload(&mut self, destination: &UploadDestination, file: &Path) -> Result<()> {
        let endpoint = match destination {
            UploadDestination::Directory { .. } => "admin/files/upload",
            UploadDestination::DefaultMaterialBucket => "admin/uploads",
        };
        let url = self.base.join(endpoint)?;
        let http = self.http.clone();
        let name = file
            .file_name()
            .and_then(|v| v.to_str())
            .ok_or_else(|| anyhow!("无效文件名"))?;
        ensure!(file.is_file(), "只能上传文件");
        let _: Value = self.authorized(|| {
            let part = multipart::Part::file(file)?.file_name(name.to_owned());
            let form = multipart::Form::new().part("file", part);
            let form = match destination {
                UploadDestination::Directory { root, path } => form
                    .text("root_key", root.clone())
                    .text("path", path.clone()),
                UploadDestination::DefaultMaterialBucket => {
                    form.text("visibility", "private").text("prefix", "")
                }
            };
            Ok(http
                .post(url.clone())
                .timeout(Duration::from_secs(3600))
                .multipart(form))
        })?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn base_url_preserves_mount_and_rejects_embedded_credentials() {
        assert_eq!(
            api_base("https://host/panel/").unwrap().as_str(),
            "https://host/panel/api/"
        );
        assert!(api_base("https://user:secret@host").is_err());
        assert!(api_base("file:///tmp").is_err());
    }
    #[test]
    fn refused_connection_reports_target_without_query_values() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        drop(listener);
        let server = Server::connect(&origin).unwrap();
        let error = server
            .public::<Value>(Method::GET, "admin/demo?key=secret", None)
            .unwrap_err();
        let detail = error.downcast_ref::<RequestFailure>().unwrap();
        assert_eq!(detail.code, "NETWORK_ERROR");
        assert!(detail.status.is_none());
        assert_eq!(detail.service, "GET /api/admin/demo");
        let network = detail.network.as_deref().unwrap();
        assert!(network.contains(&origin) && !network.contains("secret"));
    }
    #[test]
    fn failed_request_preserves_code_id_and_omits_query_from_diagnostics() {
        let http = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let address = format!("http://{}", http.server_addr());
        let handler = std::thread::spawn(move || {
            let request = http.recv().unwrap();
            let id = request
                .headers()
                .iter()
                .find(|h| h.field.equiv("x-request-id"))
                .unwrap()
                .value
                .to_string();
            request
                .respond(
                    tiny_http::Response::from_string(
                        r#"{"code":"DENIED","message":"permission denied","success":false}"#,
                    )
                    .with_status_code(403)
                    .with_header(
                        tiny_http::Header::from_bytes("x-request-id", id.as_bytes()).unwrap(),
                    ),
                )
                .unwrap();
            id
        });
        let server = Server::connect(&address).unwrap();
        let error = server
            .public::<Value>(Method::GET, "admin/demo?private=secret", None)
            .unwrap_err();
        let detail = error.downcast_ref::<RequestFailure>().unwrap();
        assert_eq!(detail.id.to_string(), handler.join().unwrap());
        assert_eq!(detail.code, "DENIED");
        assert_eq!(detail.status, Some(403));
        assert_eq!(detail.service, "GET /api/admin/demo");
    }
    #[test]
    fn permission_scope_matches_web_session() {
        let identity: Identity = serde_json::from_value(
            json!({"name":"a","email":"b","roles":[],"permissions":["system:user:list"]}),
        )
        .unwrap();
        assert!(identity.permits("system:user:list"));
        assert!(!identity.permits("system:user:create"));
    }
}
