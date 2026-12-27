//! A temporary HTTPS-only CONNECT listener for one disposable reader.
//! Resolve each hop once, validate the actual socket addresses, then dial an IP.
use anyhow::{ensure, Context, Result};
use std::{
    net::{IpAddr, Ipv4Addr, SocketAddr},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{lookup_host, TcpListener, TcpStream},
    task::{JoinHandle, JoinSet},
    time::timeout,
};
use url::Url;

pub(crate) fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(addr) => {
            let [a, b, c, _] = addr.octets();
            !matches!(a, 0 | 10 | 127 | 224..=255)
                && !(a == 169 && b == 254
                    || a == 172 && (16..=31).contains(&b)
                    || a == 192 && (b == 168 || b == 0 && matches!(c, 0 | 2) || b == 88 && c == 99)
                    || a == 100 && (64..=127).contains(&b)
                    || a == 198 && (matches!(b, 18 | 19) || b == 51 && c == 100)
                    || a == 203 && b == 0 && c == 113)
        }
        IpAddr::V6(addr) => {
            let [a, b, ..] = addr.segments();
            (0x2000..=0x3fff).contains(&a)
                && a != 0x2002
                && !(a == 0x2001 && (b < 0x200 || b == 0xdb8))
                && !(a == 0x3fff && b <= 0xfff)
        }
    }
}

pub(super) fn checked(raw: &str) -> Result<Url> {
    ensure!(
        raw.len() <= 4096 && !raw.chars().any(char::is_control),
        "网址过长或格式无效"
    );
    let url = Url::parse(raw).map_err(|_| anyhow::anyhow!("请输入完整的 HTTPS 网址"))?;
    ensure!(
        url.scheme() == "https"
            && url.port().is_none()
            && url.username().is_empty()
            && url.password().is_none(),
        "网页读取仅支持无登录信息的 HTTPS 公网地址和 443 端口"
    );
    let host = url
        .domain()
        .context("请使用公网域名")?
        .trim_end_matches('.');
    ensure!(
        host.contains('.')
            && ![".localhost", ".local", ".internal", ".home.arpa", ".onion"]
                .iter()
                .any(|s| host.ends_with(s)),
        "不可读取本地或内网地址"
    );
    Ok(url)
}

#[derive(Clone, Default)]
struct DnsPolicy {
    trust_fake_ip: bool,
    blocked_fake_ip: Arc<AtomicBool>,
}
impl DnsPolicy {
    fn accepts(&self, addr: IpAddr) -> bool {
        if let IpAddr::V4(ip) = addr {
            if matches!(ip.octets(), [198, 18 | 19, _, _]) {
                if !self.trust_fake_ip {
                    self.blocked_fake_ip.store(true, Ordering::Relaxed);
                }
                return self.trust_fake_ip;
            }
        }
        public(addr)
    }
}

pub(crate) struct Filter {
    policy: DnsPolicy,
    pub url: String,
    task: JoinHandle<()>,
}
impl Drop for Filter {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Filter {
    pub fn blocked_fake_ip(&self) -> bool {
        self.policy.blocked_fake_ip.load(Ordering::Relaxed)
    }
    pub async fn start(trust_fake_ip: bool) -> Result<Self> {
        let policy = DnsPolicy {
            trust_fake_ip,
            ..Default::default()
        };
        let filter = policy.clone();
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let url = format!("http://{}", listener.local_addr()?);
        let task = tokio::spawn(async move {
            let mut jobs = JoinSet::new();
            loop {
                tokio::select! {
                    Some(_)=jobs.join_next(),if !jobs.is_empty()=>{},
                    conn=listener.accept(),if jobs.len()<40=>{
                        let Ok((sock,_))=conn else {break};
                        let dns=filter.clone();
                        jobs.spawn(async move{let _=timeout(Duration::from_secs(32),tunnel(sock, &dns)).await;});
                    }
                }
            }
        });
        Ok(Self { policy, url, task })
    }
}

async fn tunnel(mut socket: TcpStream, policy: &DnsPolicy) -> Result<()> {
    let result = timeout(Duration::from_secs(7), connect(&mut socket, policy)).await;
    let Ok(Ok(mut target)) = result else {
        socket
            .write_all(b"HTTP/1.1 403 Forbidden\r\nConnection: close\r\n\r\n")
            .await?;
        return Ok(());
    };
    socket
        .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
        .await?;
    tokio::io::copy_bidirectional(&mut socket, &mut target).await?;
    Ok(())
}

async fn connect(socket: &mut TcpStream, policy: &DnsPolicy) -> Result<TcpStream> {
    let mut input = BufReader::new(socket.take(8192));
    let mut line = String::new();
    input.read_line(&mut line).await?;
    let authority = line
        .trim_end()
        .strip_prefix("CONNECT ")
        .and_then(|s| s.strip_suffix(" HTTP/1.1"))
        .context("CONNECT required")?;
    ensure!(
        authority.ends_with(":443")
            && authority
                .bytes()
                .all(|v| v.is_ascii_alphanumeric() || b".-:".contains(&v)),
        "invalid authority"
    );
    let url = checked(&format!("https://{authority}/"))?;
    loop {
        line.clear();
        ensure!(input.read_line(&mut line).await? > 0, "invalid headers");
        if line == "\r\n" {
            break;
        }
    }
    let addrs = lookup_host((url.domain().context("missing host")?, 443))
        .await?
        .collect::<Vec<SocketAddr>>();
    ensure!(
        !addrs.is_empty() && addrs.iter().all(|addr| policy.accepts(addr.ip())),
        "blocked address"
    );
    TcpStream::connect(addrs.as_slice())
        .await
        .context("connection failed")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reader_denies_local_addresses_and_unsafe_schemes() {
        for raw in [
            "file:///etc/hosts",
            "ftp://example.org",
            "https://localhost",
            "https://127.1",
            "https://[::1]",
            "https://host.local",
            "https://a:b@site.test",
            "https://example.org:8080",
        ] {
            assert!(checked(raw).is_err(), "{raw}");
        }
        let proxy = DnsPolicy {
            trust_fake_ip: true,
            ..Default::default()
        };
        for ip in ["198.18.0.1", "198.19.255.254"] {
            let ip = ip.parse().unwrap();
            assert!(!DnsPolicy::default().accepts(ip));
            assert!(proxy.accepts(ip));
        }
        for addr in [
            "::1",
            "::ffff:127.0.0.1",
            "fe80::1",
            "fc00::1",
            "2001:db8::1",
            "2002:7f00:1::",
            "10.0.0.1",
            "192.168.2.1",
            "100.64.2.1",
            "172.16.0.9",
            "169.254.169.254",
            "0.0.0.0",
            "127.0.0.1",
        ] {
            assert!(!proxy.accepts(addr.parse().unwrap()), "{addr}");
        }
        assert!(public("1.1.1.1".parse().unwrap()));
        assert!(public("2606:4700:4700::1111".parse().unwrap()));
        assert!(checked("https://www.rust-lang.org/").is_ok());
    }
}
