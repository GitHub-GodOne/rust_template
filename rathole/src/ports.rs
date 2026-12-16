//! Authenticated discovery on the existing control socket. No credentials or
//! internal addresses are returned and discovery never claims a service.
use crate::{
    config::ServiceType,
    protocol::{read_ack, Ack, Digest, Hello, CURRENT_PROTO_VERSION},
};
use anyhow::{bail, ensure, Context, Result};
use hmac::{Hmac, Mac};
use sha2::Sha256;
use std::time::Duration;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::timeout,
};

const MAX_BYTES: usize = 48 * 1024;
type Proof = Hmac<Sha256>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AvailablePort {
    pub port: u16,
    pub service: String,
}

fn proof(token: &[u8], direction: u8, query: &Digest, nonce: &Digest) -> Proof {
    let mut mac = Proof::new_from_slice(token).expect("HMAC accepts arbitrary key sizes");
    mac.update(b"rathole/port-list/v1");
    mac.update(&[direction]);
    mac.update(query);
    mac.update(nonce);
    mac
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 80
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Query the configured server, using the normal TCP control address.
pub async fn available_ports(
    address: &str,
    token: &str,
    protocol: ServiceType,
) -> Result<Vec<AvailablePort>> {
    timeout(Duration::from_secs(7), query(address, token, protocol))
        .await
        .context("查询可用端口超时，请检查控制地址和服务端版本")?
}

async fn query(address: &str, token: &str, protocol: ServiceType) -> Result<Vec<AvailablePort>> {
    let mut conn = TcpStream::connect(address)
        .await
        .context("无法连接穿透服务端控制端口")?;
    let mut query: Digest = rand::random();
    query[0] = u8::from(protocol == ServiceType::Udp);
    conn.write_all(&bincode::serialize(&Hello::PortQuery(
        CURRENT_PROTO_VERSION,
        query,
    ))?)
    .await?;
    let mut nonce = [0; 32];
    conn.read_exact(&mut nonce)
        .await
        .context("服务端未支持端口查询，请同时更新服务端，旧版可手动填写")?;
    let token = token.as_bytes();
    conn.write_all(&proof(token, 0, &query, &nonce).finalize().into_bytes())
        .await?;
    if !matches!(read_ack(&mut conn).await?, Ack::Ok) {
        bail!("连接令牌不正确或没有授权的服务");
    }
    let len = conn.read_u32().await? as usize;
    ensure!(len <= MAX_BYTES, "端口列表超过大小限制");
    let mut payload = vec![0; len];
    conn.read_exact(&mut payload).await?;
    let mut tag = [0; 32];
    conn.read_exact(&mut tag).await?;
    let mut mac = proof(token, 1, &query, &nonce);
    mac.update(&payload);
    mac.verify_slice(&tag)
        .map_err(|_| anyhow::anyhow!("端口列表签名校验失败"))?;
    std::str::from_utf8(&payload)?
        .lines()
        .map(|line| {
            let (number, service) = line.split_once(':').context("服务端返回的端口格式错误")?;
            let port = number.parse::<u16>()?;
            ensure!(port > 0 && valid_name(service), "服务端返回的映射信息无效");
            Ok(AvailablePort {
                port,
                service: service.into(),
            })
        })
        .collect()
}

#[cfg(feature = "server")]
pub(crate) async fn respond<S>(
    conn: &mut S,
    query: Digest,
    services: &tokio::sync::RwLock<
        std::collections::HashMap<Digest, crate::config::ServerServiceConfig>,
    >,
) -> Result<()>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    let nonce: Digest = rand::random();
    conn.write_all(&nonce).await?;
    conn.flush().await?;
    let mut tag = [0; 32];
    conn.read_exact(&mut tag).await?;
    let mut entries = Vec::new();
    let mut response = None;
    {
        let services = services.read().await;
        for service in services.values() {
            let Some(token) = &service.token else {
                continue;
            };
            if token.is_empty()
                || proof(token.as_bytes(), 0, &query, &nonce)
                    .verify_slice(&tag)
                    .is_err()
            {
                continue;
            }
            response.get_or_insert_with(|| proof(token.as_bytes(), 1, &query, &nonce));
            if query[0] != u8::from(service.service_type == ServiceType::Udp)
                || !valid_name(&service.name)
            {
                continue;
            }
            // Only test explicitly authorized server-side bind addresses.
            let Ok(addr) = service.bind_addr.parse::<std::net::SocketAddr>() else {
                continue;
            };
            if addr.port() == 0 {
                continue;
            }
            if can_bind(addr, service.service_type) {
                entries.push((addr.port(), service.name.clone()));
            }
        }
    }
    let Some(mut mac) = response else {
        conn.write_all(&bincode::serialize(&Ack::AuthFailed)?)
            .await?;
        conn.flush().await?;
        return Ok(());
    };
    entries.sort_unstable();
    let mut payload = String::new();
    for (port, service) in entries {
        use std::fmt::Write;
        writeln!(payload, "{port}:{service}")?;
        ensure!(payload.len() <= MAX_BYTES, "Too many published ports");
    }
    mac.update(payload.as_bytes());
    conn.write_all(&bincode::serialize(&Ack::Ok)?).await?;
    conn.write_u32(payload.len() as u32).await?;
    conn.write_all(payload.as_bytes()).await?;
    conn.write_all(&mac.finalize().into_bytes()).await?;
    conn.flush().await?;
    Ok(())
}

// Bind only. In particular, do not start a short-lived TCP listener on an
// unclaimed port during discovery.
#[cfg(feature = "server")]
fn can_bind(addr: std::net::SocketAddr, protocol: ServiceType) -> bool {
    use socket2::{Domain, Socket, Type};
    let kind = match protocol {
        ServiceType::Tcp => Type::STREAM,
        ServiceType::Udp => Type::DGRAM,
    };
    let Ok(socket) = Socket::new(Domain::for_address(addr), kind, None) else {
        return false;
    };
    #[cfg(unix)]
    if protocol == ServiceType::Tcp && socket.set_reuse_address(true).is_err() {
        return false;
    }
    socket.bind(&addr.into()).is_ok()
}
