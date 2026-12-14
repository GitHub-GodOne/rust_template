//! Restrict admin edits to known scalar settings in the active Loco file.
//! Loco selects one complete file, it does not merge .local.yaml with .yaml.
use std::{
    collections::BTreeMap,
    env, fs,
    io::Write,
    net::SocketAddr,
    path::{Path, PathBuf},
};

use crate::journal::config::{BlogConfig, Mode};
use loco_rs::{config::Config, environment::Environment};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::errors::{ApiError, ApiResult};

pub(crate) static WRITES: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
pub type Fields = BTreeMap<String, Value>;

// Never include DB URIs, origins with credentials, secrets, file paths, or
// destructive boot flags in either the response or the user-editable keys.
const EDITABLE: &[&str] = &[
    "server.binding",
    "server.port",
    "logger.enable",
    "logger.level",
    "logger.format",
    "logger.pretty_backtrace",
    "database.enable_logging",
    "database.min_connections",
    "database.max_connections",
    "database.connect_timeout",
    "database.acquire_timeout",
    "database.idle_timeout",
    "settings.blog.enabled",
    "settings.blog.binding",
    "settings.blog.port",
    "settings.blog.mode",
    "settings.blog.public_url",
    "mailer.smtp.enable",
    "mailer.smtp.port",
    "mailer.smtp.secure",
    "auth.jwt.expiration",
];

#[derive(Serialize)]
pub struct Snapshot {
    pub file: String,
    pub revision: String,
    pub values: Fields,
    pub pending: Vec<String>,
    pub templated: Vec<String>,
    pub can_restore: bool,
}

pub(crate) fn folder() -> PathBuf {
    env::var_os("LOCO_CONFIG_FOLDER").map_or_else(|| PathBuf::from("config"), PathBuf::from)
}

fn active_path(dir: &Path, environment: &Environment) -> PathBuf {
    let local = dir.join(format!("{environment}.local.yaml"));
    if local.exists() {
        local
    } else {
        dir.join(format!("{environment}.yaml"))
    }
}

fn digest(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}

fn invalid() -> ApiError {
    ApiError::bad_request("配置文件校验失败，请检查字段类型、地址和取值范围")
}

fn io_error(err: std::io::Error) -> ApiError {
    tracing::error!(kind = ?err.kind(), "project configuration file operation failed");
    ApiError::internal("配置文件读写失败，请检查配置目录权限")
}

fn typed(config: &Config) -> ApiResult<Value> {
    serde_json::to_value(config).map_err(|_| invalid())
}

fn pointer(key: &str) -> String {
    format!("/{}", key.replace('.', "/"))
}

fn fields(config: &Config) -> ApiResult<Fields> {
    let data = typed(config)?;
    let mut output = Fields::new();
    for key in EDITABLE {
        if let Some(value) = data.pointer(&pointer(key)) {
            if value.is_boolean() || value.is_number() || value.is_string() {
                if *key == "settings.blog.public_url"
                    && BlogConfig::from_settings(config.settings.as_ref())
                        .and_then(|b| b.origin())
                        .is_err()
                {
                    continue;
                }
                output.insert((*key).into(), value.clone());
            }
        }
    }
    Ok(output)
}

// Locate simple block-style keys without re-serializing templates or comments.
// A second check compares the full Loco parse with the expected typed change.
fn locations(text: &str) -> BTreeMap<String, (usize, usize)> {
    let mut parents: Vec<(usize, &str)> = Vec::new();
    let mut result = BTreeMap::new();
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        offset += line.len();
        let body = line.trim_start();
        if body.is_empty() || body.starts_with('#') {
            continue;
        }
        let indent = line.len() - body.len();
        parents.retain(|(level, _)| *level < indent);
        let Some((key, rest)) = body.split_once(':') else {
            continue;
        };
        if !key
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
        {
            continue;
        }
        parents.push((indent, key));
        let value = rest.trim_start();
        if value.is_empty() || value.starts_with('#') {
            continue;
        }
        let path = parents
            .iter()
            .map(|(_, k)| *k)
            .collect::<Vec<_>>()
            .join(".");
        let start = offset - value.len();
        let mut quoted = None;
        let mut escape = false;
        let mut end = value.trim_end().len();
        for (i, c) in value.char_indices() {
            if escape {
                escape = false;
                continue;
            }
            match c {
                '\\' if quoted == Some('"') => escape = true,
                '\'' | '"' if quoted.is_none() => quoted = Some(c),
                _ if Some(c) == quoted => quoted = None,
                '#' if quoted.is_none() && value[..i].ends_with(char::is_whitespace) => {
                    end = value[..i].trim_end().len();
                    break;
                }
                _ => {}
            }
        }
        result.insert(path, (start, start + end));
    }
    result
}

fn patch(raw: &str, changes: &Fields) -> ApiResult<String> {
    let loc = locations(raw);
    let mut edits = Vec::new();
    for (key, value) in changes {
        let &(start, end) = loc
            .get(key)
            .ok_or_else(|| ApiError::bad_request("此配置不是可编辑的单行 YAML 字段"))?;
        if let Some(text) = value.as_str() {
            if text.is_empty() || text.contains(['{', '}']) || text.chars().any(char::is_control) {
                return Err(invalid());
            }
        } else if !value.is_boolean() && !value.is_u64() {
            return Err(invalid());
        }
        edits.push((start, end, value.to_string()));
    }
    edits.sort_unstable_by_key(|edit| edit.0);
    let mut candidate = raw.to_string();
    for (start, end, new) in edits.into_iter().rev() {
        candidate.replace_range(start..end, &new);
    }
    Ok(candidate)
}

fn parse(text: &str, environment: &Environment) -> ApiResult<Config> {
    let dir = tempfile::tempdir().map_err(io_error)?;
    atomic_write(&dir.path().join(format!("{environment}.yaml")), text)?;
    Config::from_folder(environment, dir.path()).map_err(|_| invalid())
}

fn validate(config: &Config) -> ApiResult<()> {
    let db = &config.database;
    if db.dangerously_truncate || db.dangerously_recreate {
        return Err(ApiError::bad_request(
            "配置启用了清空或重建数据库，已阻止在线操作",
        ));
    }
    if db.max_connections == 0
        || db.min_connections > db.max_connections
        || db.connect_timeout == 0
        || db.acquire_timeout == Some(0)
    {
        return Err(ApiError::bad_request("请检查数据库连接池上下限与超时时间"));
    }
    let address = format!("{}:{}", config.server.binding, config.server.port)
        .parse::<SocketAddr>()
        .map_err(|_| invalid())?;
    let blog = BlogConfig::from_settings(config.settings.as_ref()).map_err(|_| invalid())?;
    blog.origin().map_err(|_| invalid())?;
    if address.port() == 0
        || blog.port == 0
        || (blog.enabled && blog.mode == Mode::Integrated && address.port() == blog.port)
    {
        return Err(ApiError::bad_request(
            "请指定有效端口，博客和后台不能共用端口",
        ));
    }
    Ok(())
}

fn atomic_write(path: &Path, contents: &str) -> ApiResult<()> {
    let mut file =
        tempfile::NamedTempFile::new_in(path.parent().ok_or_else(invalid)?).map_err(io_error)?;
    file.write_all(contents.as_bytes()).map_err(io_error)?;
    if let Ok(meta) = path.metadata() {
        file.as_file()
            .set_permissions(meta.permissions())
            .map_err(io_error)?;
    }
    file.as_file().sync_all().map_err(io_error)?;
    file.persist(path).map_err(|err| io_error(err.error))?;
    Ok(())
}

pub struct Document {
    path: PathBuf,
    raw: String,
    pub config: Config,
}

impl Document {
    pub fn read(dir: &Path, environment: &Environment) -> ApiResult<Self> {
        let path = active_path(dir, environment);
        let raw = fs::read_to_string(&path).map_err(io_error)?;
        let config = Config::from_folder(environment, dir).map_err(|_| invalid())?;
        Ok(Self { path, raw, config })
    }

    fn backup(&self) -> PathBuf {
        self.path.with_extension("yaml.bak")
    }

    pub fn snapshot(&self, running: &Config) -> ApiResult<Snapshot> {
        let values = fields(&self.config)?;
        let live = fields(running)?;
        let positions = locations(&self.raw);
        let pending = values
            .iter()
            .filter(|(k, v)| live.get(*k) != Some(*v))
            .map(|(k, _)| k.clone())
            .collect();
        let templated = values
            .keys()
            .filter(|k| {
                positions
                    .get(*k)
                    .is_some_and(|&(a, b)| self.raw[a..b].contains("{{"))
            })
            .cloned()
            .collect();
        Ok(Snapshot {
            file: self
                .path
                .file_name()
                .ok_or_else(invalid)?
                .to_string_lossy()
                .into_owned(),
            revision: digest(&self.raw),
            values,
            pending,
            templated,
            can_restore: self.backup().is_file(),
        })
    }

    pub fn check(&self, revision: &str) -> ApiResult<()> {
        if digest(&self.raw) != revision {
            return Err(ApiError::bad_request("配置已被修改，请刷新后重试"));
        }
        Ok(())
    }

    pub fn prepare(
        &self,
        environment: &Environment,
        changes: &Fields,
        restore: bool,
    ) -> ApiResult<Self> {
        let old = fields(&self.config)?;
        let mut expected = typed(&self.config)?;
        let next = if restore {
            let previous = fs::read_to_string(self.backup()).map_err(io_error)?;
            let config = parse(&previous, environment)?;
            // A backup may only roll back editable fields. Never restore a changed
            // database connection, token, or other protected setting from disk.
            for (key, value) in fields(&config)? {
                if old.contains_key(&key) {
                    *expected.pointer_mut(&pointer(&key)).ok_or_else(invalid)? = value;
                }
            }
            Self {
                path: self.path.clone(),
                raw: previous,
                config,
            }
        } else {
            for (key, value) in changes {
                if !old.contains_key(key)
                    || (key == "auth.jwt.expiration"
                        && !matches!(value.as_u64(), Some(60..=31_536_000)))
                    || (key == "mailer.smtp.port" && value.as_u64() == Some(0))
                {
                    return Err(invalid());
                }
                *expected.pointer_mut(&pointer(key)).ok_or_else(invalid)? = value.clone();
            }
            let raw = patch(&self.raw, changes)?;
            let config = parse(&raw, environment)?;
            Self {
                path: self.path.clone(),
                raw,
                config,
            }
        };
        if typed(&next.config)? != expected {
            return Err(ApiError::bad_request("发现其他配置变动，已取消写入"));
        }
        validate(&next.config)?;
        Ok(next)
    }

    pub fn commit(&self, next: &Self, environment: &Environment) -> ApiResult<()> {
        if self.raw == next.raw {
            return Ok(());
        }
        if active_path(self.path.parent().ok_or_else(invalid)?, environment) != self.path
            || fs::read_to_string(&self.path).map_err(io_error)? != self.raw
        {
            return Err(ApiError::bad_request("配置已被修改，请刷新后重试"));
        }
        atomic_write(&self.backup(), &self.raw)?;
        atomic_write(&self.path, &next.raw)
    }
}

pub(crate) fn write_database_override(environment: &Environment, uri: &str) -> ApiResult<()> {
    let dir = folder();
    let current = Document::read(&dir, environment)?;
    let next = patch(
        &current.raw,
        &Fields::from([("database.uri".into(), Value::String(uri.into()))]),
    )?;
    let config = parse(&next, environment)?;
    if config.database.uri != uri {
        return Err(invalid());
    }
    atomic_write(&dir.join(format!("{environment}.local.yaml")), &next)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    const EXAMPLE: &str = r#"# shared settings
logger:
  enable: true
  pretty_backtrace: true
  level: info
  format: compact
server:
  port: 5155  # admin
  binding: "[::]"
  host: http://localhost
database:
  uri: "postgres://example:never-return-this@localhost/db"
  enable_logging: false
  min_connections: 1
  max_connections: {{ get_env(name="PROJECT_TEST_UNUSED_ENV", default="10") }}
  connect_timeout: 5000
  acquire_timeout: 5000
  idle_timeout: 300000
  auto_migrate: false
  dangerously_recreate: false
  dangerously_truncate: false
settings:
  blog:
    enabled: true
    mode: integrated
    binding: 127.0.0.1
    port: 5160
auth:
  jwt:
    secret: "do-not-show"
    expiration: 604800
"#;

    fn sample(dir: &Path) -> Document {
        fs::write(dir.join("development.yaml"), EXAMPLE).unwrap();
        Document::read(dir, &Environment::Development).unwrap()
    }
    #[test]
    fn local_precedence_backup_restore_and_stale_write() {
        let dir = tempfile::tempdir().unwrap();
        let env = Environment::Development;
        let base = sample(dir.path());
        let snap = base.snapshot(&base.config).unwrap();
        let body = serde_json::to_string(&snap).unwrap();
        assert!(!body.contains("never-return-this") && !body.contains("do-not-show"));
        assert_eq!(snap.templated, ["database.max_connections"]);
        fs::write(
            dir.path().join("development.local.yaml"),
            EXAMPLE.replace("5155", "5355"),
        )
        .unwrap();
        let current = Document::read(dir.path(), &env).unwrap();
        assert!(current.check(&snap.revision).is_err());
        let changes = Fields::from([
            ("server.port".into(), json!(5356)),
            ("logger.level".into(), json!("debug")),
        ]);
        let next = current.prepare(&env, &changes, false).unwrap();
        assert!(next.raw.contains("5356  # admin") && next.raw.contains("{{ get_env("));
        current.commit(&next, &env).unwrap();
        assert!(current.commit(&next, &env).is_err());
        assert_eq!(
            next.snapshot(&current.config).unwrap().pending,
            ["logger.level", "server.port"]
        );
        let previous = next.prepare(&env, &Fields::new(), true).unwrap();
        next.commit(&previous, &env).unwrap();
        assert_eq!(fs::read_to_string(&current.path).unwrap(), current.raw);
        assert_eq!(fs::read_to_string(&base.path).unwrap(), EXAMPLE);
    }
    #[test]
    fn rejects_unsafe_or_invalid_updates_without_touching_file() {
        let dir = tempfile::tempdir().unwrap();
        let doc = sample(dir.path());
        for (key, value) in [
            ("auth.jwt.secret", json!("hacked")),
            ("database.uri", json!("invalid")),
            ("database.dangerously_recreate", json!(true)),
            ("server.port", json!(5160)),
            ("server.port", json!(70000)),
            ("server.binding", json!("{{ get_env(name='X') }}")),
            ("logger.level", json!("invalid")),
            ("database.min_connections", json!(12)),
        ] {
            assert!(
                doc.prepare(
                    &Environment::Development,
                    &Fields::from([(key.to_string(), value)]),
                    false
                )
                .is_err(),
                "{key}"
            );
        }
        assert_eq!(fs::read_to_string(&doc.path).unwrap(), EXAMPLE);
    }
    #[test]
    fn template_changes_are_explicit_and_preserve_crlf() {
        let raw = EXAMPLE.replace('\n', "\r\n");
        let changed = patch(
            &raw,
            &Fields::from([("database.max_connections".to_owned(), json!(50))]),
        )
        .unwrap();
        assert!(changed.contains("max_connections: 50\r\n"));
        let config = parse(&changed, &Environment::Development).unwrap();
        assert_eq!(config.database.max_connections, 50);
    }
}
