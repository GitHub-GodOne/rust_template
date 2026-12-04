# 时序手记

博客使用 Rust、Axum 和 PostgreSQL。HTML 模板、CSS、浏览器脚本和图标在编译时嵌入 EXE。运行时需要可访问的内容管理数据库和后端环境配置文件。文章与栏目更新会在下一次请求时生效。

## 随后台启动

在后端使用的环境文件（例如 `config/development.yaml`）中配置。已有 `settings` 段时，将 `blog` 加入该段。修改后重启服务。

```yaml
settings:
  blog:
    enabled: true
    mode: integrated
    binding: "127.0.0.1"
    port: 5160
    public_url: "http://localhost:5160"
```

在仓库根目录执行下列命令。Windows 发布产物是 `target/release/gpt_images-cli.exe`。如果管理网页有改动，应先在 `frontend` 目录运行 `npm run build` 生成后台页面。博客页面由 Cargo 直接编入程序。

```powershell
cargo build --release --locked --bin gpt_images-cli
.\target\release\gpt_images-cli.exe start
```

`enabled: false` 关闭博客监听。缺少 `settings.blog` 默认关闭。当前仓库的开发配置启用了博客。管理后台与博客使用各自的端口，同一进程启动和退出。

## 独立 EXE

若希望单独重启或部署博客，在同一份配置中设 `enabled: true` 和 `mode: standalone`。后台会将博客端口留给独立进程。独立 EXE 也遵从启用开关。复制该程序和配置文件夹即可发布。

```powershell
cargo build --release --locked -p timefold-blog --bin gpt-images-blog
.\target\release\gpt-images-blog.exe --config-dir .\config --environment development serve
```

Linux 和 macOS 使用同名无扩展名程序。独立 EXE 通过 Loco 加载环境配置，默认读取当前工作目录的 `config`，支持 `LOCO_ENV`。数据库使用该文件的 `database.uri`；仓库模板支持 `DATABASE_URL`。部署到域名时，把 `public_url` 设为对外地址，用于 RSS、站点地图和文章规范链接。

## 文章与留言

首页位于 `http://localhost:5160/`。归档、RSS 和站点地图分别位于 `/archive`、`/feed.xml` 和 `/sitemap.xml`。已启用栏目中到达发布时间的已发布文章会出现在博客。日历按上海时区显示。

下面的维护命令可在博客关闭时运行。导入从 SQLiteStudio 导出的 `blog_article.mk_content` 读取 Markdown，按旧 ID 或相同标题与正文跳过重复项，整个导入在一个事务中完成。当前导出的源状态 1 表示发布，源日期按上海时间解释。

```powershell
.\target\release\gpt-images-blog.exe import .\sql.txt --dry-run
.\target\release\gpt-images-blog.exe import .\sql.txt
.\target\release\gpt-images-blog.exe comments init
.\target\release\gpt-images-blog.exe comments list
.\target\release\gpt-images-blog.exe comments approve 12
.\target\release\gpt-images-blog.exe comments reject 14
```

首次创建留言表后重启博客即可开放留言。留言经审核后公开。旧博客的文章、栏目和留言表可直接沿用。

## 测试

`cargo test --locked -p timefold-blog` 检查模板、配置、导入解析和 Markdown。配置好开发数据库后可运行 `cargo test --locked -p timefold-blog publication_filters_and_moderation -- --ignored`，它使用独立连接的临时表验证发布可见性和留言审核。
