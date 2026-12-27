# Welcome to Loco :train:

[Loco](https://loco.rs) is a web and API framework running on Rust.

This is the **SaaS starter** which includes a `User` model and authentication based on JWT.
It also include configuration sections that help you pick either a frontend or a server-side template set up for your fullstack server.


## 聊天与数据权限

网页版在线聊天并排显示好友和会话时，可拖动中间的分隔线调整宽度，点击线上箭头收起或展开好友列表。分隔线获得焦点后也可用左右方向键调宽。布局按账号保存在当前浏览器。

打开右上角头像菜单中的 **快捷键设置**，点击某项的组合键并按下新组合，最后点击 **保存**。可清除单项绑定、关闭全部快捷键或恢复默认。设置跟随登录账号。除常用操作外，还可以绑定有权访问的菜单页面，以及当前页面共用工具栏提供的操作。

默认组合以 **Ctrl + Alt + Shift** 开头，macOS 使用 **⌘ + Option + Shift**。最后一个键分别为 **K** 搜索菜单、**M** 折叠导航、**L** 切换中英文、**D** 显隐 Dock、**F** 切换当前 VNC、SSH、RDP 或远程浏览器的原生全屏、**C** 折叠聊天好友列表。

在网页后台的 **系统设置 → 在线聊天** 调整消息字数，在 **系统设置 → 数据隔离** 指定各角色可读取的个人记录。配置步骤和各模块的执行范围见[后台数据隔离说明](docs/data-isolation.md)。

## Quick Start

在网页后台的「静态托管」中新建或编辑站点。「URL 路径」使用后台原有端口，例如 `http://localhost:5155/docs/`。要让同一目录同时提供本机入口，可将「本机监听端口」设为 `8088`，将「本机 URL 路径」设为 `/` 或 `/manual`，然后在服务器上打开 `http://127.0.0.1:8088/` 或 `http://127.0.0.1:8088/manual/`。两个入口共用首页、目录列表、密码保护和缓存设置。

保存后立即生效，重启后自动恢复。多个站点可以在同一本机端口使用不同路径。清空本机端口即可关闭该站点的本机入口；停用站点会同时关闭它的两个入口。

桌面客户端与网页后台支持按六位交易码搜索菜单，例如 `410201` 为用户管理、`410202` 为角色管理。出现错误时可复制弹窗流水号，查询客户端日志、浏览器错误记录及服务日志。详见[交易码与错误排查](desktop-admin/README.md#交易码)。

桌面客户端的菜单、角色授权、查询字段和增删改查按钮可以在独立的 Windows 原生管理程序中配置。连接数据库、构建 EXE 和发布第一个业务页面的步骤见[桌面开发管理台](desktop-admin/README.md)。

要设置必填项，打开桌面管理端「页面设计 → 字段与查询」，按用途勾选「查询必填」或「提交必填」，发布后重新登录。必填字段使用淡黄色背景。漏填时弹窗会列出字段名称。[字段配置示例](desktop-admin/README.md#客户档案示例)

网页首页可拖动常用交易卡片调整顺序。桌面客户端在「设置常用交易」选中菜单后点「上移」或「下移」，保存后两端共用当前账户的顺序。管理台还可以为桌面表单配置回车查找、多字段回写和下一输入焦点。[常用交易设置](desktop-admin/README.md#按用户管理首页常用交易) · [部门查找回写示例](desktop-admin/README.md#配置回车查找与多字段回写)

项目还提供独立的原生 Rust 桌面客户端。使用 `cargo run --locked --manifest-path desktop/Cargo.toml` 启动。框架选型、目录结构、已接入功能和完整移植计划见[桌面端说明](desktop/README.md)。

```sh
cargo loco start
```

### 指定启动端口

`start` 支持通过 `--port`（简写 `-p`）临时指定监听端口：

```sh
cargo loco start --port 5166
# 等价简写
cargo loco start -p 5166
```

使用编译后的二进制时同样有效：

```sh
./target/release/gpt_images-cli start --port 5166
```

命令行端口的优先级高于当前环境配置文件中的 `server.port`。不传
`--port` 时才会使用 `config/<environment>.local.yaml` 或
`config/<environment>.yaml` 中配置的端口。首次安装且配置文件尚不存在时，
该参数也会作为 `/setup` 安装服务的端口。

### 在一个页面收听多台电脑

1. 将汇总电脑和各台音频来源都更新到支持多电台的版本。在每台来源的「远程音频 → 公开收听页面」中开启公开访问，按需设置独立的访问密码。
2. 在汇总电脑的同一设置页中选择「添加电台」，填写名称和来源的完整链接，例如 `https://studio.example.com/radio/studio`，再保存设置。
3. 分享汇总电脑的公开链接。听众在页面上方选择电台，再点击播放。切换会停止原电台；有密码的电台会要求单独输入密码。

在「公开与外部电台」里可以指定默认电台：选择本机声音，或从已经添加的外部链接中选择。听众首次打开页面时显示该电台，可通过右侧电台抽屉切换。删除默认来源会恢复为本机声音。

浏览器直接访问所选电台，汇总服务器不转发音频。每个来源必须能从听众所在网络访问；汇总页使用 HTTPS 时，请给所有来源也配置 HTTPS，并确保反向代理能转发 WebSocket。其他来源自己设置的电台列表不会被递归展开。

### 用素材库创建音乐电台

1. 在素材库上传音乐（建议 MP3 或 M4A），将需要用于电台的音频设为公开。公开素材原链接也能访问；电台密码只保护电台页面的播放入口。
2. 打开「远程音频 → 音乐电台 → 新建音乐电台」，填写电台名称和地址标识，按需设置密码。点击「添加素材」，在素材库窗口里浏览存储桶和文件夹，或搜索当前目录下的音乐。勾选可跨目录保留，确认后曲目会回显在播放列表里，再用上下按钮排列顺序。打开「开播」并保存。
3. 分享 `/radio/music/地址标识`。也可以把这条完整链接添加到已有的外部电台列表，听众就能在汇总页面切到它。

电台从开播时开始按服务端时钟循环。听众加入时从当前曲目的当前位置播放，服务不占用扬声器，也不需要在无人收听时读取音频。停播后重新开播或修改播放列表，会从第一首重新排播。已删除或改为私有的素材会从排播中跳过。

## 开机启动与自动重启

后端把 `frontend/dist` 嵌入二进制；必须先构建前端，再构建 release 二进制。
`build.rs` 会追踪前端资源变化，确保更新网页后重新编译后端。构建后再安装为系统服务：

```sh
npm --prefix frontend run build
cargo build --release --bin gpt_images-cli
```

服务运行时（尤其 Windows 会锁住正在运行的 .exe）可以用 A/B 两个同源二进制轮流编译：
`gpt_images-cli-a` 与 `gpt_images-cli-b` 和 `gpt_images-cli` 完全相同。服务跑着 A 时只编译 B，
再用 B 重新安装服务即可切换（`service install` 记录的是执行它的那个二进制），下次反过来：

```sh
cargo build --release --bin gpt_images-cli-b
./target/release/gpt_images-cli-b service stop
./target/release/gpt_images-cli-b service install --environment development
```

注意不带 `--bin` 的 `cargo build` 会编译全部二进制，正在运行的那个会因被占用而失败。

安装后会立即启动、随系统开机启动，并在进程异常退出后自动重启。默认服务名为
`gpt-images`，默认运行 `server` 模式；命令中的端口和监听地址优先于配置文件。

### Linux（systemd）

```sh
sudo ./target/release/gpt_images-cli service install \
  --environment development \
  --port 5155 \
  --binding 0.0.0.0

sudo ./target/release/gpt_images-cli service status
sudo ./target/release/gpt_images-cli service enable
sudo ./target/release/gpt_images-cli service disable
sudo ./target/release/gpt_images-cli service restart
sudo ./target/release/gpt_images-cli service stop
sudo ./target/release/gpt_images-cli service start
sudo ./target/release/gpt_images-cli service uninstall
```

系统级安装会创建 `/etc/systemd/system/gpt-images.service`，使用
`Restart=always`。实时查看日志：

```sh
sudo journalctl -u gpt-images.service -f
```

不希望使用管理员权限时，可以给所有命令增加 `--user`。用户级 systemd 服务默认在
用户登录后启动；如需在用户未登录时也随 Linux 开机启动，可额外执行：

```sh
sudo loginctl enable-linger "$USER"
./target/release/gpt_images-cli service install --user --environment production
./target/release/gpt_images-cli service restart --user
```

### macOS（launchd）

系统级服务写入 `/Library/LaunchDaemons`，需要管理员权限：

```sh
sudo ./target/release/gpt_images-cli service install --environment production --port 5150
sudo ./target/release/gpt_images-cli service status
sudo ./target/release/gpt_images-cli service enable
sudo ./target/release/gpt_images-cli service disable
sudo ./target/release/gpt_images-cli service restart
sudo ./target/release/gpt_images-cli service uninstall
```

系统服务以 `root` 运行时，日志位于 `/var/log/gpt-images.log` 和
`/var/log/gpt-images.error.log`。通过 `sudo` 安装且服务使用当前登录账户运行时，日志会
写入该账户的 `~/Library/Logs`，避免 launchd 因无权创建 `/var/log` 文件而以
`EX_CONFIG(78)` 退出。安装命令也会输出最终采用的两个日志路径。

也可以增加 `--user` 安装到 `~/Library/LaunchAgents`，此时无需 `sudo`，服务会在用户
登录后启动，日志同样位于 `~/Library/Logs`。

### macOS 注销后仍需使用网页

后端及 PostgreSQL 都应使用系统级 LaunchDaemon。`--run-as pikju` 只指定运行账户，
不会把系统服务改成登录后才运行的 LaunchAgent。不要给后台常驻服务加 `--user`。

更新代码后，构建前端及二进制，再重启已安装服务即可，无需先停止再重新安装：

```sh
npm --prefix frontend install
npm --prefix frontend run build
cargo build --release --bin gpt_images-cli
sudo ./target/release/gpt_images-cli service restart
```

只有端口、环境、工作目录、运行账户或服务配置改变时，才需要再次执行 `service install`。
macOS 服务配置启用 `GPT_IMAGES_DB_WATCHDOG=1`：每次检查前等待 5 秒，数据库查询最多
等待 3 秒，连续失败 3 次后退出，让 launchd 重启。健康时不会定时重启；最坏约 24 秒
判定持续故障，之后的启动时间取决于数据库是否已恢复。`KeepAlive` 只负责进程退出后的
重启，不能自行发现仍存活但卡住的进程。

开发环境的默认数据库连接池允许 10 个连接，连接和获取连接超时为 5000 毫秒，
空闲超时为 300000 毫秒。可以通过 `DB_MAX_CONNECTIONS`、`DB_CONNECT_TIMEOUT`、
`DB_ACQUIRE_TIMEOUT`、`DB_IDLE_TIMEOUT` 覆盖。网页初始化和凭证刷新遇到网络、超时
或服务端错误时保留登录凭证；页面提供重试按钮，刷新凭证明确失效才会清除登录状态。

系统休眠期间服务不能处理网页请求，watchdog 也不会执行。若 Mac 要长期作为服务器，
在系统设置中启用接通电源时防止自动休眠；下面的命令可检查当前休眠策略和两个服务：

```sh
pmset -g custom
sudo launchctl print system/top.pikju.gpt-images
sudo launchctl print system/homebrew.mxcl.postgresql@14
```

如仍出现超时，记录发生时间并检查 `~/Library/Logs/gpt-images.log`、
`~/Library/Logs/gpt-images.error.log` 以及 PostgreSQL 日志。`/_ping` 返回正常只说明
HTTP 服务响应，不能证明数据库查询正常。

### Windows（任务计划程序）

在“以管理员身份运行”的 PowerShell 中执行。Windows 版本使用系统的任务计划程序，
实现开机启动和失败重试：

```powershell
.\gpt_images-cli.exe service install --environment production --port 5150
.\gpt_images-cli.exe service status
.\gpt_images-cli.exe service enable
.\gpt_images-cli.exe service disable
.\gpt_images-cli.exe service restart
.\gpt_images-cli.exe service stop
.\gpt_images-cli.exe service start
.\gpt_images-cli.exe service uninstall
```

系统级 Windows 任务必须在“以管理员身份运行”的 PowerShell 或 CMD 中安装，且不要传
`--run-as`；系统任务会以内置 `SYSTEM` 账户在开机时启动。`--run-as` 仅适用于 Linux/macOS
的系统服务。若不需要管理员权限，可使用 `--user` 安装为当前用户登录时启动的任务。

增加 `--user` 后会改为当前用户登录时启动，不需要系统级开机任务。

所有平台都支持以下安装参数：

- `--mode server-and-worker`：同时运行 Web 服务和后台任务；也可使用 `server` 或 `all`。
- `--working-directory /path/to/project`：指定配置文件和静态资源所在的项目目录。
- `--run-as USER`：指定 Linux/macOS 系统级服务的运行账户。
- `--name NAME`：安装多个不同名称的服务，后续管理命令需传相同的名称。
- `--no-start`：只安装并启用开机启动，本次不立即启动。

服务配置会保存安装时的二进制和工作目录绝对路径。移动二进制或项目目录后，应使用
新的路径再次执行 `service install` 覆盖配置。同名安装也可用于更新端口、环境或模式。

### 页面配置开机自启命令

要让已有命令在后台重启后运行，打开「系统管理 → 命令管理」，编辑命令模板，打开「项目启动时运行」并保存。启动时按模板所属账号检查执行权限，使用已保存的参数、环境和工作目录，结果可在命令执行历史中查看。停用模板或关闭开关即可取消。已有模板默认关闭此选项。

后台进入“系统管理 → 开机自启命令”，可以新增、编辑、启用、停用和手动运行命令，
例如 Windows 的 `ipconfig`、Linux 的 `ip addr` 或 macOS 的 `ifconfig`。命令会在本程序
服务每次启动时执行一次，并记录最近一次执行状态和输出。

要让命令随电脑开机执行，先为本程序安装系统服务：

```text
gpt_images-cli service install
```

Windows 使用任务计划程序，Linux 使用 systemd，macOS 使用 launchd；命令继承本程序
服务的运行账户和工作目录权限。命令本身不会提升权限，若需要访问系统资源，请使用
管理员/root 账户安装本程序服务并谨慎配置命令。

## 网址收藏

打开 **便捷管理 → 网址收藏**，或搜索交易码 `410105`。粘贴网址后会自动读取网页标题，可以修改名称，再按回车或点「收藏」。只填域名时默认使用 HTTPS。点击卡片在新标签页打开，拖动卡片可排序。手机上点卡片的「…」选择「前移」或「后移」。搜索时先清空筛选再调整顺序。

每个账号单独保存网址和顺序，最多 500 条。标题读取只访问标准端口的公网域名，读取静态 HTML 标题，不带登录信息。内网、非标准端口、登录页或由脚本生成标题的网站可手填名称，留空则使用域名。请避免收藏含密码或临时凭证的地址，完整网址会保存在账号数据中。

## 网页表格列宽

使用通用表格的页面可以直接拖动表头交界线。双击交界线可按当前页的标题和内容调整列宽。用 Tab 选中分隔条后，左右方向键每次调整 4 像素，按住 Shift 可调整 24 像素。松开鼠标后先写入当前账号的浏览器缓存，再同步到服务器。刷新后立即恢复，待同步的修改会在下次加载时重试。同步成功后，同一账号换浏览器也能恢复。不同功能、不同表格分别保存。需要恢复默认宽度时，在该表的菜单中选择「重置表格布局」。

选中表格内的文字，在选区内右键选择「复制」，即可复制选中的内容。

## Claurst 编程工作台

用超级管理员账号登录网页后台，打开 **远程管理 → Claurst**，或搜索交易码 `410612`。页面地址为 `/admin/system/claurst`。首次使用先在 **系统设置 → Claurst** 添加工作目录和模型连接。在工作台点击目录名可切换目录，点击输入框旁的模型名可搜索并选择模型。模型选择按登录账号保存在服务器，切换提供商或接口地址后使用新连接的默认模型。要让原版终端与实时协作共用账号，在 **连接模型** 打开终端，确认发送 `/connect`，再按提示完成配置。

| 入口 | 适用场景 |
| --- | --- |
| 对话 | 用 Markdown 阅读回答，查看工具调用、Token 和费用。在侧栏搜索历史并续聊。消息下方的更多菜单可下载对话文本，也可进入原版会话的重命名、分支、标签和导出流程。 |
| 实时协作 | 通过原版 ACP 连接逐段接收回复、上传图片，逐次允许或拒绝工具调用。使用 Claurst 账号配置，连接期间保留上下文。 |
| 交互终端 | 运行原版 TUI。支持键盘、调整窗口、手机辅助按键、插件、MCP、技能、智能体及自定义斜杠命令。点击命令面板中的斜杠命令后，先检查输入框，再按发送。 |
| 命令行 | 填写 `--help`、`models --json` 等参数，可输入标准输入、发送 EOF、查看标准错误和退出码。参数也接受 JSON 字符串数组，例如 `["models","anthropic","--json"]`。需要交互的命令选「在终端运行」。 |

普通对话由 `--print --output-format stream-json` 执行。需要审批时请用实时协作或交互终端。普通对话和实时协作支持模型追问。收到 `AskUserQuestion` 时，点选一个选项或输入自己的回答即可继续原任务，点击「跳过」也会通知模型。Markdown 中带编号的选项仅填入输入框，确认后再发送。交互终端保留原版的提问方式。站内切换标签保留进程。

**同时处理多个对话**　在普通对话或实时协作中点击「新建对话」或点选另一条会话，原任务会在后台继续。返回侧栏点选原任务即可接着看输出、答复模型或停止该任务。交互终端和命令行仍会在切换前提示停止进程。多个任务可能同时访问同一目录，建议避免让它们同时修改同一份文件。

**发送附件**　在输入框点击回形针、拖入文件或粘贴截图。每条消息最多 12 个附件，PNG、JPEG、WebP、GIF 合计最多 4 MiB，图片会随问题直接发给所选模型，需要模型支持图像输入。其他文件遵循系统上传限制，发送时保存到当前目录的 `claurst-attachments/`，并将相对路径交给 Claurst。模型能否解析具体格式取决于服务器工具和权限。点击消息中的文件名可以直接预览或编辑该文件。关闭对话不会自动删除附件，共用该目录的人也能看到这些文件。

**浏览工作目录**　点击顶部文件夹图标打开当前会话目录，旁边的下拉按钮用于切换工作目录。抽屉复用「文件管理」，提供预览、上传、下载、新建、重命名和删除。仅配置的工作目录可在这里打开，仍需 Claurst 和文件操作权限。不会自动生成公开链接。

**编辑文件**　在文件管理或工作目录双击文本文件。支持不超过 1 MiB 的 UTF-8 文本。Markdown 默认打开专用编辑器，可切换源码、对照和预览。普通文本和代码使用 CodeMirror，支持语言选择、查找替换、折叠、跳转、自动换行和全屏，JSON 支持语法检查和格式化。按 Ctrl+S 或 ⌘S 保存。若文件已被其他进程修改，先复制本地修改，再重新打开最新文件进行合并。

**关页后继续对话**　普通对话和实时协作由后台进程托管。关闭网页或断网后，同一账号重新进入工作台会尝试接续上次任务，在「最近会话」也可以选择具体任务。服务端回放输出和未处理的提问，恢复本身不会重新发起模型请求。一个任务同一时间只连接一个页面，切换到另一个页面接管后，原页面会收到提示。

- 断开后后台最长等待重连 30 分钟，模型提问也有独立的等待超时。离线完成的任务最多暂存 30 分钟，服务进程同时保留最多 8 个离线完成结果。每个任务只回放最近 8 MiB、最多 20,000 条消息。
- 进度保存在服务进程内存中。停止任务、注销原登录会话、撤销权限或重启后台都会中断运行。多实例部署时，重连需要回到原服务实例。
- 交互终端和原始命令行断开后结束。已保存的历史会话仍可在侧栏打开。网页历史读取每个不超过 64 MiB 的会话快照，较大的记录请用原版 `--resume` 打开。

**运行权限**　工具在服务器上以后台服务的系统账号执行，具有该账号的文件与命令权限。只开放给已登录的超级管理员，建议使用单独的低权限服务账号和可信工作目录。每个账号的 `CLAURST_HOME` 为 `storage/claurst/<用户 PID>/`，其中包含会话和账号配置，勿通过静态托管、公共存储等方式公开。不同账号仍共享操作系统账户可访问的文件和设备。语音、系统剪贴板及浏览器授权等功能使用服务器环境。工作目录、选中的模型和个人运行设置随账号保存在服务器。

排查时可用运行流水号在后台操作日志检索 `claurst`，记录启动方式和退出状态。启动参数、模型密钥和终端正文不写入这条操作日志。反向代理需支持 `/api/admin/claurst/ws` 的 WebSocket 升级并转发 `Sec-WebSocket-Protocol`，公网请用 HTTPS。工作台使用 40 秒有效的一次性票据，接口说明见 Swagger 的 `claurst` 分组。

### 目录、模型与群机器人

在 **系统设置 → Claurst → 工作台模型连接** 设置默认权限与推理强度。未配置时分别为 `bypass-permissions` 和 `high`。免确认模式允许超级管理员工作台以服务账号权限直接运行工具，涉及文件修改和命令执行。需要逐次确认时请改用 `default` 并使用实时协作。运行预算、提示词和工具范围在 **系统设置 → Claurst → 个人运行设置** 修改，只影响当前账号。推理强度的实际效果取决于模型。原始命令行仍使用显式参数，群聊机器人不继承工作台权限。

在 **系统设置 → Claurst → 联网搜索** 选择搜索引擎并保存。工作台默认可以搜索、读取网页。群聊机器人的两个开关默认关闭，分别授权。新任务按新配置启动，每次网页调用都会重新检查开关。无需重启或设置搜索环境变量。

- 默认通过服务器的远程浏览器打开 Bing 搜索页，也可选 DuckDuckGo 或百度。安装 Chromium、Chrome 或 Edge 后即可使用，无需搜索 API Key。每次使用独立、临时的无头浏览器读取页面，不使用个人浏览器的标签、Cookie 或账号，不执行模型提供的脚本。遇到登录或验证码时可更换搜索引擎。
- `WebSearch` 提取搜索结果，`WebFetch` 读取指定的公开 HTTPS 网页。网页读取只接受域名与 443 端口。浏览器通过本地过滤代理检查目标地址，包括重定向与子资源，使用 [Chromium 的回环代理规则](https://chromium.googlesource.com/chromium/src/+/HEAD/net/docs/proxy.md) 禁止自动直连本机。只有使用可信 Fake-IP 代理且服务器的 DNS 将公网域名映射到 `198.18.0.0/15` 时才启用兼容选项，此时还需由代理限制实际出口。
- 可选的 SearXNG 使用启用了 JSON 查询的实例根地址。Brave Search 和 Serply 使用单独的搜索密钥，加密保存，更换搜索服务时清除旧密钥。密钥不传给模型。搜索词会发送给所选服务，避免包含敏感信息。
- 在 **运行设置 → 工具与工作目录** 查看当前搜索来源和网页读取状态。需要模型支持工具调用。如果没有调用记录，检查模型能力、禁用工具和联网开关。开关只控制上述两个工具，不能替代服务器的网络访问控制。
- 对话、实时协作和群聊回复后会显示可选追问。模型未列出选项时提供常用追问。点击回答下方的圆角建议会填入草稿，可编辑后再发送。也可以直接在原输入框中输入。模型等待回答时，可点选给出的选项，或在原输入框填写答案并发送。群聊追问会把上一条机器人回答的短摘录放进可编辑草稿，以便机器人理解上下文。

### 个人界面和远程操作

- **账号头像 → 顶部工具栏** 可分别设置手机端和网页桌面端的搜索、错误记录、通知、外观、语言。隐藏的工具在头像菜单中仍然可用。手机上从 **账号头像 → 已打开的标签页** 切换或关闭功能页，首页固定保留。
- **系统设置 → 手机端全屏** 支持按交易码或菜单名搜索。切换后点 **保存**，只影响当前登录账号。素材库、文件管理、在线聊天、Claurst、VNC、RDP、SSH 和远程浏览器默认占满手机网页可用区域。点房子图标返回首页。用 **恢复默认 → 保存** 重置个人全屏偏好。
- **VNC / RDP → 快捷命令** 在桌面工具栏，手机上点右上角 **···**。命令按账号和连接类型分别保存，可以新增、编辑、排序和删除。先在远程电脑点选终端或输入框，再运行命令。默认只模拟键入，开启 **自动回车执行** 后再发送末尾回车。多行之间始终发送回车。连接或重连不会自动运行这些命令。不要把密码存入快捷命令。
- 手机上点击键盘图标打开输入，点击远程画面可以换输入位置，再点键盘图标收起。双指缩放后在控制菜单中选择 **适应窗口**，画面左下角不再显示浮标。

### Claurst 目录与模型

在 **系统设置 → Claurst** 添加目录名称和服务器上的绝对路径。未设置时使用项目目录。首次打开默认选中第一项，之后在工作台点击当前目录名切换，选择后按账号记忆，换浏览器也会恢复。目录列表用于选择启动位置，工具实际能访问的文件仍取决于系统账号权限。工作台和在线聊天共用可拖动的分隔条，悬停中间可收起或展开，两个页面分别在当前浏览器保存宽度和折叠状态。

在 **系统设置 → Claurst → 工作台模型连接** 统一填写提供商、API Base URL、API Key 和默认模型。该连接适用于所有已配置目录，供有权使用工作台的管理员共用。密钥加密保存，页面仅显示是否已配置。更换提供商或地址需重新填写密钥。清除工作台连接后恢复使用各自的原版 Claurst 账号。命令行显式指定其他连接参数时不会附带系统密钥。群聊机器人使用单独配置。

工作台和机器人配置会自动读取模型列表。可点模型旁的刷新按钮重试，或直接填写模型 ID。根地址默认查询 `/v1/models`，自带版本或代理前缀时在该路径下查询 `/models`。服务端不会跟随接口重定向。支持 OpenAI 兼容的 Bearer 认证和 Anthropic 的 API Key 认证，工作台也支持 Google 模型列表。请使用可信的接口地址。

在 **运行设置 → 工具与工作目录** 点击「允许的工具」或「禁用的工具」可搜索并多选引擎注册的工具。会话加载过的 MCP 工具会补充到候选列表中。也可直接录入 `Bash(git status *)` 这类精细规则。允许规则用于授权，设置了允许规则后其他工具仍按原有权限策略执行。

**账号用量** 按服务器本地日期统计。默认每日上限留空表示不限次数，账号单独设置的数字优先，清空个人上限恢复默认，0 表示暂停新任务。工作台和群聊共用同一账号额度，群聊计入发出指令的成员。工作台每次进入顶层任务计一次，机器人每次接受非空任务计一次。任务内的重试、工具调用和回答追问不另扣次，任务开始后失败或主动停止仍占一次。次数无法直接换算为供应商的 Token 消耗或费用，命令行帮助等不发起任务的操作不会消耗额度。

1. 超级管理员在 **系统设置 → Claurst** 启用群聊机器人，设置机器人专用模型服务和密钥后保存。密钥加密存储，修改地址或提供商时需要重新填写或清除，个人工作台的临时密钥不会给机器人使用。
2. 群主或已加入该群的超级管理员在 **在线聊天 → 群聊信息** 点击 Claurst 旁的 **添加**。同一位置可以移除。
3. 成员点击输入栏的机器人图标，或发送 `@Claurst 请把以下内容整理成执行清单……`。机器人只接收这条指令的正文，回复全群可见。每次调用在独立临时目录中执行，最多调用 4 次已授权的网页工具，禁止读写服务器文件、执行命令和加载插件钩子。普通消息、私聊及公共访客群均不会触发。每群同时处理一个任务，全服务最多三个，单次最长 90 秒。

原有群聊默认不添加机器人。群成员只需要在线聊天权限即可发送任务，无法借此进入超级管理员的工作台或获取机器人密钥。

### 构建内嵌 Claurst

`claurst/` 是独立的 [Claurst 源码仓库](https://github.com/Kuberwastaken/claurst/tree/79ab519c08355cb0520705a178da96a3babb12f4)。本项目附带的引擎源码已包含网页交互补丁。仅当新检出的主仓库中缺少此目录时，在项目根目录执行以下命令。已有相同版本的原版源码且未打补丁时，只执行最后一行。

```sh
git clone https://github.com/Kuberwastaken/claurst.git claurst
git -C claurst checkout --detach 79ab519c08355cb0520705a178da96a3babb12f4
git -C claurst apply --ignore-space-change ../build_support/claurst-web.patch
```

准备好 C/C++ 编译器、CMake 和 Rust。Linux 完整音频构建需要 ALSA 开发包，Debian / Ubuntu 可安装 `libasound2-dev libxdo-dev pkg-config cmake`。主项目工具链较旧时，构建脚本单独使用 Rust 1.95.0 编译 Claurst，不会更改系统默认工具链。也可以用 `CLAURST_TOOLCHAIN` 指定已安装的兼容版本。

```sh
rustup toolchain install 1.95.0 --profile minimal
npm --prefix frontend ci
npm --prefix frontend/journal ci
npm --prefix frontend run build:all
cargo build --locked --release --bin gpt_images-cli
```

网页编译自动从源码生成命令面板。后端构建自动编译并压缩对应平台的 Claurst。已有可信的同平台引擎时，先用 `claurst --web-tools-json-v3` 确认支持网页交互补丁，再指定 `CLAURST_BIN`，例如 Windows PowerShell 下分步构建 A 版。

```powershell
cargo +1.95.0 build --release --locked --manifest-path claurst/src-rust/Cargo.toml --target-dir target/claurst-engine -p claurst
$env:CLAURST_BIN = (Resolve-Path 'target/claurst-engine/release/claurst.exe').Path
cargo build --release --locked --bin gpt_images-cli-a
Remove-Item Env:CLAURST_BIN
```

Windows 运行中的 EXE 会被锁定。如果 A 版正在运行，可将上面的构建目标改为 `gpt_images-cli-b`。部署时沿用原配置和运行目录，无需另装 Claurst。

升级前先备份数据库。首次启用需要 `m20261221_000065_claurst` 菜单与权限迁移，工作目录与群机器人还需要 `m20261222_000066_claurst_workspaces`。启用自动迁移时新版启动会应用待执行的迁移。若生产环境已关闭自动迁移，在维护窗口用新版执行迁移，例如 B 版使用 `.\gpt_images-cli-b.exe -e production db migrate`。

首次运行工具会把内嵌程序释放到 `storage/claurst` 下的临时目录，服务账号需要该目录的读写和执行权限。永久升级引擎需重新构建后端。分发时请一并提供对应版本的 Claurst 源码和 [GPL-3.0 许可证](claurst/LICENSE.md)。

## 远程浏览器

在 **远程管理 → 远程浏览器**（交易码 `410611`）输入网址，即可从管理后台操作服务器上的独立浏览器。支持无桌面的 Linux、Windows 和 macOS。后端会检测 Chromium、Chrome 或 Edge。缺少浏览器时，支持的平台可由超级管理员点击「自动安装」或「安装并访问」。Linux 主程序可继续使用 root，首次启动浏览器时自动创建专用低权限账号 `gpt-browser`，仅对浏览器子进程降权。

普通图形模式在 Linux、Windows 和 macOS 上都不启用 CDP。Windows 需要交互式桌面，macOS 14 及以上需要授权屏幕录制和辅助功能。两者仅采集本次启动的浏览器窗口，主机上的用户也能看见窗口。没有交互式桌面的 Windows 服务可选无头 CDP。

手机连接后，点击工具栏的「触控与缩放」。触摸模式下轻点直接点击目标，触控板模式下单指滑动移指针，轻点在指针处点击。两种模式都可双指缩放，也可以点加号、减号或「适应窗口」。缩放在本地完成，不改变服务器的屏幕分辨率。

默认轻点画面可呼出手机输入法，支持中文输入。远程画面无法可靠地区分输入框和其他控件，浏览时如果不需要自动弹出键盘，关闭「轻点唤起键盘」，需要输入时点工具栏的键盘按钮。

支持多标签及独立浏览器实例。默认断开后保留数据，下次进入自动恢复。齿轮中可选择默认的普通图形浏览器或无头 CDP 模式，配置本账号的 HTTP、HTTPS、SOCKS5 代理及断开清除策略。Linux 图形模式会提示超级管理员自动安装缺少的 Xvfb、x11vnc 和 xdotool，无须另开 VNC 端口。右上角的「网络诊断」按已保存的设置检查站点响应。点击电源图标可查看运行数量，选择实例恢复，或在完全关闭时选择保留或清除数据。

浏览器使用服务器网络，可以访问服务器可达的内网站点，请仅授权给可信人员。安装命令、`REMOTE_BROWSER_BIN` 配置、角色权限和反向代理要求见[远程浏览器部署与操作](docs/remote-browser.md)。

## Windows VNC 服务安装与启动

后台“VNC 管理”的本机目标连接后端所在机器的 `127.0.0.1:5900`，需要该机器先运行
VNC Server。目前项目的自动安装和服务控制命令仅支持 Windows，使用 TightVNC
（服务名 `tvnserver`）。请在目标 Windows 机器上，以管理员身份打开 PowerShell，
进入 `gpt_images-cli.exe` 所在目录执行：

```powershell
# 检查 TightVNC 服务及本机 5900 端口
.\gpt_images-cli.exe vnc status

# 未安装时通过 winget 安装，然后配置自动启动并启动服务
.\gpt_images-cli.exe vnc install

# 安装后再次检查端口是否可连接
.\gpt_images-cli.exe vnc status
```

如果程序已加入 PATH，可以直接使用：

```powershell
gpt_images-cli vnc install
```

仅使用已安装的 TightVNC，不下载或安装软件：

```powershell
.\gpt_images-cli.exe vnc install --no-install
```

启动已安装但未运行的服务（同时设置开机自动启动）：

```powershell
.\gpt_images-cli.exe vnc start
```

从源码运行时，在项目根目录使用：

```powershell
cargo loco vnc status
cargo loco vnc install
cargo loco vnc start
```

安装命令要求 `winget` 可用并能下载软件；如果系统无法运行 `winget`，需要先修复它，
或手动安装 TightVNC Server 后再检查服务。服务已运行时不必重复执行 `install` 或
`start`；当前实现可能返回“服务已启动”的错误，此时用 `vnc status` 检查即可。
`install` 和 `start` 本身不验证端口可用性，请以随后执行的 `status` 和实际连接为准。

在 TightVNC 中配置访问密码，再在后台“VNC 管理”选择“本机 VNC”连接；这些命令不会
代替你设置 VNC 密码。Linux/macOS 需要自行配置 VNC 服务。更多说明见 [Windows VNC](docs/vnc.md)。

## 远程桌面文本剪贴板

VNC 和 RDP 管理页默认共享文本剪贴板。点击已连接的远程画面，在本机复制文字后按 Ctrl+V（macOS 用 ⌘V）即可粘贴。远程复制的文字会在画面获得焦点时写入本机剪贴板。浏览器限制写入时，打开工具栏「剪贴板」点「复制到本机」。两个管理页共用「共享文本剪贴板」开关。旧版 VNC 服务仅支持 Latin-1 时，单行中文会通过按键输入，多行中文可在面板中选择「模拟键入」。

## 内网穿透

打开 **内网穿透 → 连接日志** 查看监听、控制通道握手、断开、连接失败、自动重试和数据转发事件。按配置名、端口、错误原因或流水号检索。每次启动分配一个流水号，可用它串起同一配置的重连过程。「控制通道连接成功」表示已通过握手，排查本地服务时还要检查「本地服务连接成功」或数据通道错误。

进入「系统管理 → 内网穿透 → 新建配置」。默认选择「表单配置」「客户端映射」「立即生效」，并在生效时启动、随后台自动运行。已有 TOML 档案可继续使用。需要 TLS、Noise、代理或多服务配置时选择「TOML」。包含自定义字段或注释的文件会保留在原生编辑器中。

### 一次授权，随后只在客户端添加映射

1. 在服务端选择「服务端端口池」，设置控制监听 IP、控制端口（例如 `2333`）并生成令牌。选择 TCP 或 UDP，填写映射监听 IP 和端口范围（例如 `8080` 至 `8089`），保存。留空结束端口表示只授权一个端口。每组最多 128 个连续端口。
2. 在客户端选择「客户端映射」，填写服务端域名或 IP、控制端口、令牌和相同协议。点击「服务端映射端口」查看授权范围内的空闲端口，选择例如 `8081`。内网服务地址填 `127.0.0.1`，内网服务端口填 `3000`，保存后会自动使用对应服务名。
3. 认证成功后，从能到达映射监听地址的设备访问服务端的 `8081` 端口，即可转发到客户端的 `127.0.0.1:3000`。继续添加映射时仅需在客户端选择池内其他端口。列表中的「运行中」表示本机任务已启动，端到端可用性需通过实际服务验证。

点击下拉框或刷新按钮会通过已配置的 TCP 控制端口查询。请同时升级穿透服务端和客户端。旧版服务端、非标准传输或自定义配置仍可用「手动填写」或 TOML。编辑现有映射时保留原端口，切换到「选择空闲端口」可重新分配。

查询接口 `POST /api/admin/rathole/available-ports` 需要 `system:rathole:manage` 权限。令牌用于挑战应答，服务端仅返回该令牌授权、协议匹配且当前可绑定的映射。列表和保存校验均不预留端口，实际连接时以绑定结果为准。多个客户端同时申请时，已连接的客户端继续使用原端口。定时生效也遵循同样的规则。端口空闲不代表外部网络可达，还需检查监听地址及网络放行策略。

端口池按协议和映射端口生成服务名，例如 `tcp_8081`。服务端只在客户端认证后监听相应的映射端口。已有 TOML 服务可在客户端填写实际服务名，此时外部端口由原服务端配置决定。没有运行服务端、未授权端口或防火墙未放通时，客户端无法单独建立映射。

映射监听 IP 默认 `127.0.0.1`，仅服务端本机可以连接。需要跨设备访问时请选择合适的网卡 IP 并限制访问来源。一个池内的令牌能使用整个范围，每个协议和端口只分配给一个客户端。不同信任范围请分池并使用不同令牌。表单使用原生 TCP 传输，跨不可信网络建议通过 TOML 配置 TLS 或 Noise。

### 生效时间

新增或编辑配置时默认「立即生效」。选择「定时生效」并填写本地日期和时间，原配置会运行至指定时间。生效前可修改或取消计划。到点时后台离线的计划会在下次启动时执行。

## 在线管理项目配置

使用超级管理员账号登录「系统设置 → 项目配置」。页面管理启动环境的配置文件，目录取 `LOCO_CONFIG_FOLDER` 或默认的 `config`。若同时存在 `development.local.yaml` 和 `development.yaml`，Loco 只加载前者。页面顶部会显示实际选用的文件名。

- 支持调整文件中已有的后台监听地址和端口、登录有效期、日志、数据库连接池、博客和 SMTP 开关等常用字段。数据库连接请在「主数据库生命周期」管理。密钥、密码、任意文件路径、清空或重建数据库等设置不会开放编辑。
- 「仅保存」会校验配置并备份上一个版本到同目录的 `.yaml.bak`。修改由环境变量模板提供的字段时会提示将其改为固定值。未改字段、注释和其他模板保留原样。只支持标准分行缩进的 YAML 标量。出现版本冲突时请刷新并重新检查。备份包含原文件的敏感值，请保护配置目录权限。
- 「保存并重启」或「重启服务」需要确认。进程使用原可执行文件和原参数重新启动，已有请求和远程连接会中断。若启动时指定了 `--port` 或 `--binding`，启动参数仍优先。更换端口后请通过生效的新地址访问。
- 「还原上版」恢复上一次保存前的配置，重启后生效。若服务已无法访问，请在服务器恢复同名 `.yaml.bak` 并重新启动。独立运行的博客进程需单独重启。

## Cloudflare IPv6 动态解析认证

打开 **IPv6 动态解析 → 同步记录** 查看定时同步、手动同步和指定 IPv6 同步的结果。每个域名记录本次查到的原地址和目标地址，失败时右侧仅表示尝试写入的目标。重复失败仍会记录。定时检查沿用缓存时会明确标注，未请求 Cloudflare。同一轮各域名使用相同的流水号。

同步记录和穿透连接日志均写入数据库操作日志，按现有日志清理策略保留。在功能页内按级别筛选或搜索流水号，也可从操作日志按模块 `ddns`、`rathole` 查询。只记录升级后的事件。

进入「系统设置 → Cloudflare → 共享认证与 IPv6」配置认证、解析域名和检测方式。「证书与隧道」默认复用共享认证，已有的证书专用凭据可以继续使用。关闭「使用证书专用凭据」并保存后，证书申请和域名映射会使用共享凭据和共享 API 地址。

共享认证支持两种方式：

- **API Token（推荐）**：填写 Token，需要目标 Zone 的 DNS 编辑权限；Zone ID 留空自动查找时还需 Zone 读取权限。
- **Global API Key**：选择此认证方式，填写该 Key 所属的 Cloudflare 账号邮箱及 Global API Key。不是 Origin CA Key。

两者不能混用：API Token 使用 `Authorization: Bearer …`，Global API Key 使用
`X-Auth-Key` 和 `X-Auth-Email`。将 Global API Key 填入 API Token 模式可能产生
`[6003] Invalid request headers` / `[6111] Invalid format for Authorization header`。
若已保存的凭据就是 Global API Key，只需切换认证方式、填写账号邮箱，密钥框留空可继续使用原值。
保存后点击“立即同步”。新增设置会在保存时创建，升级无需重新 seed 或清空数据库。

Token 输入兼容误粘贴的 `Bearer` / `Authorization: Bearer` 前缀与外层引号；内部空白、换行
或不可见字符会被拒绝。凭据不会通过配置接口回显，Cloudflare 返回的嵌套错误会显示具体原因。
参考：[Cloudflare 官方认证说明](https://developers.cloudflare.com/fundamentals/api/how-to/make-api-calls/)。

## 数据库迁移到另一台服务器

本项目默认使用 PostgreSQL。迁移时需要同时迁移数据库、配置文件和本地文件存储；只复制
数据库不会包含上传的图片、附件等本地文件。迁移前先停止旧服务器上的应用，避免导出期间
仍有写入。

### 1. 旧服务器导出

日常备份也可在「系统管理 → 数据库备份」中操作。页面支持推送到指定素材库存储桶、按归档清单还原选定表，以及整库还原。详见[数据库备份与还原](docs/database-backups.md)。

Linux/macOS：

```sh
pg_dump --format=custom --no-owner --no-acl \
  --dbname="postgresql://DB_USER:DB_PASSWORD@127.0.0.1:5432/DB_NAME" \
  --file=/tmp/gpt-images.dump
```

Windows PowerShell：

```powershell
$env:PGPASSWORD = "DB_PASSWORD"
pg_dump.exe --format=custom --no-owner --no-acl `
  --host=127.0.0.1 --port=5432 --username=DB_USER --dbname=DB_NAME `
  --file=C:\backup\gpt-images.dump
Remove-Item Env:PGPASSWORD
```

然后把 dump 文件复制到新服务器，例如：

```sh
scp /tmp/gpt-images.dump NEW_USER@NEW_SERVER:/tmp/gpt-images.dump
```

如果使用本地存储，还要复制存储根目录。该目录以后台“存储配置”中的本地根目录为准，
例如：

```sh
rsync -a /opt/gpt-images/storage/ NEW_USER@NEW_SERVER:/opt/gpt-images/storage/
```

### 2. 新服务器创建数据库并导入

先在新服务器创建空数据库和数据库用户（名称可以与旧服务器不同）：

```sh
sudo -u postgres createuser --pwprompt DB_USER
sudo -u postgres createdb --owner=DB_USER DB_NAME
```

导入数据：

```sh
pg_restore --exit-on-error --no-owner --no-acl \
  --dbname="postgresql://DB_USER:DB_PASSWORD@127.0.0.1:5432/DB_NAME" \
  /tmp/gpt-images.dump
```

如果目标数据库不是本机，把 `127.0.0.1` 改成 PostgreSQL 主机地址。Windows 上使用
`pg_restore.exe`，参数相同。

### 3. 更新新服务器配置并验证

把旧服务器的 `config/production.local.yaml` 安全复制到新服务器，或只更新其中的
`database.uri`、JWT 密钥和存储配置。数据库连接地址也可以用环境变量覆盖：

```sh
export DATABASE_URL='postgres://DB_USER:DB_PASSWORD@127.0.0.1:5432/DB_NAME'
./gpt_images-cli -e production db migrate
./gpt_images-cli -e production task admin.unlock email:admin@example.com
./gpt_images-cli -e production start
```

Windows PowerShell：

```powershell
$env:DATABASE_URL = "postgres://DB_USER:DB_PASSWORD@127.0.0.1:5432/DB_NAME"
.\gpt_images-cli.exe -e production db migrate
.\gpt_images-cli.exe -e production start
```

确认可以登录、后台菜单和历史数据正常后，再安装开机服务。不要在已有数据的新服务器
上执行 `db seed --reset`，它会清空并重置 fixture 相关数据；普通迁移只执行
`db migrate`。

#### 跨平台升级时提示已执行的迁移缺失

如果启动时出现 `Migration file of version 'm…' is missing`，说明当前程序注册的迁移版本与数据库的
`seaql_migrations` 记录不一致。先核对启动日志里的环境、目标数据库以及程序版本。旧版从 Windows
交叉编译到 Linux 时可能把 `migration\src\` 前缀带入版本名。修复版统一使用不含路径的版本名。

对于原本使用标准版本名的数据库，保留配置和数据，替换为对应架构的修复版程序，按原环境重新启动即可。
下面的只读查询可用于核对版本。若记录本身带路径或包含比当前程序更新的迁移，请保留记录并先核对发布版本。

```sql
SELECT version, applied_at FROM seaql_migrations ORDER BY version;
```

不要删除迁移记录、执行 `db reset` 或关闭迁移检查。程序已内嵌迁移代码，服务器无需额外复制 Rust 源文件。

### 使用项目自带命令导入导出

项目提供跨平台的 `data export` 和 `data import` 命令。它们要求服务器已安装
PostgreSQL 客户端工具 `pg_dump` 和 `pg_restore`，不要求安装完整 PostgreSQL 服务端。
Linux、macOS 和 Windows 使用相同参数。

默认优先读取 `config/<environment>.local.yaml`，其次读取
`config/<environment>.yaml` 中的 `database.uri`。配置文件存在时不需要重复写数据库连接串。

```sh
DATABASE_URL='postgres://DB_USER:DB_PASSWORD@127.0.0.1:5432/DB_NAME' \
  ./gpt_images-cli data export --file=/tmp/gpt-images.dump
```

Windows PowerShell：

```powershell
$env:DATABASE_URL = "postgres://DB_USER:DB_PASSWORD@127.0.0.1:5432/DB_NAME"
.\gpt_images-cli.exe data export --file C:\backup\gpt-images.dump
```

如果没有配置文件，或需要临时指定数据库，才传入 `--database-url`。在新服务器创建空数据库后导入：

```sh
./gpt_images-cli data import \
  --database-url 'postgres://DB_USER:DB_PASSWORD@127.0.0.1:5432/DB_NAME' \
  --file=/tmp/gpt-images.dump
```

Windows PowerShell：

```powershell
.\gpt_images-cli.exe data import `
  --database-url "postgres://DB_USER:DB_PASSWORD@127.0.0.1:5432/DB_NAME" `
  --file C:\backup\gpt-images.dump
```

如果不指定 `--file`，导出命令会在当前目录生成带时间戳的 `.dump` 文件。导入建议只对
新建的空数据库执行；完成后运行 `db migrate` 再启动应用。数据库之外的本地图片、附件
仍需单独复制存储根目录。

### 使用 Loco 自带命令导入导出 YAML fixtures

本项目使用的 Loco 0.16.4 已内置 `db seed --dump`，不需要新增导出工具。
在项目根目录执行，命令使用对应环境的数据库配置，不必重复传入连接串；
`-e development` 与 `-e production` 应按实际数据库环境选择。

导出所有表到默认的 `src/fixtures` 目录（一张表生成一个 `<表名>.yaml`）：

```sh
cargo loco -e development db seed --dump
```

生产环境指定导出目录。建议先导出到独立目录检查，避免覆盖项目的初始化数据：

```sh
cargo loco -e production db seed --dump --from backups/fixtures
```

只导出指定表，表名用逗号分隔：

```sh
cargo loco -e production db seed --dump-tables roles,permissions,menus,role_permissions,role_menus --from backups/fixtures
```

确认需要更新项目 fixtures 后，可直接指定 `--from src/fixtures`。
虽然参数名为 `--from`，在导出模式下它表示**输出目录**；同名 YAML 文件会被覆盖。

使用编译后的程序（Linux/macOS）：

```sh
./gpt_images-cli -e production db seed --dump --from backups/fixtures
```

Windows PowerShell：

```powershell
.\gpt_images-cli.exe -e production db seed --dump --from backups/fixtures
```

已有数据库要更新菜单分组、顺序、权限和角色授权，可使用专用同步任务：

```sh
./gpt_images-cli -e production task admin.sync_fixture_baseline
```

Windows 使用 `.\gpt_images-cli.exe`；开发环境将 `production` 换成
`development`。此任务读取编译进程序的 `menus.yaml`、`permissions.yaml`、
`role_menus.yaml`、`role_permissions.yaml`，所以修改这些文件后必须重新构建程序并部署
到目标机器。执行后刷新网页，重新加载登录用户的菜单。

页面“菜单管理”中的调整只保存到数据库，不会自动更新源码 fixtures。当前默认分组为
首页、存储管理、接口管理、便捷管理、系统管理、远程管理；`parent_id` 决定分组，
同组内按 `sort_order`、`id` 升序排列。同步任务会更新分组和排序，保留目标数据库里的
菜单 ID；页面按路径匹配，分组按名称和父菜单匹配，并映射角色菜单授权。未在 fixtures
中的自定义菜单和授权不会被删除。

导入 fixtures 时去掉 `--dump`。先确保目标数据库已迁移，且不会与待导入记录产生主键冲突：

```sh
cargo loco -e production db migrate
cargo loco -e production db seed --from backups/fixtures
```

Windows 编译后的程序：

```powershell
.\gpt_images-cli.exe -e production db migrate
.\gpt_images-cli.exe -e production db seed --from backups/fixtures
```

导入只加载 `src/app.rs` 的 `App::seed` 中登记的表及对应 YAML，并不会自动导入目录中的
所有文件。只导出部分表的目录也不能直接当成完整 seed 目录使用，需补齐 seed 所需文件。
不要在已有业务数据的数据库上使用 `db seed --reset`，该选项会重置数据库。
导出的文件可能含真实账号、密码哈希、密钥等敏感数据，提交到仓库前务必检查。
fixtures 适合保存初始化数据；完整数据库迁移仍建议使用前述 PostgreSQL `.dump` 备份方式，
上传图片、附件等本地文件仍需另行复制。

## 首次安装向导

已有配置文件时，正常启动也会检查 PostgreSQL 目标数据库：数据库缺失时自动创建，
随后执行配置启用的自动迁移。数据库账号需要 `CREATEDB` 权限；PostgreSQL 服务本身
仍需安装并运行。连接失败时会提示检查服务、网络或权限，不会把连接失败当作空数据库重置。
测试环境不执行此启动检查。新建库不会自动填入演示管理员；按下面的管理员初始化说明配置账号。

执行 `start` 时，应用会按下面顺序查找当前环境的配置：

1. `config/<environment>.local.yaml`
2. `config/<environment>.yaml`

如果两个文件都不存在，后端不会直接退出，而是启动首次安装服务。浏览器访问：

```text
http://127.0.0.1:5150/setup
```

安装向导会配置项目使用的 PostgreSQL 数据库，并完成：

- 测试数据库地址、账号和网络连接。
- PostgreSQL 数据库不存在时自动创建数据库。
- 执行全部数据库迁移并创建系统表。
- 全新数据库写入默认菜单、权限、系统设置和存储配置。
- 创建首个超级管理员并移除 fixture 中的演示账户。
- 生成随机 JWT 密钥，将配置原子写入 `config/<environment>.local.yaml`。
- 自动关闭安装服务，并在同一进程中切换到正式应用。

配置文件包含数据库密码，在 Unix 系统中会设置为仅当前用户可读写。已有 `users` 数据的数据库只执行迁移并保留原有账户，不会清空数据或覆盖管理员密码。

指定其他环境、端口或配置目录时，安装服务会沿用对应参数：

```sh
LOCO_CONFIG_FOLDER=/opt/gpt-images/config \
  cargo loco -e production start --port 5150
```

前端资源由后端内嵌提供，发布或直接运行编译后二进制前先构建前端：

```sh
npm --prefix frontend run build
cargo build --release --bin gpt_images-cli
./target/release/gpt_images-cli -e production start
```

```sh
$ cargo loco start
Finished dev [unoptimized + debuginfo] target(s) in 21.63s
    Running `target/debug/myapp start`

    :
    :
    :

controller/app_routes.rs:203: [Middleware] Adding log trace id

                      ▄     ▀
                                 ▀  ▄
                  ▄       ▀     ▄  ▄ ▄▀
                                    ▄ ▀▄▄
                        ▄     ▀    ▀  ▀▄▀█▄
                                          ▀█▄
▄▄▄▄▄▄▄  ▄▄▄▄▄▄▄▄▄   ▄▄▄▄▄▄▄▄▄▄▄ ▄▄▄▄▄▄▄▄▄ ▀▀█
 ██████  █████   ███ █████   ███ █████   ███ ▀█
 ██████  █████   ███ █████   ▀▀▀ █████   ███ ▄█▄
 ██████  █████   ███ █████       █████   ███ ████▄
 ██████  █████   ███ █████   ▄▄▄ █████   ███ █████
 ██████  █████   ███  ████   ███ █████   ███ ████▀
   ▀▀▀██▄ ▀▀▀▀▀▀▀▀▀▀  ▀▀▀▀▀▀▀▀▀▀  ▀▀▀▀▀▀▀▀▀▀ ██▀
       ▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀
                https://loco.rs

environment: development
   database: automigrate
     logger: debug
compilation: debug
      modes: server

listening on http://localhost:5150
```

## Full Stack Serving

You can check your [configuration](config/development.yaml) to pick either frontend setup or server-side rendered template, and activate the relevant configuration sections.


## Getting help

Check out [a quick tour](https://loco.rs/docs/getting-started/tour/) or [the complete guide](https://loco.rs/docs/getting-started/guide/).

## 前端编译：
 - npm --prefix frontend run lint
 - npm --prefix frontend run build

## 登录与账号解锁

开发环境登录前，需要保证 PostgreSQL 可连接并启动后端：

```sh
cargo loco start
```

后端正常启动后会监听 `http://127.0.0.1:5150`。可以用健康检查确认服务状态：

```sh
curl http://127.0.0.1:5150/_ping
```

前端开发服务器在另一个终端启动：

```sh
npm --prefix frontend run dev
```

登录页会直接显示后端返回的具体原因：

- `账号或密码错误，还可尝试 N 次`：密码错误，连续失败 3 次后锁定。
- `账号已因登录失败次数过多被锁定，请明天再试`：账号锁定至当天结束。
- `无法连接后端服务，请先在项目目录运行 cargo loco start`：后端未启动、端口不可达或启动失败。

如果密码正确，只需要立即解除锁定，在项目根目录运行：

```sh
cargo loco -e development task admin.unlock email:admin@example.com
```

`admin.unlock` 只清除登录失败次数和锁定时间，不会修改密码。任务会直接连接数据库，不要求 Web 服务正在运行，但使用的 `DATABASE_URL` 和环境必须与后端一致。

生产环境或编译后二进制运行方式：

```sh
./gpt_images-cli -e production task admin.unlock email:admin@example.com
```

如果密码也忘记了，使用 `admin.recover` 重置密码。该任务现在也会同时解除账号锁定：

```sh
cargo loco -e development task admin.recover email:admin@example.com password:NewPassword123 name:Admin role-code:super_admin
```

使用自定义数据库时，任务和后端应传入相同地址：

```sh
DATABASE_URL='postgres://user:password@127.0.0.1:5432/gpt_images' \
  cargo loco -e development task admin.unlock email:admin@example.com
```

## 新服务器管理员初始化/重置密码

如果登录时报 `login attempt with non-existent email email=admin@example.com`，说明当前数据库里没有默认管理员。可以用恢复任务创建或重置管理员：

```sh
cargo loco -e development task admin.recover email:admin@example.com password:Vue8484229@ name:Admin role-code:super_admin
```

然后使用下面账号登录：

- 邮箱：`admin@example.com`
- 密码：`NewPassword123`

如果是直接运行编译后的二进制，把 `cargo loco` 换成二进制文件名，例如：

```sh
./gpt_images-cli -e development task admin.recover email:admin@example.com password:NewPassword123 name:Admin role-code:super_admin
```

如果恢复管理员时报错：

```text
Error: Message("enabled role super_admin not found")
```

说明当前数据库里还没有启用的 `super_admin` 角色，需要先执行 seed 插入默认角色、权限和菜单：

```sh
./gpt_images-cli -e development db seed
./gpt_images-cli -e development task admin.recover email:admin@example.com password:NewPassword123 name:Admin role-code:super_admin
```

如果是全新数据库，推荐先执行迁移和 seed，再恢复管理员：

```sh
cargo loco -e development db migrate
cargo loco -e development db seed
cargo loco -e development task admin.recover email:admin@example.com password:NewPassword123 name:Admin role-code:super_admin
```

如果 `db seed` 报重复数据，说明之前可能已经 seed 过一部分。纯开发库或全新部署库可以使用重置 seed：

```sh
./gpt_images-cli -e development db seed --reset
```

注意：`db seed --reset` 会清空并重置 fixtures 相关数据，只适合全新部署或开发库，不要在已有生产数据的库上随便使用。

`admin.recover` 会在用户不存在时创建用户，用户存在时重置密码并解除登录锁定，同时绑定 `super_admin` 角色。生产环境第一次登录后请立即修改密码。

## 永久 API 授权

登录后台后，在 `系统管理 -> API 授权` 中创建 Bearer 密钥。自动生成的密钥以 `eyJ0_` 开头、没有到期时间，也可以填写不含空格的自定义密钥。

密钥可以调用全部 `/api/*` 后端接口，但不会绕过权限：每次请求都使用密钥创建者当前的角色和功能权限。停用密钥、删除所属用户或移除权限后会立即生效。

通用调用示例：

```sh
curl 'http://127.0.0.1:5150/api/auth/current' \
  -H 'Authorization: Bearer eyJ0_your_api_key' \
  -H 'Accept: application/json'
```

命令执行和状态查询仍可直接使用：

```sh
curl -X POST 'http://127.0.0.1:5150/api/command-api/runs' \
  -H 'Authorization: Bearer eyJ0_your_api_key' \
  -H 'Content-Type: application/json' \
  --data '{"name":"third-party-run","working_directory":"/tmp","command_line":"pwd"}'

curl 'http://127.0.0.1:5150/api/command-api/runs/224?limit=200' \
  -H 'Authorization: Bearer eyJ0_your_api_key'
```

系统监控的“主机温度”显示主机提供的真实传感器读数及最高读数，支持 macOS/Linux
等可通过 `sysinfo` 读取温度的环境。不把无法读取的温度当成 0℃，也不根据未经确认的
传感器名称推测 CPU/GPU 温度。温度采集独立于网页访问，每 15 秒刷新读数，每分钟保存
一条 `host_temperatures` 记录（含全部传感器明细），自动保留最近 7 天；休眠期间不采样。
“温度记录”标签页支持时间范围筛选、分页与展开明细。沿用 `system:monitor:view` 权限，
接口为 `/api/admin/monitoring/temperature-history`，支持 `hours`、`page` 和 `page_size`。

执行记录的“取消”会终止对应命令：macOS/Linux 为每次执行创建独立进程组，取消和
超时会同时终止 shell 及组内的子进程、孙进程。取消接口收到进程终止确认后才将记录
标为 `cancelled`；排队期间收到取消请求的命令不会启动。没有当前后端进程登记的旧执行
记录会返回错误，不会仅修改状态来宣称进程已取消。主动脱离进程组的守护进程不属于
此取消范围，命令脚本应以前台方式运行需随记录取消的任务。

命令管理的执行弹窗提供“出错后自动重试”开关，默认关闭。开启后，脚本非零退出或被信号
异常终止时会从头执行，默认最多重试 3 次（连同首次最多执行 4 次），间隔 5 秒；可设置
1–10 次重试、1–3600 秒间隔。正常退出、手动取消、超时及无法启动进程不会重试。
每次重试都会重新执行前置脚本和命令，沿用本次已解析的参数及预览文件路径；请根据脚本
是否适合重复执行选择开启。执行记录保留同一 ID，日志记录各次执行及失败原因，列表和
详情显示已重试次数；等待重试期间也可以取消。

命令执行 API 同样支持可选字段 `retry_on_failure`、`max_retries`、`retry_delay_seconds`，
省略时默认关闭。返回记录中的 `attempt_count` 表示已开始的执行次数。工作流步骤默认
不自动重试。

命令管理中的 `working_directory` 会同时设置子进程的原生工作目录，并在执行脚本开头
再次执行 `cd`；执行日志会显示实际工作目录以及继承到的 `USER`、`HOME`。工作目录只
影响 `pwd` 和相对路径，不会切换操作系统用户，也不会改变用户数据目录。若命令把配置
保存在 `~/Library/Application Support`、`~/.config` 等位置，启动后端的用户必须与
创建这些配置的用户一致。不要用 root 运行需要读取普通用户配置的命令；安装系统服务时
可通过 `service install --run-as USER` 指定运行账户。

如果 n8n 运行在 Docker 容器中，容器里的 `127.0.0.1` 指向 n8n 容器本身。macOS/Windows 通常应改用 `host.docker.internal:5150`，同一 Docker 网络则使用后端服务名和容器端口。

### 文件上传接口

`POST /api/file-api/uploads` 使用 `multipart/form-data` 上传单个文件。Bearer 密钥所属用户需要拥有 `system:upload:create` 权限；不传 `storage_bucket_id` 时，会自动使用当前租户在 `系统管理 -> 存储配置 -> 桶配置` 中设为“默认”的存储桶。本地存储的实际目录由该桶的“本地根目录”配置决定。

如果 Bearer 密钥由未绑定租户的全局管理员创建，请显式传入 `storage_bucket_id`，否则后端无法判断应使用哪个租户的默认存储桶，并会返回 `tenant_id is required`。桶 ID 可在“存储配置 -> 桶配置”表格中查看。

```sh
curl -X POST 'http://127.0.0.1:5150/api/file-api/uploads' \
  -H 'Authorization: Bearer eyJ0_your_api_key' \
  -H 'Accept: application/json' \
  -F 'file=@/Users/example/Documents/report.pdf' \
  -F 'prefix=third-party/2026'
```

成功响应中的主要字段：

- `network_url`：当前推荐访问地址；配置了公开访问 URL 时优先返回公开地址，否则返回需要 Bearer 授权的后端下载地址。
- `download_url`：始终指向后端下载接口，访问时需要携带同一个 Bearer 密钥。
- `public_url`：存储配置存在公开映射时返回，否则为 `null`。
- `local_path`：本地存储返回服务器上的绝对文件路径；S3、R2、MinIO 等远程存储返回 `null`。
- `object_key`：文件在存储桶中的对象路径。

如果后端运行在 Docker 中，`local_path` 是容器内路径；需要把存储目录挂载到宿主机，才能在宿主机上用对应挂载路径直接访问。

可直接导入 n8n 的示例工作流：

- [单文件上传工作流](examples/n8n/file-upload-single.json)
- [多文件上传工作流](examples/n8n/file-upload-multiple.json)
- [图片生成工作流](examples/n8n/image-generation.json)
- [纯生图工作流](examples/n8n/image-generation-direct.json)
- [n8n 配置与调用说明](examples/n8n/README.md)

### Responses 图片生成接口（兼容保留）

`POST /api/image-api/generations` 会同步调用 CPAMC 兼容的 `/v1/responses` 生图接口，等最终图片生成完成后，再通过与 `/api/file-api/uploads` 相同的存储链路保存到素材库。Bearer 密钥所属用户需要拥有 `system:ai_image:generate` 权限。

可以直接在每次请求中传 `api_url` 和 `api_key`，不需要预先创建供应商配置。也可以在 `系统管理 -> AI 图片生成` 中添加并启用一个配置：`base_url` 填 CPAMC API 根地址（例如 `https://api.pikju.top/v1`），`api_key` 填上游密钥。调用时传 `config_key` 可指定配置；不传时自动使用第一个启用的配置。请求中的 `api_url`、`api_key`、模型、尺寸和质量参数优先级更高，可以临时覆盖后台配置。上游密钥不会出现在接口响应和操作日志中。

后台配置中的图片模型、尺寸、质量、存储桶和目录前缀会作为默认值，但无论配置页面中的保存模式是什么，接口生成结果都会进入素材库统一存储。

没有启用的页面配置时，也可以在启动后端前设置环境变量：

```sh
CPAMC_API_KEY='your_cpamc_key' \
CPAMC_BASE_URL='https://api.pikju.top/v1' \
cargo loco start
```

调用示例：

```sh
curl -X POST 'http://127.0.0.1:5150/api/image-api/generations' \
  -H 'Authorization: Bearer eyJ0_your_api_key' \
  -H 'Content-Type: application/json' \
  -H 'Accept: application/json' \
  --data '{
    "prompt": "雨后的上海街头，电影感摄影，霓虹灯倒影",
    "api_url": "https://api.pikju.top/v1",
    "api_key": "your_cpamc_key",
    "base_model": "gpt-5.4-mini",
    "image_model": "gpt-image-2",
    "size": "1024x1536",
    "quality": "high",
    "output_format": "png",
    "partial_images": 2,
    "reasoning_effort": "medium",
    "timeout_seconds": 900,
    "prefix": "ai-generated/2026/08",
    "visibility": "public"
  }'
```

可覆盖的生成参数包括：`base_model`、`image_model`、`size`、`quality`、`output_format`、`partial_images`、`reasoning_effort` 和 `timeout_seconds`。如果已经配置了后台供应商，也可以不传 `api_url` 和 `api_key`，只传 `config_key`。

响应中的文件信息位于 `data.file`：

- `network_url`：推荐访问地址；有公开映射时等于公开地址，否则为需要 Bearer 授权的下载地址。
- `public_url`：存储桶配置了公开 URL 映射时返回，否则为 `null`。
- `download_url`：后端下载接口地址，需要携带 Bearer 授权。
- `local_path`：使用本地存储时返回服务器绝对路径，远程对象存储时为 `null`。

未绑定租户的全局管理员调用时，与文件上传接口相同，建议显式传 `storage_bucket_id`。生成图片大小仍受系统设置中的 `upload.max_size_mb` 限制。

### 纯生图与图片编辑接口

不需要 `base_model` 的纯图片接口：

- `POST /api/image-api/images/generations`：直接调用上游 `/v1/images/generations`。
- `POST /api/image-api/images/edits`：使用 `multipart/form-data` 直接调用上游 `/v1/images/edits`。

两个接口都使用平台永久 Bearer 密钥授权，要求密钥所属用户拥有 `system:ai_image:generate` 权限。上游返回的每张图片都会通过 `/api/file-api/uploads` 共用的存储逻辑写入素材库，响应文件列表位于 `data.files`，每项都包含 `network_url`、`download_url`、`public_url` 和 `local_path`。

请求体里的 `api_key` 是上游 AI 服务密钥。推荐只填写密钥本身；如果误填成 `Bearer sk-...`，后端会自动移除 `Bearer ` 前缀。密钥中不能包含换行或其他不可见字符。

纯生图示例：

```sh
curl -X POST 'http://127.0.0.1:5150/api/image-api/images/generations' \
  -H 'Authorization: Bearer eyJ0_your_api_key' \
  -H 'Content-Type: application/json' \
  --data '{
    "prompt": "电影感雨夜城市街道，霓虹灯倒影",
    "api_url": "https://api.pikju.top/v1",
    "api_key": "your_ai_api_key",
    "model": "gpt-image-2",
    "size": "1024x1536",
    "quality": "high",
    "output_format": "png",
    "n": 1,
    "timeout_seconds": 900,
    "prefix": "ai-generated/direct",
    "visibility": "public"
  }'
```

图片编辑示例：

```sh
curl -X POST 'http://127.0.0.1:5150/api/image-api/images/edits' \
  -H 'Authorization: Bearer eyJ0_your_api_key' \
  -F 'image=@/absolute/path/input.png;type=image/png' \
  -F 'prompt=把图片改成细腻的水彩插画风格' \
  -F 'api_url=https://api.pikju.top/v1' \
  -F 'api_key=your_ai_api_key' \
  -F 'model=gpt-image-2' \
  -F 'size=1024x1536' \
  -F 'quality=high' \
  -F 'output_format=png' \
  -F 'n=1' \
  -F 'timeout_seconds=900' \
  -F 'prefix=ai-edited' \
  -F 'visibility=public'
```

编辑时可以重复传 `image` 字段，最多 16 张；也可以额外传一个 PNG `mask` 字段。单张上传图片大小仍受 `upload.max_size_mb` 限制。`n` 支持 1 到 10，默认 1。

这些接口是同步接口。`timeout_seconds` 控制后端等待上游 AI 服务的时间，但不会自动修改 Nginx、Cloudflare、n8n 网关等中间层的读取超时；如果中间层固定为 120 秒，生图超过 120 秒仍需同步提高其 Proxy Read Timeout，或直接通过内网地址调用后端。

### 大文件预览

素材库和文件管理的预览、下载接口会分块返回内容，并支持标准 `Range`、`Content-Range` 和 `Accept-Ranges` 响应。前端预览请求不再使用全局 15 秒超时，因此大图片、PDF、音频和视频不会因为完整文件尚未下载完而被前端提前中止。

## 存储配置与界面偏好

在「存储管理 → 存储配置 → 文件管理根目录」按行配置目录名称、唯一标识、URL 路径、本地目录和启用状态，点击保存后生效。沿用原有的 `file_manager.roots` 配置，不需要手工迁移 JSON。该标签仍需系统设置的查看权限，保存需对应的新增或修改权限。移除映射会保留磁盘文件。已经使用的目录标识建议保持不变，避免影响已有链接和文件引用。

素材库会按账号和租户记住上次使用的存储与各存储的桶，文件管理单独记住根目录。选择保存在当前浏览器中，失去访问权限时回到可用的默认项。电脑端侧栏的折叠状态也会保留。手机上点左上角菜单旁的小房子即可返回首页，远程全屏页面使用原有的返回箭头。

内容管理使用 [React MD Editor](https://github.com/uiwjs/react-md-editor) 编辑 Markdown。桌面默认左右对照，手机默认编辑，工具栏可横滑。支持标题、表格、引用、图片链接、任务列表、代码块、预览和全屏。预览时跳过原始 HTML 并清理不安全的标记。

## 公共群组与存储分享

升级时先构建前端并重新编译后台。需要 PostgreSQL 迁移 `m20261220_000064_public_spaces` 和 `m20261223_000067_public_space_permissions`。如果已关闭自动迁移，在启动新版前用新版程序执行 `gpt_images-cli db migrate`。服务启动后会恢复已启用的独立端口。

1. 超级管理员打开 **存储管理 → 存储配置 → 公共访问 → 新建公共入口**。也可以从 **在线聊天 → ＋ → 公共群组管理** 进入。
2. 选择群组、素材库的存储桶或文件管理的根目录。每个入口单独命名、设置后缀和可选的访问密码。
3. 选择主站访问、独立端口或同时开启两种方式。以 `team` 为例，主站链接是 `https://example.com/public/share/team`。独立端口填 `8088` 后，可以访问 `http://example.com:8088/`。保存后复制对应链接给访客。
4. 访客无需后台账号。未设置密码时，持有地址的人均可进入。访客会话最长 6 小时，修改入口配置或重启服务后需要重新进入。停用会保留数据，删除群组会一并删除该群消息，删除存储入口不会删除文件。

**带密码的链接** 可以选择「复制直达链接」或「仅复制地址」。直达链接包含签名凭证，粘贴到浏览器即可进入，地址中不含明文密码。任何拿到链接的人都能按该入口的权限访问，请只发给可信访客。修改入口配置或密码后，旧直达链接失效，停用入口会阻止访问。只复制地址时，首次访问仍需输入密码。文件管理中受密码保护的单文件公开链接也支持复制直达链接。

**访客权限** 按入口单独保存，主站后缀与独立端口共用同一份授权。已有入口升级后保留只读和文字聊天。修改授权后旧访客会话失效，需要重新进入。免密入口的所有访问者都能使用勾选的功能，开放写入或删除前建议设置访问密码。

- **公共群组** 沿用在线聊天的字数限制。勾选 **发送图片**、**发送文件** 可分别显示对应按钮，支持多选、粘贴和拖入。图片限 PNG、JPEG、GIF、WebP 和 BMP。每个附件最多 16 MiB，受系统上传大小和扩展名限制。附件跟随消息保存在 PostgreSQL，只有本群访客能访问。关闭发送权限不会删除历史附件，删除群组会一并删除这些数据。
- **素材库、文件管理** 默认可浏览和下载。可以分别勾选上传、新建、编辑文本、重命名和删除。单次上传一个文件，选择多个时依次上传，每个最多 64 MiB，同时遵守系统上传限制。文本编辑仅支持 1 MiB 以内的 UTF-8 文件。删除移至后台回收站。文件管理支持新建文件夹，只允许重命名或删除空目录，以免影响未共享的内容。
- **可见范围** 默认列出公开文件及该入口新增的内容。访客上传是否自动公开由该入口的「上传后默认公开链接」决定。打开 **包含私有文件** 会一并授权该位置中现有和将来的私有文件。文件管理仍会排除单独加密的文件、以点开头的路径和符号链接。修改存储位置后需要重新确认并保存入口。入口密码仅保护这个入口，原有单文件链接和第三方存储的公开 URL 仍按原规则生效。

独立端口为 HTTP，沿用主服务的监听地址，只提供该入口对应的访客页面、静态资源、访客接口和所选存储的公开文件。请使用空闲的 1024 至 65535 端口。若对外提供带密码的访问，建议使用 HTTPS 主站或通过 HTTPS 反向代理转发。公网可达性还取决于服务器监听地址、防火墙和安全组。

## 文件管理公开访问

**存储配置 → 公共访问** 中，新建素材库或文件管理入口并允许「上传」后，默认打开「上传后默认公开链接」。已有入口维持原有策略，升级不会批量开放历史文件。素材库访客上传到所选桶的根目录，文件管理上传到当前目录，不再创建每个文件专用的随机文件夹。历史文件不搬迁。同名文件不会被覆盖。

- 打开开关后，访客上传时可选「公开链接」或「仅入口内」。关闭开关后，访客无法自行公开。上传完成后可直接复制新链接，也可以在文件菜单里选择「复制公开链接」。
- 入口密码只限制进入分享页。**公开链接无需登录或输入入口密码**。关闭上传开关不会撤销已公开的链接，需要在文件的「访问设置」中改回私有。主站链接按文件的访问权限生效，停用入口会关闭对应的独立端口。
- 管理员可以在 **素材库** 或 **文件管理** 点「批量开放」，选择当前列表中的私有文件，确认后复制全部链接。一次最多 200 个。不会递归开放目录，也不会解除文件访问密码。单个文件仍可单独修改。后台文件管理默认私有，可在「新建」菜单中启用上传后公开。素材库可以在上传设置中选择新文件的可见性。
- 后台托管的公开链接保留实际相对路径和文件名。中文、空格和 `#` 会按路径段编码。重命名后请重新复制。举例见下方。

```text
/public/content/library/1/photos/summer.jpg
/public/content/files/public-assets/manuals/setup.pdf
```

文件管理单独设置密码的链接和原有 `/public/files/{token}` 保持兼容。素材库原有的 `/api/uploads/{id}` 继续校验文件可见性。历史文件的实际存储名如果带有随机前缀，地址也会保留此前缀。应用生成的路径链接无需额外配置 Nginx 映射。自行使用静态托管或对象存储对外公开的地址，其权限仍由相应服务控制。

本地桶的映射目录中，手工放入的文件无需入库即可登录后台预览或下载，需要相应的素材下载权限。如需作为素材管理或公开分享，可先入库，再设置访问权限。在后台新建本地文本文件会保留中文、空格等合法文件名，目标存在同名文件时会拒绝覆盖。以前保存的文件不会自动重命名；需要调整时可在素材库中使用「重命名」。

S3 兼容远程桶的素材上传、分片上传和重命名会保留原文件名，包括中文、空格和 `#`、`%`。同一目录已有同名文件时会提示冲突。旧素材可在「重命名」中提交希望在远程桶里看到的名字。

在素材库删除远程文件后，原路径会从桶中移除。服务端将内容保存在 `storage/recycle_bin/`，保留期内可从后台「回收站」恢复；恢复时若原路径已被占用，会提示冲突。旧版已经软删除的素材可在回收站中彻底删除对应条目，以清理仍留在桶中的原文件。

## 强制清空重置插入seed
如果这是纯开发库，想直接对齐最新 fixtures
- 运行：! cargo loco -e development db seed --reset

## 博客与内容管理

博客已集成到主程序，使用同一 PostgreSQL 数据库。在「系统管理 → 内容管理 → 博客站点」点「新建博客」，设置名称、监听 IP、独立端口和公开地址。集成模式保存后即可访问。通过页面上方的站点选择器切换博客，各站独立管理栏目、Markdown 文章、评论、阅读量和七套主题。

升级时先备份数据库，按[博客使用指南](JOURNAL.md)执行迁移。原有数据归入默认站点 1。后台默认使用 5155，默认博客继承配置中的 5160。构建时执行 `npm --prefix frontend run build:all` 后再编译 Rust。Swagger 里的 `admin-content` 和 `blog-public` 分别说明管理端和读者端接口。

### 邮箱模板发送设置

在「邮箱模板」的「操作 → 接口命令」中可复制当前模板的 cURL 或 PowerShell 调用示例。调用方需要具有 `system:email_template:test` 权限的 Bearer 令牌。正式发送使用 `POST /api/admin/email-templates/{id}/send`，要求模板已启用。测试发送也可试发尚未启用的模板。两种接口均在所选服务商接收邮件后返回成功。

开发配置默认连接 `localhost:1025`，适合本地捕获邮件。要投递到真实邮箱，请在服务启动使用的环境配置中合并以下字段，然后重启服务。请使用服务商支持的 STARTTLS 端口、SMTP 授权码和已验证的发件地址。

```yaml
mailer:
  stub: false
  smtp:
    enable: true
    host: smtp.example.com
    port: 587
    secure: true
    auth:
      user: sender@example.com
      password: '{{ get_env(name="SMTP_PASSWORD") }}'
settings:
  mail_from: sender@example.com
```

`secure: true` 在本项目使用的 Loco 版本中表示 STARTTLS。接口返回 `SMTP_DELIVERY_FAILED` 时，可用错误弹窗中的流水号查后台日志。若 SMTP 已接收但收件箱没有邮件，可查服务商投递记录、退信和垃圾邮件目录。

#### 通过 Resend 发送

在 Resend 验证发件域名，创建有发送权限的 API Key。将以下环境变量提供给运行后台的进程，重启后生效。Windows 服务需要在该服务账户的环境中配置。[域名验证](https://resend.com/docs/dashboard/domains/introduction) · [发送接口](https://resend.com/docs/api-reference/emails/send-email)

| 环境变量 | 用途 |
| --- | --- |
| RESEND_API_KEY | Resend 发送密钥，仅提供给后台进程 |
| RESEND_FROM | 已验证域名下的发件邮箱。省略时使用 settings.mail_from |
| MAIL_PROVIDER | 默认发送方式，可填 smtp 或 resend。环境配置显式指定的 settings.mail_provider 优先 |

在「邮箱模板 → 测试」或「接口命令」选择 Resend 即可单次使用。正式发送和测试发送均接受可选请求字段 "provider": "resend" 或 "smtp"。省略时按服务端默认方式发送，初始默认值为 SMTP。选择 Resend 时无需 SMTP 配置，对外发送时请关闭 mailer.stub。注册、密码重置等自动模板邮件也使用服务端默认方式。

Resend 接收后，接口返回 data.message_id。可在 Resend 的 Emails 页面按该 ID 核对投递或退信记录。
