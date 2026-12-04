# 时序手记

`blog` 是使用 Loco 的 PostgreSQL / clientside 脚手架生成的 Rust 微服务。独立 EXE 和随主程序启动的博客使用同一组公开路由、数据库迁移和前端资源。`front` 使用 React、TypeScript、Vite、Tailwind CSS 和 Lucide。

## 运行和发布

以下命令以仓库根目录为工作目录。打包前编译前端，Rust 会把生成的 HTML、JS、CSS、字体或图片资源嵌入二进制文件。发布时携带程序、环境配置，以及该配置引用的运行文件。博客运行依赖 PostgreSQL，读者页面使用的默认封面已打包。

```powershell
npm --prefix blog/front ci
npm --prefix blog/front run build
npm --prefix frontend ci
npm --prefix frontend run build
cargo build --release --locked -p gpt_images --bin gpt_images-cli -p timefold-blog --bin gpt-images-blog
```

仅打包独立博客时，执行前两条前端命令，然后执行 `cargo build --release --locked -p timefold-blog --bin gpt-images-blog`。Windows 产物在 `target/release/`，Linux、macOS 使用同名无扩展名程序。

在环境配置（如 `config/development.yaml`）已有的 `settings` 下填写：

```yaml
settings:
  blog:
    enabled: true
    mode: integrated
    binding: "127.0.0.1"
    port: 5160
    public_url: "http://localhost:5160"
```

| 启动方式 | 配置与命令 |
| --- | --- |
| 随后台启动 | `mode: integrated`，运行 `.\target\release\gpt_images-cli.exe start`。开发环境中后台监听 5155，博客监听 5160，共用数据库连接池。 |
| 独立启动 | `mode: standalone`，运行 `.\target\release\gpt-images-blog.exe --config-dir .\config --environment development serve`。此时后台可单独启动，博客占用配置中的端口。 |
| 关闭博客 | `enabled: false`，重启对应程序。 |

环境配置的 `database.uri` 指向与内容管理相同的 PostgreSQL 数据库。`auto_migrate: true` 时 Loco 在启动时应用项目迁移。独立运行时可用 `--config-dir` 指定任意配置目录，默认查找工作目录下的 `config`。对外发布时将 `public_url` 设置为浏览器实际访问的域名，用于 RSS 和站点地图。

## 发布、审核与换肤

- 在网页后台进入「内容管理 → 文章」，新建或编辑 Markdown 文章并发布。启用栏目内已到发布时间的文章会进入首页、归档、搜索和 RSS。将栏目标识设为 `projects` 可维护「项目」页面，将文章标识设为 `about` 可维护「关于我」正文。
- 读者在文章底部留言。管理员在「内容管理 → 评论」查看待审内容、按文章或作者搜索、通过或拒绝。审核通过的留言才会公开。
- 在「内容管理 → 博客外观」选中主题并保存。数据库记录全站选择，读者刷新页面或切回浏览器窗口后即可看到新布局。读者自选的明暗外观保存在各自浏览器中。

| 内置主题 | 首页 | 归档与正文 |
| --- | --- | --- |
| 山间手记 | 大图精选、手记列表、时钟与日历侧栏 | 按年索引，封面与正文分区 |
| 光影画廊 | 暖色摄影网格 | 按月相册、大图阅读 |
| 开发日志 | 等宽时间线 | 目录树、文件式阅读 |
| 墨页技术志 | 摘要文章流和右侧索引 | 按年归档、正文目录 |
| 快讯工坊 | 金黄色刊头、紧凑缩略图列表 | 按栏目索引、单栏正文 |
| 林间放映室 | 森林横幅、单列照片卡 | 按月年册、全宽文章封面 |
| 月下花园 | 月夜温室插画、按日手记与日历 | 月度时间轴、宽栏正文与目录 |

四套新主题的布局参考依次为 [Lundrea](https://ymiir.asia/)、[快看](https://kuaikan.ink/)、[七米蓝](https://www.chirmyram.top/) 和 [CC 的数字花园](https://cyrus19.cc/)。月下花园的原创封面与其他内置图片一同打包。[图片来源与生成提示词](front/public/images/CREDITS.md)

公开入口包括 `/`、`/archive`、`/projects`、`/about`、`/articles/{slug}`、`/feed.xml`、`/sitemap.xml`。访问 `/api/site` 可查看当前主题标识。

## 开发一个主题

1. 在 `front/src/themes/` 新建模块，例如 `Notebook.tsx`，并在模块中导入自己的 CSS。按该目录的 `registry.ts` 接口导出默认对象，提供 `Home`、`Archive`、`Article`、`Mark` 和 `imprint`。可复用 `front/src/components/` 下的筛选、分页、正文与留言组件。
2. 在 `themes.json` 追加主题标识、中文名称和简介。标识使用模块文件名的小写形式，例如 `notebook`。以 `:root[data-theme="notebook"]` 限定主题的 CSS 变量。管理后台与 Rust 接口读取同一份清单。
3. 在 `../frontend/public/blog-themes/` 放入以主题标识命名的 WebP 首页缩略图（宽高比 1120:730）。
4. 重新构建前端和所部署的 EXE。在后台选择已打包的主题即可生效。开发阶段可运行 `npm --prefix blog/front run dev`，Vite 将 API 转发到本地博客服务。

## 旧文章导入与命令行审核

从 SQLiteStudio 导出的 `blog_article.mk_content` 读取 Markdown，可先预览再导入。导入会跳过重复记录。

```powershell
.\target\release\gpt-images-blog.exe import .\sql.txt --dry-run
.\target\release\gpt-images-blog.exe import .\sql.txt
.\target\release\gpt-images-blog.exe comments list
.\target\release\gpt-images-blog.exe comments approve 12
.\target\release\gpt-images-blog.exe comments reject 14
```

## 检查

```powershell
npm --prefix blog/front run build
cargo test --locked -p timefold-blog
cargo test --locked -p timefold-blog publication_filters_and_moderation -- --ignored
```

最后一条连接开发配置指定的数据库，使用连接私有的 PostgreSQL 临时表验证文章可见性、分页、阅读量和留言审核。连接关闭后临时表自动释放。
