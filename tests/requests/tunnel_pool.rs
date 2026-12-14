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
    std::fs::write(&server, pool).unwrap();
    std::fs::write(&client,format!("[client]\nremote_addr = \"{endpoint}\"\ndefault_token = \"test-pool-token-123\"\n\n[client.services.tcp_{}]\ntype = \"tcp\"\nlocal_addr = \"{service}\"\n",public.port())).unwrap();
    let (tx, _) = broadcast::channel(2);
    let failed = run_file(server.clone(), &tx);
    assert!(timeout(Duration::from_secs(5), failed)
        .await
        .unwrap()
        .unwrap()
        .is_err());
    drop((control, mapped, spare));
    let server_task = run_file(server, &tx);
    sleep(Duration::from_millis(200)).await;
    let client_task = run_file(client, &tx);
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
    tx.send(true).unwrap();
    for task in [client_task, server_task] {
        timeout(Duration::from_secs(5), task)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
    }
}
