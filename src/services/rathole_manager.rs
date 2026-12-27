use crate::models::_entities::rathole_profiles::{self as profiles, ProfileConfig};
use anyhow::{anyhow, Result};
use chrono::Utc;
use rathole::Cli;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, DatabaseConnection, DbErr, EntityTrait, IntoActiveModel,
    QueryFilter, Set,
};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Mutex, OnceLock},
};
use tokio::{fs, sync::broadcast};

// Serializes changes to persisted intent with changes to this process's runtime.
pub(crate) static PROFILE_CHANGES: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

struct Instance {
    shutdown: broadcast::Sender<bool>,
    task: tokio::task::JoinHandle<()>,
}

static RUNNING: OnceLock<Mutex<HashMap<i32, Instance>>> = OnceLock::new();
fn running() -> &'static Mutex<HashMap<i32, Instance>> {
    RUNNING.get_or_init(|| Mutex::new(HashMap::new()))
}
fn config_dir() -> PathBuf {
    std::env::current_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join("storage")
        .join("rathole")
}

pub async fn validate(config: &str, mode: &str) -> Result<()> {
    let parsed = rathole::Config::from_str(config)?;
    match mode {
        "server" if parsed.server.is_none() => return Err(anyhow!("配置中缺少 [server]")),
        "client" if parsed.client.is_none() => return Err(anyhow!("配置中缺少 [client]")),
        "auto" if parsed.server.is_some() == parsed.client.is_some() => {
            return Err(anyhow!(
                "auto 模式必须且只能包含 [server] 或 [client] 其中一个"
            ))
        }
        _ => {}
    }
    Ok(())
}

/// Check a new control address before replacing a working profile. Mapped
/// ports are deliberately not opened here: they require a connected client.
pub(crate) async fn check_control_port(
    config: &str,
    mode: &str,
    current: Option<&profiles::Model>,
) -> Result<()> {
    if mode == "client" {
        return Ok(());
    }
    let Some(server) = rathole::Config::from_str(config)?.server else {
        return Ok(());
    };
    if let Some(old) = current.filter(|old| old.mode != "client" && is_running(old.id)) {
        if rathole::Config::from_str(&old.config_toml)
            .ok()
            .and_then(|c| c.server)
            .is_some_and(|s| s.bind_addr == server.bind_addr)
        {
            return Ok(());
        }
    }
    super::listener::bind(&server.bind_addr)
        .await
        .map_err(|_| anyhow!("服务端控制地址不可用或端口已被占用"))?;
    Ok(())
}

pub(crate) async fn start(db: &DatabaseConnection, item: &profiles::Model) -> Result<()> {
    let trace = uuid::Uuid::new_v4().to_string();
    let label = format!("#{} · {} · {}", item.id, item.name, item.mode);
    let result = launch(
        db.clone(),
        item.id,
        &item.mode,
        &item.config_toml,
        label.clone(),
        trace.clone(),
    )
    .await;
    if let Err(error) = &result {
        crate::models::admin_logs::runtime(
            db,
            "rathole",
            &trace,
            "start_failed",
            "error",
            &format!("{label} · 启动失败"),
            Some(&rathole::events::reason(error)),
        )
        .await;
    }
    result
}

async fn collect(
    db: DatabaseConnection,
    label: String,
    trace: String,
    mut rx: tokio::sync::mpsc::Receiver<rathole::events::Event>,
) {
    use crate::models::admin_logs::runtime;
    runtime(
        &db,
        "rathole",
        &trace,
        "starting",
        "info",
        &format!("{label} · 启动任务"),
        None,
    )
    .await;
    while let Some(event) = rx.recv().await {
        let (level, title) = match event.kind {
            "listening" => ("info", "开始监听"),
            "connected" => ("info", "控制通道连接成功"),
            "visitor" => ("info", "访客连接成功"),
            "forward" => ("info", "本地服务连接成功"),
            "retry" => ("error", "连接失败或中断，等待重试"),
            "disconnected" => ("warn", "控制通道断开"),
            "connection_error" => ("error", "连接异常"),
            "data_error" => ("error", "数据通道异常"),
            "handshake_timeout" => ("error", "握手超时"),
            "handshake_error" => ("error", "握手失败"),
            "accept_error" => ("error", "接收连接失败"),
            "stopped" => ("info", "停止任务"),
            _ => ("error", "任务异常退出"),
        };
        let message = format!("{label} · {title} {}", event.subject);
        runtime(
            &db,
            "rathole",
            &trace,
            event.kind,
            level,
            message.trim(),
            event.reason.as_deref(),
        )
        .await;
    }
}

async fn launch(
    db: DatabaseConnection,
    id: i32,
    mode: &str,
    config: &str,
    label: String,
    trace: String,
) -> Result<()> {
    validate(config, mode).await?;
    stop(id).await?;
    let dir = config_dir();
    fs::create_dir_all(&dir).await?;
    let path = dir.join(format!("{id}.toml"));
    fs::write(&path, config).await?;
    let (tx, rx) = broadcast::channel(2);
    let cli = Cli {
        config_path: Some(path),
        server: mode == "server",
        client: mode == "client",
        genkey: None,
    };
    // The bounded queue keeps storage latency away from the network loop.
    let (events, receiver) = tokio::sync::mpsc::channel(512);
    tokio::spawn(collect(db, label, trace, receiver));
    let task = tokio::spawn(async move {
        let result = rathole::events::observe(events.clone(), rathole::run(cli, rx)).await;
        let reason = result.as_ref().err().map(rathole::events::reason);
        if let Some(detail) = &reason {
            tracing::error!(profile_id=id,error=%detail,"rathole profile stopped with error");
        }
        let _ = events
            .send(rathole::events::Event {
                kind: if reason.is_some() {
                    "failed"
                } else {
                    "stopped"
                },
                subject: String::new(),
                reason,
            })
            .await;
    });
    running()
        .lock()
        .expect("rathole manager mutex poisoned")
        .insert(id, Instance { shutdown: tx, task });
    Ok(())
}

pub async fn stop(id: i32) -> Result<()> {
    let instance = running()
        .lock()
        .expect("rathole manager mutex poisoned")
        .remove(&id);
    if let Some(instance) = instance {
        let _ = instance.shutdown.send(true);
        instance.task.await?;
    }
    Ok(())
}
pub fn is_running(id: i32) -> bool {
    running()
        .lock()
        .expect("rathole manager mutex poisoned")
        .get(&id)
        .is_some_and(|instance| !instance.task.is_finished())
}

pub(crate) fn stage(
    active: &mut profiles::ActiveModel,
    config: ProfileConfig,
    at: Option<chrono::DateTime<chrono::FixedOffset>>,
) {
    active.activate_at = Set(at);
    if at.is_some() {
        active.pending_config = Set(Some(config));
    } else {
        active.name = Set(config.name);
        active.mode = Set(config.mode);
        active.config_toml = Set(config.config_toml);
        active.enabled = Set(config.enabled);
        active.pending_config = Set(None);
        active.last_error = Set(None);
    }
}

pub(crate) async fn apply(db: &DatabaseConnection, item: &profiles::Model) -> Result<()> {
    let result = if item.enabled {
        start(db, item).await
    } else {
        stop(item.id).await
    };
    if let Err(error) = &result {
        let mut active = item.clone().into_active_model();
        active.last_error = Set(Some(error.to_string()));
        active.update(db).await?;
    }
    result
}

// The lock also covers manual save, cancel and delete, so a superseded draft cannot be applied.
pub async fn activate_due(db: &DatabaseConnection) -> Result<(), DbErr> {
    let _guard = PROFILE_CHANGES.lock().await;
    let items = profiles::Entity::find()
        .filter(profiles::Column::ActivateAt.lte(Utc::now()))
        .all(db)
        .await?;
    for item in items {
        let mut active = item.clone().into_active_model();
        if let Some(config) = item.pending_config {
            stage(&mut active, config, None);
            active.updated_at = Set(Utc::now().fixed_offset());
            let current = active.update(db).await?;
            if let Err(error) = apply(db, &current).await {
                tracing::error!(profile_id = current.id, %error, "scheduled rathole configuration failed");
            }
        }
    }
    Ok(())
}

pub async fn start_enabled(db: DatabaseConnection) {
    // Restore the current revision. Overdue revisions are activated by the first timer tick.
    let guard = PROFILE_CHANGES.lock().await;
    match profiles::Entity::find()
        .filter(profiles::Column::Enabled.eq(true))
        .all(&db)
        .await
    {
        Ok(items) => {
            for item in items {
                if item.activate_at.is_some_and(|at| at <= Utc::now()) {
                    continue;
                }
                if let Err(error) = apply(&db, &item).await {
                    tracing::error!(profile_id = item.id, %error, "failed to restore rathole profile");
                }
            }
        }
        Err(error) => tracing::error!(%error, "cannot load enabled rathole profiles"),
    }
    drop(guard);
    tokio::spawn(async move {
        let mut ticks = tokio::time::interval(std::time::Duration::from_secs(1));
        ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            ticks.tick().await;
            if let Err(error) = activate_due(&db).await {
                tracing::error!(%error, "cannot process scheduled rathole configurations");
                tokio::time::sleep(std::time::Duration::from_secs(10)).await;
            }
        }
    });
}
