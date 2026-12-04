use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use loco_rs::environment::{resolve_from_env, Environment};
use sqlx::postgres::PgPoolOptions;
use std::{net::SocketAddr, path::PathBuf, str::FromStr};
use timefold_blog::{comments, config::BlogConfig};

#[derive(Parser)]
#[command(version, about = "时序手记 · 博客服务与内容维护")]
struct Args {
    #[arg(short = 'e', long, global = true)]
    environment: Option<String>,
    #[arg(long, global = true)]
    config_dir: Option<PathBuf>,
    #[command(subcommand)]
    command: Option<Command>,
}
#[derive(Subcommand)]
enum Command {
    /// 按 settings.blog 配置启动独立 HTTP 服务
    Serve,
    /// 导入 SQLiteStudio 的 blog_article Markdown 记录
    Import {
        file: PathBuf,
        #[arg(long)]
        dry_run: bool,
    },
    /// 建表、列出待审留言或审核留言
    Comments {
        #[command(subcommand)]
        action: Moderation,
    },
}
#[derive(Subcommand)]
enum Moderation {
    Init,
    List,
    Approve { id: i64 },
    Reject { id: i64 },
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt().with_target(false).init();
    let args = Args::parse();
    let env = Environment::from_str(&args.environment.unwrap_or_else(resolve_from_env))
        .expect("infallible environment name");
    let app = match args.config_dir {
        Some(dir) => env.load_from_folder(&dir),
        None => env.load(),
    }
    .context("无法加载后端环境配置")?;
    let blog = BlogConfig::from_settings(app.settings.as_ref())?;
    let command = args.command.unwrap_or(Command::Serve);
    if matches!(command, Command::Serve) && !blog.enabled {
        println!("博客已禁用（settings.blog.enabled=false）");
        return Ok(());
    }
    let db = PgPoolOptions::new()
        .max_connections(8)
        .connect(&app.database.uri)
        .await
        .context("无法连接内容管理数据库")?;
    match command {
        Command::Serve => {
            let router = timefold_blog::router(db, &blog).await?;
            let address = blog.address();
            let listener = tokio::net::TcpListener::bind(address)
                .await
                .with_context(|| format!("无法监听 {address}"))?;
            tracing::info!(%address,"blog listening");
            axum::serve(
                listener,
                router.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .with_graceful_shutdown(loco_rs::boot::shutdown_signal())
            .await?;
        }
        Command::Import { file, dry_run } => {
            timefold_blog::import::run(&db, &file, dry_run).await?
        }
        Command::Comments { action } => match action {
            Moderation::Init => {
                comments::init(&db).await?;
                println!("评论表已就绪");
            }
            Moderation::List => println!(
                "{}",
                serde_json::to_string_pretty(&comments::pending(&db).await?)?
            ),
            Moderation::Approve { id } | Moderation::Reject { id } => println!(
                "已处理 {}",
                comments::moderate(&db, id, matches!(action, Moderation::Approve { .. })).await?
            ),
        },
    }
    Ok(())
}
