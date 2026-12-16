use rathole::{available_ports, ServiceType};
use std::time::Duration;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::broadcast,
    time::{sleep, timeout},
};

fn run_file(
    path: std::path::PathBuf,
    shutdown: &broadcast::Sender<bool>,
) -> tokio::task::JoinHandle<anyhow::Result<()>> {
    tokio::spawn(rathole::run(
        rathole::Cli {
            config_path: Some(path),
            client: false,
            server: false,
            genkey: None,
        },
        shutdown.subscribe(),
    ))
}

#[tokio::test]
async fn pool_only_forwards_selected_port_after_client_connects() {
    let local = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let control = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mapped = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let spare = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let service = local.local_addr().unwrap();
    let endpoint = control.local_addr().unwrap();
    let public = mapped.local_addr().unwrap();
    let unused = spare.local_addr().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let server = dir.path().join("server.toml");
    let client = dir.path().join("client.toml");
    let mut pool =
        format!("[server]\nbind_addr = \"{endpoint}\"\ndefault_token = \"test-pool-token-123\"\n");
    for addr in [public, unused] {
        pool.push_str(&format!(
            "\n[server.services.tcp_{}]\ntype = \"tcp\"\nbind_addr = \"{addr}\"\n",
            addr.port()
        ));
    }
    let datagram = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let udp = datagram.local_addr().unwrap();
    let restricted = TcpListener::bind("127.0.0.1:0")
        .await
        .unwrap()
        .local_addr()
        .unwrap();
    pool.push_str(&format!(
        "\n[server.services.dns]\ntype = \"udp\"\nbind_addr = \"{udp}\"\n\n[server.services.private]\ntoken = \"a-different-token\"\nbind_addr = \"{restricted}\"\n"
    ));
    std::fs::write(&server, pool).unwrap();
    std::fs::write(&client,format!("[client]\nremote_addr = \"{endpoint}\"\ndefault_token = \"test-pool-token-123\"\n\n[client.services.tcp_{}]\ntype = \"tcp\"\nlocal_addr = \"{service}\"\n",public.port())).unwrap();
    let (tx, _) = broadcast::channel(2);
    let failed = run_file(server.clone(), &tx);
    assert!(timeout(Duration::from_secs(5), failed)
        .await
        .unwrap()
        .unwrap()
        .is_err());
    drop((control, mapped));
    let server_task = run_file(server, &tx);
    sleep(Duration::from_millis(200)).await;
    let address = endpoint.to_string();
    let token = "test-pool-token-123";
    assert!(available_ports(&address, "no-access", ServiceType::Tcp)
        .await
        .is_err());
    let tcp = || available_ports(&address, token, ServiceType::Tcp);
    let ports = tcp().await.unwrap();
    assert_eq!(ports.len(), 1);
    assert_eq!(ports[0].port, public.port());
    assert_eq!(ports[0].service, format!("tcp_{}", public.port()));
    assert!(available_ports(&address, token, ServiceType::Udp)
        .await
        .unwrap()
        .is_empty());
    drop(datagram);
    let datagrams = available_ports(&address, token, ServiceType::Udp)
        .await
        .unwrap();
    assert_eq!(datagrams.len(), 1);
    assert_eq!(datagrams[0].port, udp.port());
    assert_eq!(datagrams[0].service, "dns");
    drop(spare);
    let free = tcp().await.unwrap();
    assert_eq!(free.len(), 2);
    assert!(free[0].port < free[1].port);
    let (clients, _) = broadcast::channel(2);
    let client_task = run_file(client.clone(), &clients);
    let competitor = dir.path().join("competitor.toml");
    let other = TcpListener::bind("127.0.0.1:0").await.unwrap();
    std::fs::write(
        &competitor,
        std::fs::read_to_string(&client).unwrap().replace(
            &service.to_string(),
            &other.local_addr().unwrap().to_string(),
        ),
    )
    .unwrap();
    let competitor_task = timeout(Duration::from_secs(10), async {
        loop {
            let ports = tcp().await.unwrap();
            if ports.len() == 1 && ports[0].port == unused.port() {
                break;
            }
            sleep(Duration::from_millis(80)).await;
        }
        let task = run_file(competitor, &clients);
        sleep(Duration::from_millis(450)).await;
        task
    })
    .await
    .unwrap();
    timeout(Duration::from_secs(12), async {
        let mut stream = loop {
            if let Ok(stream) = TcpStream::connect(public).await {
                break stream;
            }
            sleep(Duration::from_millis(80)).await;
        };
        stream.write_all(b"ping").await.unwrap();
        let (mut receiver, _) = local.accept().await.unwrap();
        let mut data = [0u8; 4];
        receiver.read_exact(&mut data).await.unwrap();
        assert_eq!(&data, b"ping");
        receiver.write_all(b"pong").await.unwrap();
        stream.read_exact(&mut data).await.unwrap();
        assert_eq!(&data, b"pong");
        // The server must not bind the spare port just because it is in the pool.
        let _free = TcpListener::bind(unused).await.unwrap();
    })
    .await
    .unwrap();
    clients.send(true).unwrap();
    for task in [client_task, competitor_task] {
        timeout(Duration::from_secs(5), task)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
    }
    timeout(Duration::from_secs(5), async {
        while tcp().await.unwrap().len() != 2 {
            sleep(Duration::from_millis(60)).await;
        }
    })
    .await
    .expect("Disconnect should release the mapping");
    tx.send(true).unwrap();
    timeout(Duration::from_secs(5), server_task)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
}

#[tokio::test]
#[serial_test::serial]
async fn port_discovery_requires_management_access_and_rechecks_before_save() {
    use super::prepare_data;
    use gpt_images::{app::App, responses::ApiResponse, views::auth::LoginResponse};
    use loco_rs::testing::prelude::*;
    use serde_json::{json, Value};

    request::<App, _, _>(|request, ctx| async move {
        seed::<App>(&ctx).await.unwrap();
        let control = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mapped = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = control.local_addr().unwrap();
        let public = mapped.local_addr().unwrap();
        let token = "testing-port-discovery";
        let url = "/api/admin/rathole/available-ports";
        let query = json!({
            "host":"127.0.0.1", "control_port":endpoint.port(), "protocol":"tcp", "token":token,
        });

        let member = prepare_data::init_user_login(&request, &ctx).await;
        prepare_data::confirm_password(&request, &member.token, "1234").await;
        let (key, value) = prepare_data::auth_header(&member.token);
        let denied = request.post(url).add_header(key, value).json(&query).await;
        assert_eq!(denied.status_code(), 403);

        let login = request
            .post("/api/auth/login")
            .add_header("x-forwarded-for", "127.0.13.100")
            .json(&json!({"email":"admin@example.com","password":"1234"}))
            .await;
        let login: ApiResponse<LoginResponse> = serde_json::from_str(&login.text()).unwrap();
        let admin = login.data.unwrap().token;
        prepare_data::confirm_password(&request, &admin, "1234").await;
        let (key, value) = prepare_data::auth_header(&admin);

        let dir = tempfile::tempdir().unwrap();
        let server = dir.path().join("server.toml");
        std::fs::write(
            &server,
            format!(
                r#"[server]
bind_addr = "{endpoint}"
default_token = "{token}"
[server.services.web]
bind_addr = "{public}"
"#
            ),
        )
        .unwrap();
        drop((mapped, control));
        let (tx, _) = broadcast::channel(2);
        let server_task = run_file(server, &tx);
        sleep(Duration::from_millis(250)).await;
        let response = request
            .post(url)
            .add_header(key.clone(), value.clone())
            .json(&query)
            .await;
        assert_eq!(response.status_code(), 200);
        let result: Value = serde_json::from_str(&response.text()).unwrap();
        assert_eq!(
            result["data"],
            json!([{"service":"web","port":public.port()}])
        );
        assert!(!response.text().contains(token));
        let _busy = TcpListener::bind(public).await.unwrap();
        let config = format!(
            r#"[client]
remote_addr = "{endpoint}"
default_token = "{token}"
[client.services.web]
local_addr = "127.0.0.1:9000"
"#
        );
        let save = request
            .post("/api/admin/rathole/profiles")
            .add_header(key, value)
            .json(
                &json!({"name":"stale port", "mode":"client", "config_toml":config,
                "enabled":true, "verify_port":public.port()}),
            )
            .await;
        assert_eq!(save.status_code(), 400);
        assert!(save.text().contains("已被占用"));
        tx.send(true).unwrap();
        timeout(Duration::from_secs(5), server_task)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
    })
    .await;
}
