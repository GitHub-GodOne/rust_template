use super::{Config, default_server};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{fs, io::Write, path::Path};

#[derive(Serialize, Deserialize)]
pub(super) struct SavedKey {
    server: String,
    value: String,
}

pub fn load(config: &Config) -> Result<String> {
    let server = desktop_http::api_base(&config.server_url)?.to_string();
    match &config.saved_probe_key {
        Some(key) if key.server == server => decode(&key.value, &server),
        _ => Ok(config.api_token.clone()),
    }
}

pub fn save(path: &Path, server: &str, token: &str) -> Result<()> {
    let source = fs::read_to_string(path)?;
    let mut doc: Value = serde_json::from_str(source.trim_start_matches('\u{feff}'))?;
    let settings = doc.as_object_mut().context("管理配置应为 JSON 对象")?;
    let server = desktop_http::api_base(server)?.to_string();
    let default = default_server();
    let configured = settings
        .get("server_url")
        .and_then(Value::as_str)
        .unwrap_or(&default);
    ensure!(
        desktop_http::api_base(configured)?.as_str() == server,
        "服务地址已更改，请重新载入配置后再保存密钥"
    );
    settings.remove("api_token");
    settings.remove("api_key");
    if token.is_empty() {
        settings.remove("saved_probe_key");
    } else {
        let value = encode(token, &server)?;
        settings.insert(
            "saved_probe_key".into(),
            serde_json::to_value(SavedKey { server, value })?,
        );
    }
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().context("配置目录不存在")?)?;
    serde_json::to_writer_pretty(tmp.as_file_mut(), &doc)?;
    tmp.write_all(b"\n")?;
    tmp.as_file().sync_all()?;
    tmp.persist(path).context("无法写入管理配置文件")?;
    Ok(())
}

#[cfg(not(windows))]
fn encode(key: &str, _: &str) -> Result<String> {
    Ok(key.to_owned())
}
#[cfg(not(windows))]
fn decode(value: &str, _: &str) -> Result<String> {
    Ok(value.to_owned())
}

#[cfg(windows)]
fn encode(key: &str, server: &str) -> Result<String> {
    Ok(hex::encode(transform(
        key.as_bytes(),
        server.as_bytes(),
        true,
    )?))
}
#[cfg(windows)]
fn decode(value: &str, server: &str) -> Result<String> {
    Ok(String::from_utf8(transform(
        &hex::decode(value)?,
        server.as_bytes(),
        false,
    )?)?)
}
#[cfg(windows)]
fn transform(input: &[u8], entropy: &[u8], encrypt: bool) -> Result<Vec<u8>> {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::{
        Foundation::LocalFree,
        Security::Cryptography::{
            CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
        },
    };
    let blob = |s: &[u8]| -> Result<CRYPT_INTEGER_BLOB> {
        Ok(CRYPT_INTEGER_BLOB {
            cbData: s.len().try_into()?,
            pbData: s.as_ptr().cast_mut(),
        })
    };
    let input = blob(input)?;
    let entropy = blob(entropy)?;
    let mut output = CRYPT_INTEGER_BLOB::default();
    // DPAPI borrows both input buffers and allocates the returned buffer with LocalAlloc.
    unsafe {
        let ok = if encrypt {
            CryptProtectData(
                &input,
                null(),
                &entropy,
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &input,
                null_mut(),
                &entropy,
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 {
            return Err(std::io::Error::last_os_error())
                .context("Windows 无法访问当前用户保存的密钥");
        }
        let bytes = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(output.pbData.cast());
        Ok(bytes)
    }
}
