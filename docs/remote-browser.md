# 远程浏览器

从后台进入 **远程管理 → 远程浏览器**，或搜索交易码 `410611`。输入网址并按回车。没有填写协议时默认使用 HTTPS，访问只提供 HTTP 的服务时请写完整地址，例如 `http://127.0.0.1:8080/`。这里的 `127.0.0.1` 指运行后端的机器。在容器中部署时，它指后端所在的容器。

## 服务器准备

未保存过设置的账号默认使用 **普通图形浏览器**。已有账号保留保存的选择。点击右上角齿轮可以切换模式。

- **Linux 图形模式** 以低权限运行 Chromium、Chrome 或 Edge。每个实例有独立的 [Xvfb 虚拟屏幕](https://manpages.ubuntu.com/manpages/jammy/man1/Xserver.1.html)和 Xauthority 认证文件，使用 xdotool 定位窗口。网页显示浏览器原生地址栏、窗口和标签页，无须安装桌面环境。此模式不启动 CDP 调试端口。画面经 [x11vnc 的 inetd 模式](https://manpages.debian.org/trixie/x11vnc/x11vnc.1.en.html)和已认证的 WebSocket 传输，不需要开放 VNC 端口。
- **Windows 图形模式** 在已登录的交互式桌面打开浏览器，使用 [PrintWindow](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-printwindow) 采集本次浏览器进程的窗口，键鼠消息只发送到通过进程校验的窗口。请勿最小化。以系统服务运行且无法访问交互桌面时，请在设置中选择无头 CDP。
- **macOS 图形模式** 要求 macOS 14 及以上，使用 [ScreenCaptureKit](https://developer.apple.com/documentation/screencapturekit/scscreenshotmanager) 采集指定窗口，并通过 [CGEventPostToPid](https://developer.apple.com/documentation/coregraphics/cgevent/posttopid(_:)) 将键鼠事件发给浏览器进程。请在「系统设置 → 隐私与安全性」中为实际启动程序授予屏幕录制和辅助功能权限，重新启动后端。编译时需要包含 macOS 14 API 的 Xcode SDK。
- **三种系统的普通图形模式都不启动 CDP**。Windows 和 macOS 的浏览器在本机可见。本机操作会影响会话，其他应用及独立系统弹窗不会随主窗口传输，部分组合键可能不可用。窗口不可用时会报错，不会自动回退到全屏采集或 CDP。
- **无头 CDP** 使用 [Chromium Headless](https://developer.chrome.com/docs/automation-and-testing/headless) 和项目内置的多标签工具栏，无须 Xvfb。适用于所有支持的平台。

Linux 缺少图形组件时，超级管理员首次选择「安装并访问」会自动安装并继续打开网址。浏览器已经安装或显式设置了有效的 `REMOTE_BROWSER_BIN` 时也可以只补装显示组件。自动安装遵循现有的超级管理员网页登录和二次验证规则。系统软件源不可用时可手动安装，或选择无头 CDP。

```bash
# Ubuntu / Debian
sudo apt-get update
sudo apt-get install -y --no-install-recommends xvfb x11vnc xdotool

# Fedora / RHEL 系，需要软件源提供相应的包
sudo dnf install -y xorg-x11-server-Xvfb x11vnc xdotool

# Alpine
sudo apk add --no-cache xvfb x11vnc xdotool
```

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
- 在 VNC、SSH、RDP 或远程浏览器里按全屏按钮，或按默认快捷键 **Ctrl + Alt + Shift + F**（macOS 为 **⌘ + Option + Shift + F**）进入浏览器原生全屏，按 **Esc** 或再次点击全屏按钮退出。浏览器不支持或禁止全屏时，自动改为铺满网页可视区域。
- 点击标签栏的 **＋** 新建标签页，点击标签切换，点击标签上的叉号关闭。图形模式下标签和窗口由浏览器管理，关掉最后一个窗口会结束进程。CDP 工具栏关闭最后一个标签会保留一个空白页，最多 16 个标签，同一实例的标签共享网站数据，只有当前标签传输画面。
- 点击电源图标查看 **管理与完全关闭浏览器**。数字是本人当前运行的浏览器实例数，不是标签页数或 Chrome 的子进程数。选择 **新建浏览器** 可以在独立配置中登录另一账号。每个后台进程同时最多 4 个实例，每个账号同时最多 3 个，最多保留 12 份配置。
- 点击 **断开连接**、关闭本地网页、刷新网页或连续 15 分钟无操作都会结束当前查看连接。默认保留浏览器进程 30 分钟，期间可以从列表恢复并继续操作。超过 30 分钟，后台关闭进程以释放内存。重新打开已保存的实例时会请求 Chromium 恢复上一次会话。站点登录、会话 Cookie、未提交内容和页面内存状态是否可恢复由浏览器和网站决定。
- 点击 **完全关闭 → 关闭并保留** 会立即退出所选浏览器进程并保存这份配置。选择 **关闭并清除** 会终止选中的实例并删除这份浏览器配置，包含登录状态、标签和网站数据。只想暂时离开时选择 **断开连接**。管理员可从 **在线会话 → 远程连接** 停止权限范围内的实例。
- 项目地址栏只接受 HTTP 和 HTTPS。CDP 模式会拦截文件选择和网页对话框。图形模式可以使用浏览器原生界面，可能看到该系统账号可访问的文件。虚拟显示隔离不等于文件系统隔离。请仅向可信操作员授权，多租户间需要强隔离时应分开部署。

### 浏览器设置

打开远程浏览器右上角的齿轮。偏好按登录账号保存。

| 设置 | 默认值 | 行为 |
| --- | --- | --- |
| 浏览器模式 | 普通图形浏览器 | 也可选择无头 CDP |
| 独立代理 | 留空直连 | 仅本账号的浏览器和网络诊断使用，不改变系统代理 |
| 自动恢复上次浏览器 | 开 | 再次进入页面时优先恢复上次实例。关闭后可以从浏览器列表手动恢复 |
| 断开后清除浏览数据 | 关 | 开启后自动恢复会关闭，断开时删除正在使用的实例及其网站数据。其余已保存的实例仍可单独清除 |

切换模式或代理会关闭本人运行中的实例，使下次启动使用新设置。若不想清除网站数据，请先关闭「断开后清除浏览数据」。此设置不会更改其他用户的配置。站点授权还受账号、网络、地区和站点策略影响，切换模式不保证第三方登录一定成功。

### 代理与网络诊断

在齿轮中填写单个代理地址，如 `http://127.0.0.1:7890`、`https://proxy.example.com:443` 或 `socks5://127.0.0.1:1080`。端口必填，不接受 URL 内的账号、密码或路径。留空表示直连。代理地址中的本机指部署浏览器的服务器。[Chromium 代理规则](https://chromium.googlesource.com/chromium/src/+/main/net/docs/proxy.md)对回环地址等目标有内置例外。

点击工具栏的 **网络诊断 → 开始检测**。后台按本人已保存的网络设置，向 Cloudflare 及 Meta 的开发者、登录、API 站点根路径并发发送 HTTPS HEAD 请求，最多等待 8 秒。不探测当前页面地址，不携带浏览器 Cookie 或授权码，不跟随重定向。面板显示域名、耗时、HTTP 状态或超时、DNS、TLS、代理等错误类别。收到 401、403、405 等也说明站点有响应，不能判断账号已获授权。检测由服务端 HTTP 客户端执行，不能代替浏览器实际登录测试。

保留的浏览数据按用户 UUID 和实例 UUID 分目录存放在后端主机。Windows 使用 `%LOCALAPPDATA%\gpt-images\remote-browser`，Linux root 服务使用 `/var/lib/gpt-images/remote-browser`，其他 Unix 账号使用 `~/.local/share/gpt-images/remote-browser`。请保护目录权限，勿公开托管。容器部署需要持久化该目录。偏好通过原有 `user_preferences` 表保存，服务器间不会自动同步浏览器数据。旧版断开时已删除的临时配置无法追回。

## 接口与排查

Swagger 分组为 `admin-remote-browser`。

| 请求 | 用途 |
| --- | --- |
| `GET /api/admin/remote-browser/status` | 查看服务器平台、浏览器名称和检测结果，不启动进程 |
| `POST /api/admin/remote-browser/install` | 超级管理员通过网页会话发起安装，按远程操作策略验证身份。通过状态接口查看安装结果 |
| `GET /api/admin/remote-browser/workspace` | 本人偏好与实例清单，不返回访问地址和 Cookie |
| `PUT /api/admin/remote-browser/settings` | 保存 `cdp`（false 为图形模式）、`proxy`、`restore`、`clear_on_disconnect` |
| `POST /api/admin/remote-browser/diagnostics` | 按本人已保存的网络设置检测固定站点，返回耗时和响应状态 |
| `POST /api/admin/remote-browser/instances/{id}/close` | 关闭指定实例并保留数据，开启断开清除的实例不允许此操作 |
| `DELETE /api/admin/remote-browser/instances/{id}` | 关闭并清除指定实例，运行中的实例异步释放 |
| `POST /api/admin/remote-browser/tickets` | 使用网页登录申请一次性票据，45 秒有效。用查询参数 `instance_id` 选择已有实例，留空新建 |
| `GET /api/admin/remote-browser/ws` | 通过 WebSocket 建立连接，子协议为 `remote-browser-v1` 和 `ticket.<票据>` |

反向代理需要支持 WebSocket 升级并保留 `Sec-WebSocket-Protocol`，不要记录该请求头的值。使用多个后端进程时，应把同一用户的票据申请和 WebSocket 连接路由到同一个进程。CDP 模式用 `ready` 表示就绪。Windows 和 macOS 的原生窗口就绪事件是 `window`，两者均传输 JPEG 帧。原生窗口只在首次启动时接受初始地址，重连后使用浏览器自身的地址栏。Linux 的 `graphical` 事件需要回复 `display_ready`，随后使用二进制 RFB 帧。

| 现象 | 检查方法 |
| --- | --- |
| 无法采集浏览器窗口 | 检查桌面登录、窗口是否最小化和本机录屏授权。若后端在 Windows 服务会话中运行，可切换至无头 CDP |
| 未检测到浏览器 | 确认服务账号有权运行指定文件，路径指向可执行文件，移除过期的 `REMOTE_BROWSER_BIN` 设置 |
| 启动失败 | 检查账号、沙箱、依赖库、临时目录权限。若受限软件包看不到同一个临时目录，请改用系统原生包。在日志管理的「流水号排查」中输入提示末尾的会话编号，查看启动、失败和关闭记录。失败时会记录阶段和可用的系统错误码或进程退出码 |
| 网页打不开 | 检查服务器的 DNS、网络访问权限和目标站点证书。只支持 HTTP 的站点须显式填写 `http://` |
| 连接很快断开 | 检查反向代理升级头、登录状态、账号权限和并发会话数。操作日志按 `remote_browser` 和会话编号查找打开、关闭记录 |

Linux 下浏览器的套接字和运行时文件使用每个进程独立的短目录 `/tmp/gbr-*`，退出时清理。持久配置和 Cookie 仍保留在原账号的实例目录中。请确保服务能在 `/tmp` 创建目录。Chrome 的[实例套接字](https://github.com/chromium/chromium/blob/main/chrome/browser/process_singleton_posix.cc)路径受 [Linux Unix 域套接字路径长度](https://man7.org/linux/man-pages/man7/unix.7.html)限制，不要把 `TMPDIR` 设为包含两个 UUID 的长路径。

新版 Linux 日志保留终止信号编号以及能识别的启动错误类别。日志提示套接字路径过长时，请确认运行的是包含短目录修复的后端。如果只记录了信号编号，可按故障发生时间检查内核日志，核对是否有内存不足或沙箱拒绝记录。仅凭信号编号无法确定具体原因。

Windows 管理员启动后台时，Chrome 可能自动以普通权限重新启动。后台会校验启动器与新进程的父子关系、程序路径、无头模式和会话目录，继续等待新进程就绪。无需关闭 UAC 或浏览器沙箱。

新版的远程浏览器会话用同一个流水号关联打开、失败和关闭记录。旧版会话可在操作日志里用编号搜索消息，但无法补回未记录的退出原因。错误日志不记录访问网址、网页内容或输入内容。

开发环境可在构建前端后运行专项测试。Linux 图形测试依赖上述三个图形组件及可用的 Chrome 或 Chromium。Windows 和 macOS 原生窗口测试需要已授权的交互桌面，托管 CI 跳过该项。测试使用本机测试代理和临时配置，不连接业务数据库。也可在 GitHub Actions 手动运行 [Remote browser smoke test](../.github/workflows/remote-browser.yaml)，在 Linux、Windows、macOS 三个平台分别检查浏览器发现、启动、导航和画面返回。

```bash
# Linux 在未设置显示环境的条件下启动实际浏览器
env -u DISPLAY -u WAYLAND_DISPLAY cargo test --locked --lib remote_browser -- --include-ignored

# Windows 或 macOS
cargo test --locked --lib remote_browser -- --include-ignored
```
