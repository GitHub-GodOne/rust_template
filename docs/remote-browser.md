# 远程浏览器

从后台进入 **远程管理 → 远程浏览器**，或搜索交易码 `410611`。输入网址并按回车。没有填写协议时默认使用 HTTPS，访问只提供 HTTP 的服务时请写完整地址，例如 `http://127.0.0.1:8080/`。这里的 `127.0.0.1` 指运行后端的机器。在容器中部署时，它指后端所在的容器。

## 服务器准备

后端启动独立的 [Chromium 无头浏览器](https://developer.chrome.com/docs/automation-and-testing/headless)，把网页画面发回管理端。Linux 可以不安装桌面环境、VNC、Xvfb 或 WebDriver。浏览器安装在后端所在的系统或容器里，用户电脑无需安装插件。

页面会检测系统、CPU 架构、已安装的浏览器和可用的软件包管理器。未检测到浏览器且支持自动安装时，超级管理员可点击 **自动安装**，或输入网址后选择 **安装并访问**。安装在后台进行，返回页面后可查看进度。仅打开页面或检测环境不会安装软件。若没有安装入口，请检查登录权限和下表中的条件，也可以手动安装后点击 **重新检测**。

| 平台 | 自动安装条件与方式 |
| --- | --- |
| Debian | 主程序以 root 运行，使用 APT。优先安装 Chromium、可用的沙箱包和中文字体。缺少 Chromium 候选版本时尝试 Chrome |
| Ubuntu | 主程序以 root 运行，使用 APT 安装 Chrome 和中文字体。若现有源没有 Chrome，使用 Google 签名的软件包索引并校验签名密钥，须能访问 Google 的软件源且有对应架构的软件包 |
| Fedora、RHEL 系及 Alpine | 主程序以 root 运行，分别通过 DNF、APK 安装 Chromium，要求软件源提供该包。按需另装中文字体 |
| Windows | 优先检测 Edge、Chrome 和 Chromium。当前服务账号能使用 WinGet 时可安装 Google Chrome |
| macOS | 优先检测系统和用户 Applications 目录。非 root 账号可用 Homebrew 安装 Google Chrome |

Linux 允许以 **root 运行主程序**。首次启动浏览器时会创建禁止登录、密码锁定的专用系统账号 `gpt-browser`。每个浏览器实例使用独立的用户数据目录，清除继承的环境变量和附加组后以该账号启动。主程序权限不变。已使用普通账号运行时，浏览器直接沿用该账号。已有同名账号不符合要求、缺少账号管理工具、无法降权或浏览器沙箱不可用时，会提示错误，不会退回 root 启动浏览器。容器内也要允许创建账号、切换身份并运行浏览器沙箱。

如需指定浏览器，在启动后端前设置 `REMOTE_BROWSER_BIN`，值为可执行文件的绝对路径。此变量优先于自动检测。使用 systemd、launchd 或 Windows 服务时，把环境变量配置到实际启动后端的服务中，重启后端生效。

```bash
# Linux
export REMOTE_BROWSER_BIN=/usr/bin/chromium

# macOS 使用应用包里面的可执行文件
export REMOTE_BROWSER_BIN="/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
```

```powershell
# Windows PowerShell
$env:REMOTE_BROWSER_BIN = 'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe'
```

## 升级与授权

1. 从源码打包时，先构建管理端和博客前端，再构建 Rust 发布版。使用已打包的后端可跳过编译。
2. 新版启动时若开启 `auto_migrate`，会自动执行 `m20261216_000063_remote_browser`。关闭自动迁移的部署请使用同一环境配置运行 `gpt_images-cli db migrate`。已有数据库无需重新导入 fixtures。
3. 超级管理员可直接使用。其他角色需分配远程浏览器菜单、`system:remote_browser:list`（查看环境）和 `system:remote_browser:connect`（启动并使用）。仅授予查看权限的账号无法建立连接。启用远程二次验证后，按提示确认登录密码。

**仅授权给可信人员。** 网页由服务器发起访问，用户可以访问服务账号网络可达的站点，包括本机和内网服务。使用独立服务账号和网络访问策略限制可达范围，避免将敏感内部服务或云实例元数据暴露给浏览会话。建议使用 HTTPS 访问管理后台。无须对外开放浏览器调试端口。

## 操作与会话

- 电脑上可点击、滚动、输入中文、粘贴纯文本、前进、后退、刷新、停止加载和全屏。手机上滑动滚动网页，点选输入框后使用工具栏的键盘按钮调出软键盘。
- 点击标签栏的 **＋** 新建标签页，点击标签切换，点击标签上的叉号关闭。关闭最后一个标签会保留一个空白页。每个浏览器最多 16 个标签，同一实例的标签共享网站数据，只有当前标签传输画面。
- 点击电源图标查看 **管理与完全关闭浏览器**。数字是本人当前运行的浏览器实例数，不是标签页数或 Chrome 的子进程数。选择 **新建浏览器** 可以在独立配置中登录另一账号。每个后台进程同时最多 4 个实例，每个账号同时最多 3 个，最多保留 12 份配置。
- 点击 **断开连接**、关闭本地网页、刷新网页或连续 15 分钟无操作都会结束当前查看连接。默认保留浏览器进程 30 分钟，期间可以从列表恢复并继续操作。超过 30 分钟，后台关闭进程以释放内存。重新打开已保存的实例时会请求 Chromium 恢复上一次会话。站点登录、会话 Cookie、未提交内容和页面内存状态是否可恢复由浏览器和网站决定。
- 点击 **完全关闭 → 关闭并保留** 会立即退出所选浏览器进程并保存这份配置。选择 **关闭并清除** 会终止选中的实例并删除这份浏览器配置，包含登录状态、标签和网站数据。只想暂时离开时选择 **断开连接**。管理员可从 **在线会话 → 远程连接** 停止权限范围内的实例。
- 托管浏览器只支持 HTTP 和 HTTPS，自动取消网页对话框，不支持音频、选择服务器文件或下载。仅向可信用户授权。

### 浏览器设置

打开远程浏览器右上角的齿轮。偏好按登录账号保存。

| 设置 | 默认值 | 行为 |
| --- | --- | --- |
| 使用 CDP 远程浏览器 | 开 | 在服务器运行独立的无头 Chromium，通过 Chrome DevTools Protocol 控制网页和回传画面，不需要服务器桌面 |
| 自动恢复上次浏览器 | 开 | 再次进入页面时优先恢复上次实例。关闭后可以从浏览器列表手动恢复 |
| 断开后清除浏览数据 | 关 | 开启后自动恢复会关闭，断开时删除正在使用的实例及其网站数据。其余已保存的实例仍可单独清除 |

关闭 CDP 会停止本账号的托管浏览器，启用期间才能签发 CDP 连接票据。可使用已授权的 **VNC** 或 **RDP** 连接图形桌面，手动打开桌面浏览器。其标签和数据由该桌面管理。只有无头环境且未配置远程桌面的服务器需要开启 CDP。网站可能依据[浏览器自动化标志](https://developer.mozilla.org/en-US/docs/Web/API/Navigator/webdriver)、网络或其他信息判断访问环境，切换方式不保证网站一定允许访问。

保留的浏览数据按用户 UUID 和实例 UUID 分目录存放在后端主机。Windows 使用 `%LOCALAPPDATA%\gpt-images\remote-browser`，Linux root 服务使用 `/var/lib/gpt-images/remote-browser`，其他 Unix 账号使用 `~/.local/share/gpt-images/remote-browser`。请保护目录权限，勿公开托管。容器部署需要持久化该目录。偏好通过原有 `user_preferences` 表保存，服务器间不会自动同步浏览器数据。旧版断开时已删除的临时配置无法追回。

## 接口与排查

Swagger 分组为 `admin-remote-browser`。

| 请求 | 用途 |
| --- | --- |
| `GET /api/admin/remote-browser/status` | 查看服务器平台、浏览器名称和检测结果，不启动进程 |
| `POST /api/admin/remote-browser/install` | 超级管理员通过网页会话发起安装，按远程操作策略验证身份。通过状态接口查看安装结果 |
| `GET /api/admin/remote-browser/workspace` | 本人偏好与实例清单，不返回访问地址和 Cookie |
| `PUT /api/admin/remote-browser/settings` | 保存 `cdp`、`restore`、`clear_on_disconnect` 布尔设置 |
| `POST /api/admin/remote-browser/instances/{id}/close` | 关闭指定实例并保留数据，开启断开清除的实例不允许此操作 |
| `DELETE /api/admin/remote-browser/instances/{id}` | 关闭并清除指定实例，运行中的实例异步释放 |
| `POST /api/admin/remote-browser/tickets` | 使用网页登录申请一次性票据，45 秒有效。用查询参数 `instance_id` 选择已有实例，留空新建 |
| `GET /api/admin/remote-browser/ws` | 通过 WebSocket 建立连接，子协议为 `remote-browser-v1` 和 `ticket.<票据>` |

反向代理需要支持 WebSocket 升级并保留 `Sec-WebSocket-Protocol`，不要记录该请求头的值。使用多个后端进程时，应把同一用户的票据申请和 WebSocket 连接路由到同一个进程。收到 `ready` 后客户端发送导航和键鼠事件，服务端返回 JPEG 二进制画面和 JSON 状态消息。

| 现象 | 检查方法 |
| --- | --- |
| 未检测到浏览器 | 确认服务账号有权运行指定文件，路径指向可执行文件，移除过期的 `REMOTE_BROWSER_BIN` 设置 |
| 启动失败 | 检查账号、沙箱、依赖库、临时目录权限。若受限软件包看不到同一个临时目录，请改用系统原生包。在日志管理的「流水号排查」中输入提示末尾的会话编号，查看启动、失败和关闭记录。失败时会记录阶段和可用的系统错误码或进程退出码 |
| 网页打不开 | 检查服务器的 DNS、网络访问权限和目标站点证书。只支持 HTTP 的站点须显式填写 `http://` |
| 连接很快断开 | 检查反向代理升级头、登录状态、账号权限和并发会话数。操作日志按 `remote_browser` 和会话编号查找打开、关闭记录 |

Windows 管理员启动后台时，Chrome 可能自动以普通权限重新启动。后台会校验启动器与新进程的父子关系、程序路径、无头模式和会话目录，继续等待新进程就绪。无需关闭 UAC 或浏览器沙箱。

新版的远程浏览器会话用同一个流水号关联打开、失败和关闭记录。旧版会话可在操作日志里用编号搜索消息，但无法补回未记录的退出原因。错误日志不记录访问网址、网页内容或输入内容。

开发环境可在构建前端后运行专项测试。测试只访问随机回环端口上的示例网页，不连接业务数据库。也可在 GitHub Actions 手动运行 [Remote browser smoke test](../.github/workflows/remote-browser.yaml)，在 Linux、Windows、macOS 三个平台分别检查浏览器发现、启动、导航和画面返回。

```bash
# Linux 在未设置显示环境的条件下启动实际浏览器
env -u DISPLAY -u WAYLAND_DISPLAY cargo test --locked --lib remote_browser -- --include-ignored

# Windows 或 macOS
cargo test --locked --lib remote_browser -- --include-ignored
```
