use anyhow::{ensure, Context, Result};
use serde::Deserialize;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use url::Url;

#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BlogConfig {
    pub enabled: bool,
    pub mode: Mode,
    pub binding: IpAddr,
    pub port: u16,
    pub public_url: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Integrated,
    Standalone,
}

impl Default for BlogConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            mode: Mode::Integrated,
            binding: Ipv4Addr::LOCALHOST.into(),
            port: 5160,
            public_url: None,
        }
    }
}

impl BlogConfig {
    pub fn from_settings(settings: Option<&serde_json::Value>) -> Result<Self> {
        settings
            .and_then(|v| v.get("blog"))
            .cloned()
            .map(serde_json::from_value)
            .transpose()
            .context("invalid settings.blog")
            .map(Option::unwrap_or_default)
    }
    pub fn address(&self) -> SocketAddr {
        SocketAddr::new(self.binding, self.port)
    }
    pub fn origin(&self) -> Result<String> {
        let origin = self
            .public_url
            .clone()
            .unwrap_or_else(|| format!("http://localhost:{}", self.port));
        let url = Url::parse(&origin).context("invalid blog.public_url")?;
        ensure!(
            matches!(url.scheme(), "https" | "http")
                && url.host().is_some()
                && url.username().is_empty()
                && url.password().is_none()
                && url.path() == "/"
                && url.query().is_none()
                && url.fragment().is_none(),
            "blog.public_url must be an HTTP(S) origin"
        );
        Ok(url.origin().ascii_serialization())
    }
}
