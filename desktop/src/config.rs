use anyhow::{Context, Result};
use serde::Deserialize;
use std::{
    env, fs,
    path::{Path, PathBuf},
};

const FILENAME: &str = "client.json";

#[derive(Deserialize)]
pub struct ClientConfig {
    pub server_url: String,
}

impl ClientConfig {
    pub fn path() -> Result<PathBuf> {
        let executable = env::current_exe().context("无法确定桌面程序的位置")?;
        let adjacent = executable.with_file_name(FILENAME);
        if adjacent
            .try_exists()
            .with_context(|| format!("无法检查配置文件 {}", adjacent.display()))?
        {
            return Ok(adjacent);
        }
        let project = Path::new(env!("CARGO_MANIFEST_DIR"));
        if executable.starts_with(project.join("target")) && project.join("Cargo.toml").is_file() {
            return Ok(project.join(FILENAME));
        }
        Ok(adjacent)
    }

    pub fn read(path: &Path) -> Result<Self> {
        let text = fs::read_to_string(path)
            .with_context(|| format!("无法读取配置文件 {}", path.display()))?;
        let config: Self = serde_json::from_str(text.trim_start_matches('\u{feff}'))
            .with_context(|| format!("配置文件 {} 需要有效的 server_url 字段", path.display()))?;
        crate::api::api_base(&config.server_url)
            .with_context(|| format!("配置文件 {} 中的服务器地址无效", path.display()))?;
        Ok(config)
    }
}
