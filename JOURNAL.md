# 博客站点管理

Rust 模块位于 `src/journal/`，公开页面位于 `frontend/journal/`。后台与读者站点共用主工程、数据库和迁移。一个后台进程可同时运行多个博客，每个端口只提供对应博客的公开页面和读者接口。

## 从旧版本升级

1. 备份 PostgreSQL 数据库和运行配置。停止旧版后台及旧版独立博客，避免同时运行新旧数据结构。
2. 使用与旧后台相同的配置目录、环境和数据库运行新版。若 `database.auto_migrate` 已开启，直接启动会自动迁移。关闭时需先执行 `.\target\release\gpt_images-cli.exe db migrate`。使用 B 版时将命令里的文件名替换为 `gpt_images-cli-b.exe`。
3. 迁移 `m20261215_000062_blog_sites` 将原栏目、文章划入站点 1，保留原文章 ID、评论和阅读量，把原主题转入 `blog_sites`。无需重新导入文章或重置数据库。升级后回退旧程序需要先恢复兼容的数据库结构。存在其他站点时回滚迁移会被拒绝。

## 创建第二个站点

在「系统管理 → 内容管理 → 博客站点」选择「新建博客」。站点管理要求超级管理员和文章更新权限，按系统安全策略确认密码。名称最多 80 字，默认监听 `127.0.0.1`。例如让默认博客使用 5160，新建博客使用 5161。端口不能和后台或其他博客重复，停用的站点仍保留端口分配。

- 集成运行时，启用站点会先尝试监听。失败时保留原配置和原端口。在站点列表可编辑、停用、访问或删除空站点。默认站点只能停用。更改同一端口的监听 IP 遇到占用时，可先停用，再修改并启用。
- 新站点初始为空。切换页面上方的站点选择器，先建栏目，再发布 Markdown 文章。两站可以使用相同的栏目标识和文章短链接。查询、日历、评论审核、阅读量、主题、RSS 和站点地图均按站点独立。具有内容权限的后台用户可以切换站点，权限仍按原后台角色管理。
- 反向代理应把不同域名转发到各自的本地端口，并填写相应的公开地址，例如 `https://notes.example.com`。地址只包含协议、域名和可选端口。未填写时 RSS 和站点地图使用 `http://localhost:端口`。
- 后台以「运行中」「已停用」或错误信息显示集成站点状态。独立进程的实际状态需在该进程上查看。

## 构建与启动

从仓库根目录执行。两个前端分别安装依赖，构建产物都嵌入主程序。发布时保留程序、环境配置和配置引用的运行文件。

```powershell
npm --prefix frontend ci
npm --prefix frontend/journal ci
npm --prefix frontend run build:all
cargo build --release --locked --bin gpt_images-cli
.\target\release\gpt_images-cli.exe start
```

默认采用集成模式。可在当前环境配置的 `settings` 下设置以下初始值。

```yaml
settings:
  blog:
    mode: integrated
    enabled: true
    binding: "127.0.0.1"
    port: 5160
    public_url: "http://localhost:5160"
```

`mode` 决定所有博客的运行方式。其余字段仅用于尚未在后台保存过监听配置的默认站点。首次编辑并保存默认站点后，站点表接管其监听配置。各站可分别启停。若需要单独进程承载所有博客，将 `mode` 改为 `standalone` 后重启后台，再用同一个主工程构建和启动读者进程。它每 3 秒读取一次站点配置。

```powershell
cargo build --release --locked --bin gpt-images-blog
.\target\release\gpt-images-blog.exe --config-dir .\config --environment development serve
```

## Swagger 与请求示例

在后台打开接口文档，或按文档访问策略访问 `/swagger-ui` 和 `/api-docs/openapi.json`。管理接口使用后台端口和 Bearer 令牌。读者接口使用博客端口，Swagger 的 `blogOrigin` 应填写实际站点根地址。浏览器跨域限制可能阻止直接调试，亦可用下面的命令验证。

| 分组 | 接口 | 说明 |
| --- | --- | --- |
| admin-content | `GET /api/admin/blog-sites`、`POST /api/admin/blog-sites` | 列表、创建 |
| admin-content | `PUT /api/admin/blog-sites/{id}`、`DELETE /api/admin/blog-sites/{id}` | 修改完整配置、删除空站 |
| admin-content | `/api/admin/content-categories`、`/api/admin/content-articles` | 栏目与文章的增删改查、发布与归档 |
| admin-content | `/api/admin/blog-appearance`、`/api/admin/blog-comments` | 主题、评论及审核 |
| blog-public | `GET /api/site`、`GET /api/journal`、`GET /api/archive` | 站点概况、筛选与归档 |
| blog-public | `GET /api/articles/{slug}`、`POST /api/articles/{slug}/comments` | 阅读、留言 |
| blog-public | `/feed.xml`、`/sitemap.xml`、`/robots.txt` | 订阅和搜索引擎入口 |

内容、外观和评论接口的 `site_id` 放在 URL 查询参数中，带 JSON 的保存、审核请求也可在正文中传入同名字段，两处同时提供时必须一致。省略时只访问站点 1。公开接口按实际监听端口选择站点，客户端无法通过 `site_id` 改变站点。

```powershell
$admin = "http://localhost:5155/api/admin"
$auth = @{ Authorization = "Bearer $env:ADMIN_TOKEN" }
Invoke-RestMethod "$admin/blog-sites" -Headers $auth
Invoke-RestMethod "$admin/content-articles?site_id=2&page=1&page_size=10" -Headers $auth
Invoke-RestMethod "http://localhost:5161/api/journal"
```

如果需要通过接口新建站点，使用已通过近期密码确认的管理员会话，并选择空闲端口。下面的 PowerShell 示例读取新站点真实 ID，避免假定编号连续。

```powershell
$admin = "http://localhost:5155/api/admin"
$auth = @{ Authorization = "Bearer $env:ADMIN_TOKEN" }
$site = @{
  name = "Engineering"
  binding = "127.0.0.1"
  port = 5161
  enabled = $true
} | ConvertTo-Json
$created = Invoke-RestMethod "$admin/blog-sites" -Method Post -Headers $auth -ContentType "application/json" -Body $site
$siteId = $created.data.id
Invoke-RestMethod "$admin/content-categories?site_id=$siteId" -Headers $auth
```

同站短链接冲突返回 HTTP 400 和 `BLOG_SLUG_EXISTS`。访问不属于所选站点的栏目、文章或评论返回 HTTP 404。后台修改监听失败时保留原配置，可检查站点页和服务器日志中的站点 ID、IP 及端口。

## 发布、审核与换肤

- 在网页后台进入「内容管理 → 文章」，新建或编辑 Markdown 文章并发布。启用栏目内已到发布时间的文章会进入首页、归档、搜索和 RSS。将栏目标识设为 `projects` 可维护「项目」页面，将文章标识设为 `about` 可维护「关于我」正文。
- 读者在文章底部留言。管理员在「内容管理 → 评论」查看待审内容、按文章或作者搜索、通过或拒绝。审核通过的留言才会公开。
- 在「内容管理 → 博客外观」选中主题并保存。数据库记录当前站点的选择，读者刷新页面或切回浏览器窗口后即可看到新布局。读者自选的明暗外观保存在各自浏览器中。

| 内置主题 | 首页 | 归档与正文 |
| --- | --- | --- |
| 山间手记 | 大图精选、手记列表、时钟与日历侧栏 | 按年索引，封面与正文分区 |
| 光影画廊 | 暖色摄影网格 | 按月相册、大图阅读 |
| 开发日志 | 等宽时间线 | 目录树、文件式阅读 |
| 墨页技术志 | 摘要文章流和右侧索引 | 按年归档、正文目录 |
| 快讯工坊 | 金黄色刊头、紧凑缩略图列表 | 按栏目索引、单栏正文 |
| 林间放映室 | 森林横幅、单列照片卡 | 按月年册、全宽文章封面 |
| 月下花园 | 月夜温室插画、按日手记与日历 | 月度时间轴、宽栏正文与目录 |

四套新主题的布局参考依次为 [Lundrea](https://ymiir.asia/)、[快看](https://kuaikan.ink/)、[七米蓝](https://www.chirmyram.top/) 和 [CC 的数字花园](https://cyrus19.cc/)。月下花园的原创封面与其他内置图片一同打包。[图片来源与生成提示词](frontend/journal/public/images/CREDITS.md)

公开入口包括 `/`、`/archive`、`/projects`、`/about`、`/articles/{slug}`、`/feed.xml`、`/sitemap.xml`。访问 `/api/site` 可查看当前主题标识。

## 开发一个主题

1. 在 `frontend/journal/src/themes/` 新建模块，例如 `Notebook.tsx`，并在模块中导入自己的 CSS。按该目录的 `registry.ts` 接口导出默认对象，提供 `Home`、`Archive`、`Article`、`Mark` 和 `imprint`。可复用 `frontend/journal/src/components/` 下的筛选、分页、正文与留言组件。
2. 在 `src/journal/themes.json` 追加主题标识、中文名称和简介。标识使用模块文件名的小写形式，例如 `notebook`。以 `:root[data-theme="notebook"]` 限定主题的 CSS 变量。管理后台与 Rust 接口读取同一份清单。
3. 在 `frontend/public/blog-themes/` 放入以主题标识命名的 WebP 首页缩略图（宽高比 1120:730）。
4. 重新构建前端和所部署的 EXE。在后台选择已打包的主题即可生效。开发阶段可运行 `npm --prefix frontend/journal run dev`，Vite 将 API 转发到本地博客服务。

## 旧文章导入与命令行审核

指定站点 ID，省略时使用默认站点 1。从 SQLiteStudio 导出的 `blog_article.mk_content` 读取 Markdown，可先预览再导入。导入会跳过重复记录。

```powershell
.\target\release\gpt-images-blog.exe --site-id 2 import .\sql.txt --dry-run
.\target\release\gpt-images-blog.exe --site-id 2 import .\sql.txt
.\target\release\gpt-images-blog.exe --site-id 2 comments list
.\target\release\gpt-images-blog.exe --site-id 2 comments approve 12
.\target\release\gpt-images-blog.exe --site-id 2 comments reject 14
```

## 检查

以下数据库测试请使用专用、可丢弃的 PostgreSQL 数据库。请求测试会重建测试库中的表，切勿将 `DATABASE_URL` 指向有业务数据的数据库。

```powershell
cargo test --locked --test journal_themes
cargo test --locked --test mod requests::blog::
cargo test --locked --lib journal:: -- --include-ignored
```
